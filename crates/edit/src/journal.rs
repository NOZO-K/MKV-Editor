use crate::planner::{Error, Plan};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, BufWriter, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
};

/// Undo journal (same-length patches): original bytes are saved, recovery rolls back.
const UNDO: &[u8; 5] = b"MKVJ1";
/// Redo journal (rewrite): the new tail is staged in a side file, recovery completes the edit.
const REDO: &[u8; 5] = b"MKVR1";
const END: &[u8; 4] = b"END!";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Recovery {
    Nothing,
    /// An interrupted in-place edit was undone (file is exactly as before).
    RolledBack,
    /// An interrupted rewrite had been committed and was finished (file has the new content).
    Completed,
}

fn sibling(file: &Path, suffix: &str) -> PathBuf {
    let mut name = file.file_name().unwrap_or_default().to_os_string();
    name.push(suffix);
    file.with_file_name(name)
}

pub fn journal_path(file: &Path) -> PathBuf {
    sibling(file, ".mkvsub-journal")
}

pub fn tail_path(file: &Path) -> PathBuf {
    sibling(file, ".mkvsub-tail")
}

fn patches_bytes(plan: &Plan, f: &mut File, with_original: bool) -> Result<Vec<u8>, Error> {
    let mut j = Vec::new();
    for p in &plan.patches {
        j.extend(p.offset.to_le_bytes());
        if with_original {
            let end = (p.offset + p.bytes.len() as u64).min(plan.orig_len);
            let n = end.saturating_sub(p.offset) as usize;
            let mut orig = vec![0u8; n];
            f.seek(SeekFrom::Start(p.offset))?;
            f.read_exact(&mut orig)?;
            j.extend((n as u32).to_le_bytes());
            j.extend(orig);
        } else {
            j.extend((p.bytes.len() as u32).to_le_bytes());
            j.extend(&p.bytes);
        }
    }
    Ok(j)
}

fn write_synced(path: &Path, data: &[u8]) -> Result<(), Error> {
    let mut f = File::create(path)?;
    f.write_all(data)?;
    f.sync_all()?;
    Ok(())
}

/// Persists the undo journal (original bytes of every range the patches will touch).
pub fn write_journal(path: &Path, plan: &Plan) -> Result<(), Error> {
    let mut f = File::open(path)?;
    if f.metadata()?.len() != plan.orig_len {
        return Err(Error::Stale);
    }
    let mut j = Vec::new();
    j.extend_from_slice(UNDO);
    j.extend(plan.orig_len.to_le_bytes());
    j.extend((plan.patches.len() as u32).to_le_bytes());
    j.extend(patches_bytes(plan, &mut f, true)?);
    j.extend_from_slice(END);
    write_synced(&journal_path(path), &j)
}

/// `(bytes_done, bytes_total)`.
type Progress<'a> = &'a mut dyn FnMut(u64, u64);

/// Like `io::copy`, reporting each chunk.
fn copy_chunks(from: &mut impl Read, to: &mut impl Write, on_chunk: &mut dyn FnMut(u64)) -> io::Result<u64> {
    let mut buf = vec![0u8; 1 << 20];
    let mut total = 0u64;
    loop {
        let n = match from.read(&mut buf) {
            Ok(0) => return Ok(total),
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        };
        to.write_all(&buf[..n])?;
        total += n as u64;
        on_chunk(n as u64);
    }
}

/// Rewrite, phase 1: stage the new tail in a side file and persist the redo journal.
/// The edit is *committed* once this returns; the file itself is still untouched.
pub fn commit_rewrite(path: &Path, plan: &Plan) -> Result<(), Error> {
    stage_rewrite(path, plan, &mut |_, _| {})
}

/// Progress covers both phases: staging is the first half, copying back the second.
fn stage_rewrite(path: &Path, plan: &Plan, progress: Progress) -> Result<(), Error> {
    let rw = plan.rewrite.as_ref().expect("rewrite plan");
    let mut src = File::open(path)?;
    if src.metadata()?.len() != plan.orig_len {
        return Err(Error::Stale);
    }
    let tail = tail_path(path);
    let tail_len = plan.new_len - rw.start;
    let res = (|| -> Result<(), Error> {
        let mut out = BufWriter::with_capacity(1 << 20, File::create(&tail)?);
        let mut pos = rw.start;
        let mut written = 0u64;
        let mut done = 0u64;
        let mut report = |n: u64| {
            done += n;
            progress(done.min(tail_len), tail_len * 2);
        };
        for op in &rw.ops {
            src.seek(SeekFrom::Start(pos))?;
            written += copy_chunks(&mut (&mut src).take(op.start - pos), &mut out, &mut report)?;
            out.write_all(&op.bytes)?;
            written += op.bytes.len() as u64;
            pos = op.end;
        }
        src.seek(SeekFrom::Start(pos))?;
        written += copy_chunks(&mut src, &mut out, &mut report)?;
        out.flush()?;
        out.get_ref().sync_all()?;
        assert_eq!(written, tail_len, "rewrite stream length mismatch");

        let mut j = Vec::new();
        j.extend_from_slice(REDO);
        for v in [plan.orig_len, plan.new_len, rw.start, tail_len] {
            j.extend(v.to_le_bytes());
        }
        j.extend((plan.patches.len() as u32).to_le_bytes());
        j.extend(patches_bytes(plan, &mut src, false)?);
        j.extend_from_slice(END);
        write_synced(&journal_path(path), &j)
    })();
    if res.is_err() {
        let _ = fs::remove_file(&tail);
        let _ = fs::remove_file(journal_path(path));
    }
    res
}

/// Applies the plan crash-safely.
pub fn apply(path: &Path, plan: &Plan) -> Result<(), Error> {
    apply_with_progress(path, plan, &mut |_, _| {})
}

/// `apply` reporting progress of the (potentially long) rewrite of the end of the file.
pub fn apply_with_progress(path: &Path, plan: &Plan, progress: Progress) -> Result<(), Error> {
    if plan.patches.is_empty() && plan.rewrite.is_none() {
        return Ok(());
    }
    if plan.rewrite.is_some() {
        stage_rewrite(path, plan, progress)?;
        return match recover_with(path, progress)? {
            Recovery::Completed => Ok(()),
            _ => Err(Error::BadJournal),
        };
    }
    write_journal(path, plan)?;
    let mut f = OpenOptions::new().write(true).open(path)?;
    for p in &plan.patches {
        f.seek(SeekFrom::Start(p.offset))?;
        f.write_all(&p.bytes)?;
    }
    f.sync_all()?;
    fs::remove_file(journal_path(path))?; // commit
    Ok(())
}

fn u64_at(b: &[u8], i: usize) -> u64 {
    u64::from_le_bytes(b[i..i + 8].try_into().unwrap())
}

fn read_patches(body: &[u8], mut pos: usize, n: usize) -> Result<Vec<(u64, &[u8])>, Error> {
    let mut out = Vec::with_capacity(n);
    for _ in 0..n {
        let hdr = body.get(pos..pos + 12).ok_or(Error::BadJournal)?;
        let off = u64::from_le_bytes(hdr[0..8].try_into().unwrap());
        let len = u32::from_le_bytes(hdr[8..12].try_into().unwrap()) as usize;
        pos += 12;
        out.push((off, body.get(pos..pos + len).ok_or(Error::BadJournal)?));
        pos += len;
    }
    Ok(out)
}

/// Resolves any interrupted edit: undo journals roll back, committed rewrites are completed.
/// Safe to call on every open.
pub fn recover(path: &Path) -> Result<Recovery, Error> {
    recover_with(path, &mut |_, _| {})
}

fn recover_with(path: &Path, progress: Progress) -> Result<Recovery, Error> {
    let jp = journal_path(path);
    let tp = tail_path(path);
    let Ok(j) = fs::read(&jp) else {
        let _ = fs::remove_file(&tp); // staged tail without a commit record: discard
        return Ok(Recovery::Nothing);
    };
    let complete = j.len() >= 5 + END.len() && j.ends_with(END) && (j.starts_with(UNDO) || j.starts_with(REDO));
    if !complete {
        // Crashed before the commit record was durable: the file was never touched.
        fs::remove_file(&jp)?;
        let _ = fs::remove_file(&tp);
        return Ok(Recovery::Nothing);
    }
    let body = &j[5..j.len() - END.len()];
    if j.starts_with(UNDO) {
        let orig_len = u64_at(body, 0);
        let n = u32::from_le_bytes(body[8..12].try_into().map_err(|_| Error::BadJournal)?) as usize;
        let mut f = OpenOptions::new().write(true).open(path)?;
        for (off, data) in read_patches(body, 12, n)? {
            f.seek(SeekFrom::Start(off))?;
            f.write_all(data)?;
        }
        f.set_len(orig_len)?;
        f.sync_all()?;
        fs::remove_file(&jp)?;
        return Ok(Recovery::RolledBack);
    }

    // Redo: every write is absolute, so this is idempotent and can itself be interrupted.
    let (new_len, start, tail_len) = (u64_at(body, 8), u64_at(body, 16), u64_at(body, 24));
    let n = u32::from_le_bytes(body[32..36].try_into().map_err(|_| Error::BadJournal)?) as usize;
    let patches = read_patches(body, 36, n)?;
    let mut tail = File::open(&tp).map_err(|_| Error::BadJournal)?;
    if tail.metadata()?.len() != tail_len {
        return Err(Error::BadJournal);
    }
    let mut f = OpenOptions::new().write(true).open(path)?;
    for (off, data) in patches {
        f.seek(SeekFrom::Start(off))?;
        f.write_all(data)?;
    }
    f.seek(SeekFrom::Start(start))?;
    let mut done = tail_len;
    copy_chunks(&mut tail, &mut f, &mut |n| {
        done += n;
        progress(done, tail_len * 2);
    })?;
    f.set_len(new_len)?;
    f.sync_all()?;
    fs::remove_file(&tp)?;
    fs::remove_file(&jp)?;
    Ok(Recovery::Completed)
}
