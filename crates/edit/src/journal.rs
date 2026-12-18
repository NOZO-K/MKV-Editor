use crate::planner::{Error, Plan};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, BufWriter, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
};

// Journal layout: magic, body, CRC-32 of magic + body, END.
/// Undo journal (same-length patches): original bytes are saved, recovery rolls back.
const UNDO: &[u8; 5] = b"MKVJ2";
/// Redo journal (rewrite): the new tail is staged in a side file, recovery completes the edit.
const REDO: &[u8; 5] = b"MKVR2";
/// Same journals as written by earlier versions, without the CRC-32.
const UNDO_V1: &[u8; 5] = b"MKVJ1";
const REDO_V1: &[u8; 5] = b"MKVR1";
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

/// A count or length as the journal stores it: refused rather than truncated.
fn length(n: usize) -> Result<u32, Error> {
    u32::try_from(n).map_err(|_| Error::TooLarge)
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
            j.extend(length(n)?.to_le_bytes());
            j.extend(orig);
        } else {
            j.extend(length(p.bytes.len())?.to_le_bytes());
            j.extend(&p.bytes);
        }
    }
    Ok(j)
}

fn write_synced(path: &Path, data: &[u8]) -> Result<(), Error> {
    let mut f = File::create(path)?;
    f.write_all(data)?;
    f.sync_all()?;
    // Make the new directory entry durable too. Not every system or filesystem allows it.
    #[cfg(unix)]
    {
        let dir = path.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
        let _ = File::open(dir).and_then(|d| d.sync_all());
    }
    Ok(())
}

/// Appends the checksum and end marker, then writes the journal durably.
fn seal(path: &Path, mut j: Vec<u8>) -> Result<(), Error> {
    let crc = crc32fast::hash(&j);
    j.extend(crc.to_le_bytes());
    j.extend_from_slice(END);
    write_synced(&journal_path(path), &j)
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
    j.extend(length(plan.patches.len())?.to_le_bytes());
    j.extend(patches_bytes(plan, &mut f, true)?);
    seal(path, j)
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
        // Another program changed the file while it was being copied.
        if written != tail_len {
            return Err(Error::Stale);
        }

        let mut j = Vec::new();
        j.extend_from_slice(REDO);
        for v in [plan.orig_len, plan.new_len, rw.start, tail_len] {
            j.extend(v.to_le_bytes());
        }
        j.extend(length(plan.patches.len())?.to_le_bytes());
        j.extend(patches_bytes(plan, &mut src, false)?);
        seal(path, j)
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

fn le<const N: usize>(b: &[u8], at: usize) -> Result<[u8; N], Error> {
    b.get(at..at + N).and_then(|s| s.try_into().ok()).ok_or(Error::BadJournal)
}

fn u64_at(b: &[u8], at: usize) -> Result<u64, Error> {
    le(b, at).map(u64::from_le_bytes)
}

fn read_patches(body: &[u8], mut pos: usize, n: usize) -> Result<Vec<(u64, &[u8])>, Error> {
    let mut out = Vec::new(); // `n` comes from disk: do not preallocate from it
    for _ in 0..n {
        let off = u64_at(body, pos)?;
        let len = u32::from_le_bytes(le(body, pos + 8)?) as usize;
        pos += 12;
        out.push((off, body.get(pos..pos.saturating_add(len)).ok_or(Error::BadJournal)?));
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
    let magic: Option<&[u8; 5]> = j.first_chunk();
    let checked = matches!(magic, Some(UNDO | REDO));
    let undo = matches!(magic, Some(UNDO | UNDO_V1));
    let known = checked || matches!(magic, Some(UNDO_V1 | REDO_V1));
    if !known || j.len() < 5 + END.len() || !j.ends_with(END) {
        // Crashed before the commit record was durable: the file was never touched.
        fs::remove_file(&jp)?;
        let _ = fs::remove_file(&tp);
        return Ok(Recovery::Nothing);
    }
    let mut body = &j[..j.len() - END.len()];
    if checked {
        let (data, crc) = body.split_last_chunk::<4>().ok_or(Error::BadJournal)?;
        if crc32fast::hash(data) != u32::from_le_bytes(*crc) {
            return Err(Error::BadJournal);
        }
        body = data;
    }
    let body = body.get(5..).ok_or(Error::BadJournal)?;
    let file_len = fs::metadata(path)?.len();

    if undo {
        let orig_len = u64_at(body, 0)?;
        // In-place writes never change the length: another size means another file.
        if file_len != orig_len {
            return Err(Error::BadJournal);
        }
        let patches = read_patches(body, 12, u32::from_le_bytes(le(body, 8)?) as usize)?;
        let mut f = OpenOptions::new().write(true).open(path)?;
        for (off, data) in patches {
            f.seek(SeekFrom::Start(off))?;
            f.write_all(data)?;
        }
        f.sync_all()?;
        fs::remove_file(&jp)?;
        return Ok(Recovery::RolledBack);
    }

    // Redo: every write is absolute, so this is idempotent and can itself be interrupted.
    let (orig_len, new_len) = (u64_at(body, 0)?, u64_at(body, 8)?);
    let (start, tail_len) = (u64_at(body, 16)?, u64_at(body, 24)?);
    // While being copied back, the file is between its old and new lengths.
    if file_len < orig_len.min(new_len) || file_len > orig_len.max(new_len) {
        return Err(Error::BadJournal);
    }
    let patches = read_patches(body, 36, u32::from_le_bytes(le(body, 32)?) as usize)?;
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
