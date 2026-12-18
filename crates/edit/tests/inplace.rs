use edit::{apply, commit_rewrite, journal_path, plan, recover, tail_path, write_journal, Edit, Level, Recovery};
use mkv::MkvFile;
use std::io::{Seek, SeekFrom, Write};
use std::{
    fs,
    path::{Path, PathBuf},
};

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../testdata").join(name)
}

fn copy_to_tmp(src: &str, dst: &str) -> PathBuf {
    let p = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(dst);
    fs::copy(fixture(src), &p).unwrap();
    p
}

/// Text of every block of `track`, in file order.
fn texts(path: &Path, track: u64) -> Vec<String> {
    let f = MkvFile::open(path).unwrap();
    let mut v: Vec<_> = f.subtitle_blocks(track).unwrap();
    v.sort_by_key(|b| b.timestamp);
    v.iter()
        .map(|b| {
            String::from_utf8(f.bytes()[b.text_offset as usize..(b.text_offset + b.text_len) as usize].to_vec())
                .unwrap()
        })
        .collect()
}

fn edit_of(path: &Path, track: u64, idx: usize, text: &str) -> (MkvFile, Vec<Edit>) {
    let f = MkvFile::open(path).unwrap();
    let mut b = f.subtitle_blocks(track).unwrap();
    b.sort_by_key(|b| b.timestamp);
    let e = Edit { block: b[idx], new_data: text.as_bytes().to_vec() };
    (f, vec![e])
}

const SRT: u64 = 3;

#[test]
fn shrink_keeps_length_and_everything_else() {
    let path = copy_to_tmp("sample.mkv", "shrink.mkv");
    let before = fs::read(&path).unwrap();
    let (f, edits) = edit_of(&path, SRT, 1, "Short");
    let p = plan(&f, &edits, false).unwrap();
    assert_eq!(p.level, Level::InPlace);
    assert_eq!(p.new_len, p.orig_len);
    drop(f);
    apply(&path, &p).unwrap();

    let after = fs::read(&path).unwrap();
    assert_eq!(after.len(), before.len());
    let changed: Vec<usize> = (0..before.len()).filter(|&i| before[i] != after[i]).collect();
    let (lo, hi) = (*changed.first().unwrap(), *changed.last().unwrap());
    assert!(hi - lo < 64, "only the block region may change, got {lo}..{hi}");
    assert_eq!(texts(&path, SRT), ["Hello world", "Short", "Third"]);
    assert_eq!(texts(&path, 4).len(), 2);
    assert!(!journal_path(&path).exists());
}

#[test]
fn shrink_then_grow_back_restores_original_bytes() {
    let path = copy_to_tmp("sample.mkv", "roundtrip.mkv");
    let before = fs::read(&path).unwrap();
    let (f, e) = edit_of(&path, SRT, 1, "Short");
    let p = plan(&f, &e, false).unwrap();
    drop(f);
    apply(&path, &p).unwrap();

    // Grow back into the Void left behind: still in place.
    let (f, e) = edit_of(&path, SRT, 1, "Second line éàç");
    let p = plan(&f, &e, false).unwrap();
    assert_eq!(p.level, Level::InPlace);
    drop(f);
    apply(&path, &p).unwrap();
    assert_eq!(fs::read(&path).unwrap(), before);
}

#[test]
fn unchanged_edit_is_noop() {
    let path = copy_to_tmp("sample.mkv", "noop.mkv");
    let (f, e) = edit_of(&path, SRT, 0, "Hello world");
    let p = plan(&f, &e, false).unwrap();
    assert_eq!(p.level, Level::None);
    assert!(p.patches.is_empty());
}

#[test]
fn undo_journal_rolls_back_interrupted_in_place_edit() {
    let path = copy_to_tmp("sample.mkv", "crash_undo.mkv");
    let before = fs::read(&path).unwrap();
    let (f, e) = edit_of(&path, SRT, 1, "Short");
    let p = plan(&f, &e, false).unwrap();
    drop(f);
    // Crash simulation: journal persisted, patches written, commit never happened.
    write_journal(&path, &p).unwrap();
    let mut f = fs::OpenOptions::new().write(true).open(&path).unwrap();
    for patch in &p.patches {
        f.seek(SeekFrom::Start(patch.offset)).unwrap();
        f.write_all(&patch.bytes).unwrap();
    }
    drop(f);
    assert_ne!(fs::read(&path).unwrap(), before);
    assert_eq!(recover(&path).unwrap(), Recovery::RolledBack);
    assert_eq!(fs::read(&path).unwrap(), before);
    assert!(!journal_path(&path).exists());
}

#[test]
fn incomplete_journal_is_discarded() {
    let path = copy_to_tmp("sample.mkv", "partial.mkv");
    let before = fs::read(&path).unwrap();
    fs::write(journal_path(&path), b"MKVJ1\x00\x00").unwrap(); // truncated
    assert_eq!(recover(&path).unwrap(), Recovery::Nothing);
    assert!(!journal_path(&path).exists());
    assert_eq!(fs::read(&path).unwrap(), before);
}

#[test]
fn max_data_len_is_exact_boundary() {
    let path = copy_to_tmp("sample.mkv", "cap.mkv");
    let f = MkvFile::open(&path).unwrap();
    let mut b = f.subtitle_blocks(SRT).unwrap();
    b.sort_by_key(|b| b.timestamp);
    let cap = edit::max_data_len(&f, &b[1]);
    let orig = b[1].text_len as usize;
    assert_eq!(cap, orig, "fresh mkvmerge file has no spare room in that block");
    let ok = Edit { block: b[1], new_data: vec![b'a'; cap] };
    assert_eq!(plan(&f, &[ok], false).unwrap().level, Level::InPlace);
    let too_big = Edit { block: b[1], new_data: vec![b'a'; cap + 1] };
    assert!(plan(&f, &[too_big], false).is_err());
}

const LONG: &str =
    "A line much longer than the original one, with accents éàç, and even a little more text after that.";

fn assert_index_ok(path: &Path) {
    let f = MkvFile::open(path).unwrap();
    assert_eq!(mkv::check_index(&f), Vec::<String>::new(), "SeekHead/Cues must stay consistent");
    for h in &f.top_level {
        if let Some(crc) = mkv::cluster_crc(f.bytes(), h) {
            assert_eq!(crc.stored, crc.computed, "CRC of element 0x{:X}", h.id);
        }
    }
}

#[test]
fn growth_without_permission_is_refused_and_reports_cost() {
    let path = copy_to_tmp("sample.mkv", "refuse.mkv");
    let (f, e) = edit_of(&path, SRT, 1, LONG);
    match plan(&f, &e, false) {
        Err(edit::Error::NoRoom { count: 1, rewrite_bytes }) => assert!(rewrite_bytes > 0),
        other => panic!("expected NoRoom, got {other:?}"),
    }
}

#[test]
fn growth_shifts_tail_and_keeps_subtitle_in_place() {
    let path = copy_to_tmp("sample.mkv", "grow.mkv");
    let before = fs::read(&path).unwrap();
    assert_index_ok(&path);
    let (f, e) = edit_of(&path, SRT, 1, LONG);
    let clusters_before: Vec<u64> = f.clusters.iter().map(|c| c.header.offset).collect();
    let p = plan(&f, &e, true).unwrap();
    assert_eq!(p.level, Level::Rewrite);
    assert!(p.new_len > p.orig_len);
    drop(f);
    apply(&path, &p).unwrap();

    let after = fs::read(&path).unwrap();
    assert_eq!(after.len() as u64, p.new_len);
    assert!(!journal_path(&path).exists() && !tail_path(&path).exists());
    assert_index_ok(&path);
    let f = MkvFile::open(&path).unwrap();
    assert_eq!(f.clusters.len(), clusters_before.len(), "no cluster added");
    assert_eq!(f.clusters[0].header.offset, clusters_before[0]);
    assert_eq!(f.segment().end, after.len() as u64, "Segment size updated");
    // The subtitle must still sit in the cluster that covers its time (VLC reads sequentially).
    let blocks = f.subtitle_blocks(SRT).unwrap();
    let b = blocks.iter().find(|b| b.timestamp == 2000).unwrap();
    assert_eq!(b.cluster.offset, clusters_before[0]);
    drop(f);
    assert_eq!(texts(&path, SRT), ["Hello world", LONG, "Third"]);
    assert_eq!(texts(&path, 4).len(), 2);
    // Other tracks' payload bytes survive untouched (video/audio frames just moved).
    let video_probe = &before[before.len() - 3000..before.len() - 2000];
    assert!(after.windows(video_probe.len()).any(|w| w == video_probe));
}

#[test]
fn grow_then_shrink_back_keeps_index_valid() {
    let path = copy_to_tmp("sample.mkv", "grow_shrink.mkv");
    for text in [LONG, "x", "Second line éàç", &"y".repeat(500), "z"] {
        let (f, e) = edit_of(&path, SRT, 1, text);
        let p = plan(&f, &e, true).unwrap();
        drop(f);
        apply(&path, &p).unwrap();
        assert_index_ok(&path);
        assert_eq!(texts(&path, SRT)[1], text);
        assert_eq!(texts(&path, 4).len(), 2);
    }
}

#[test]
fn growth_in_several_places_at_once() {
    let path = copy_to_tmp("sample.mkv", "multi.mkv");
    let f = MkvFile::open(&path).unwrap();
    let mut b3 = f.subtitle_blocks(SRT).unwrap();
    b3.sort_by_key(|b| b.timestamp);
    let mut b4 = f.subtitle_blocks(4).unwrap();
    b4.sort_by_key(|b| b.timestamp);
    let edits = vec![
        Edit { block: b3[0], new_data: LONG.as_bytes().to_vec() },
        Edit { block: b3[2], new_data: format!("{LONG}{LONG}").into_bytes() },
        Edit { block: b4[0], new_data: b"0,0,Default,,0,0,0,,An ASS line that is much longer than before".to_vec() },
    ];
    let p = plan(&f, &edits, true).unwrap();
    drop(f);
    apply(&path, &p).unwrap();
    assert_index_ok(&path);
    let t = texts(&path, SRT);
    assert_eq!((t[0].as_str(), t[2].len()), (LONG, LONG.len() * 2));
    assert!(texts(&path, 4)[0].contains("much longer"));
}

#[test]
fn committed_rewrite_is_completed_after_crash() {
    // Reference result from an uninterrupted run.
    let ref_path = copy_to_tmp("sample.mkv", "redo_ref.mkv");
    let (f, e) = edit_of(&ref_path, SRT, 1, LONG);
    let p = plan(&f, &e, true).unwrap();
    drop(f);
    apply(&ref_path, &p).unwrap();

    // Crash right after the commit record, before touching the file.
    let path = copy_to_tmp("sample.mkv", "redo_crash.mkv");
    let before = fs::read(&path).unwrap();
    commit_rewrite(&path, &p).unwrap();
    assert_eq!(fs::read(&path).unwrap(), before, "commit phase must not touch the file");
    assert_eq!(recover(&path).unwrap(), Recovery::Completed);
    assert_eq!(fs::read(&path).unwrap(), fs::read(&ref_path).unwrap());
    assert_eq!(recover(&path).unwrap(), Recovery::Nothing);
}

#[test]
fn crash_during_staging_leaves_file_untouched() {
    let path = copy_to_tmp("sample.mkv", "stage_crash.mkv");
    let before = fs::read(&path).unwrap();
    fs::write(tail_path(&path), b"half written tail").unwrap(); // no journal yet
    assert_eq!(recover(&path).unwrap(), Recovery::Nothing);
    assert!(!tail_path(&path).exists());
    assert_eq!(fs::read(&path).unwrap(), before);
}

#[test]
fn ffmpeg_file_with_cluster_crc_survives_all_levels() {
    let path = copy_to_tmp("crc.mkv", "crc_edit.mkv");
    assert_index_ok(&path);
    for text in ["Short", LONG, "Hello world", &"w".repeat(300)] {
        let (f, e) = edit_of(&path, SRT, 0, text);
        let p = plan(&f, &e, true).unwrap();
        drop(f);
        apply(&path, &p).unwrap();
        assert_index_ok(&path);
        assert_eq!(texts(&path, SRT)[0], text);
    }
}

// ---------------------------------------------------------------- deletions

fn delete_of(path: &Path, track: u64, idx: usize) -> (MkvFile, mkv::SubtitleBlock) {
    let f = MkvFile::open(path).unwrap();
    let mut b = f.subtitle_blocks(track).unwrap();
    b.sort_by_key(|b| b.timestamp);
    let blk = b[idx];
    (f, blk)
}

#[test]
fn delete_as_void_keeps_size_and_everything_else() {
    let path = copy_to_tmp("sample.mkv", "del_void.mkv");
    let before = fs::read(&path).unwrap();
    let (f, blk) = delete_of(&path, SRT, 1);
    let freed = blk.container.end - blk.container.offset;
    let p = edit::plan_with(&f, &[], &[blk], edit::Options::default()).unwrap();
    assert_eq!((p.level, p.new_len), (Level::InPlace, p.orig_len));
    drop(f);
    apply(&path, &p).unwrap();
    let after = fs::read(&path).unwrap();
    assert_eq!(after.len(), before.len());
    let f = MkvFile::open(&path).unwrap();
    let cues = f.top_level.iter().find(|h| h.id == mkv::ids::CUES).unwrap();
    let (c0, c1) = (blk.container.offset as usize, blk.container.end as usize);
    for i in (0..before.len()).filter(|&i| before[i] != after[i]) {
        let in_block = (c0..c1).contains(&i);
        let in_cues = (cues.offset as usize..cues.end as usize).contains(&i);
        assert!(in_block || in_cues, "byte {i} changed outside the deleted block and Cues");
    }
    assert!(freed > 0);
    assert_index_ok(&path);
    assert_eq!(texts(&path, SRT), ["Hello world", "Third"]);
    assert_eq!(texts(&path, 4).len(), 2);
}

#[test]
fn delete_compacted_shrinks_file_and_fixes_index() {
    let path = copy_to_tmp("sample.mkv", "del_compact.mkv");
    let before_len = fs::metadata(&path).unwrap().len();
    let (f, blk) = delete_of(&path, SRT, 1);
    let freed = blk.container.end - blk.container.offset;
    let opts = edit::Options { allow_rewrite: false, compact_deletions: true };
    assert!(matches!(edit::plan_with(&f, &[], &[blk], opts), Err(edit::Error::CompactNeedsRewrite { .. })));
    let p = edit::plan_with(&f, &[], &[blk], edit::Options { allow_rewrite: true, ..opts }).unwrap();
    drop(f);
    apply(&path, &p).unwrap();
    let after_len = fs::metadata(&path).unwrap().len();
    assert_eq!(after_len, before_len - freed, "the freed bytes must really be removed");
    assert_index_ok(&path);
    assert_eq!(texts(&path, SRT), ["Hello world", "Third"]);
    assert_eq!(texts(&path, 4).len(), 2);
}

#[test]
fn delete_every_line_then_edit_others_with_crc_file() {
    let path = copy_to_tmp("crc.mkv", "del_crc.mkv");
    for compact in [false, true] {
        let (f, blk) = delete_of(&path, SRT, 0);
        let p = edit::plan_with(&f, &[], &[blk], edit::Options { allow_rewrite: true, compact_deletions: compact })
            .unwrap();
        drop(f);
        apply(&path, &p).unwrap();
        assert_index_ok(&path);
    }
    assert_eq!(texts(&path, SRT).len(), 1);
    let (f, e) = edit_of(&path, SRT, 0, LONG);
    let p = plan(&f, &e, true).unwrap();
    drop(f);
    apply(&path, &p).unwrap();
    assert_index_ok(&path);
    assert_eq!(texts(&path, SRT), [LONG]);
}

#[test]
fn delete_and_edit_in_one_save() {
    let path = copy_to_tmp("sample.mkv", "del_edit.mkv");
    let f = MkvFile::open(&path).unwrap();
    let mut b = f.subtitle_blocks(SRT).unwrap();
    b.sort_by_key(|b| b.timestamp);
    let edits = vec![Edit { block: b[2], new_data: LONG.as_bytes().to_vec() }];
    let p =
        edit::plan_with(&f, &edits, &[b[0]], edit::Options { allow_rewrite: true, compact_deletions: true }).unwrap();
    drop(f);
    apply(&path, &p).unwrap();
    assert_index_ok(&path);
    assert_eq!(texts(&path, SRT), ["Second line éàç", LONG]);
}

// ---------------------------------------------------------------- new lines

fn insert(timestamp: i64, text: &str) -> edit::Insert {
    edit::Insert { track: SRT, timestamp, duration: 700, data: text.as_bytes().to_vec() }
}

fn rewrite_allowed() -> edit::Options {
    edit::Options { allow_rewrite: true, compact_deletions: false }
}

#[test]
fn insert_without_reserved_space_needs_permission_then_shifts() {
    let path = copy_to_tmp("sample.mkv", "ins_shift.mkv");
    let f = MkvFile::open(&path).unwrap();
    let new = [insert(2500, "Brand new")];
    assert!(matches!(
        edit::plan_full(&f, &[], &[], &new, edit::Options::default()),
        Err(edit::Error::NoRoom { count: 1, .. })
    ));
    let p = edit::plan_full(&f, &[], &[], &new, rewrite_allowed()).unwrap();
    assert_eq!(p.level, Level::Rewrite);
    drop(f);
    apply(&path, &p).unwrap();
    assert_index_ok(&path);
    assert_eq!(texts(&path, SRT), ["Hello world", "Second line éàç", "Brand new", "Third"]);
    let f = MkvFile::open(&path).unwrap();
    let b = f.subtitle_blocks(SRT).unwrap().into_iter().find(|b| b.timestamp == 2500).unwrap();
    assert_eq!(b.duration, Some(700));
    assert_eq!(f.segment().end, f.bytes().len() as u64);
}

#[test]
fn insert_reuses_space_reserved_by_a_deletion() {
    let path = copy_to_tmp("sample.mkv", "ins_reuse.mkv");
    let len = fs::metadata(&path).unwrap().len();
    let (f, blk) = delete_of(&path, SRT, 1);
    let p = edit::plan_with(&f, &[], &[blk], edit::Options::default()).unwrap();
    drop(f);
    apply(&path, &p).unwrap();

    let f = MkvFile::open(&path).unwrap();
    let p = edit::plan_full(&f, &[], &[], &[insert(blk.timestamp, "Back")], edit::Options::default()).unwrap();
    assert_eq!((p.level, p.new_len), (Level::InPlace, len));
    drop(f);
    apply(&path, &p).unwrap();
    assert_index_ok(&path);
    assert_eq!(texts(&path, SRT), ["Hello world", "Back", "Third"]);
    assert_eq!(texts(&path, 4).len(), 2);
}

#[test]
fn several_inserts_with_edit_and_delete_on_crc_file() {
    let path = copy_to_tmp("crc.mkv", "ins_crc.mkv");
    let original = texts(&path, SRT);
    let f = MkvFile::open(&path).unwrap();
    let mut b = f.subtitle_blocks(SRT).unwrap();
    b.sort_by_key(|b| b.timestamp);
    let edits = [Edit { block: b[1], new_data: LONG.as_bytes().to_vec() }];
    let new = [insert(b[1].timestamp, "same instant é"), insert(10, "beginning"), insert(11, "right after")];
    let p = edit::plan_full(&f, &edits, &[b[0]], &new, rewrite_allowed()).unwrap();
    drop(f);
    apply(&path, &p).unwrap();
    assert_index_ok(&path);
    let after = texts(&path, SRT);
    assert_eq!(after.len(), original.len() - 1 + 3);
    for t in ["beginning", "right after", "same instant é", LONG] {
        assert!(after.iter().any(|a| a == t), "{t} missing from {after:?}");
    }
}

#[test]
fn insert_too_far_from_any_cluster_is_refused() {
    let path = copy_to_tmp("sample.mkv", "ins_far.mkv");
    let f = MkvFile::open(&path).unwrap();
    assert!(matches!(
        edit::plan_full(&f, &[], &[], &[insert(10_000_000, "too far")], rewrite_allowed()),
        Err(edit::Error::NoCluster { .. })
    ));
}

#[test]
fn rewrite_reports_monotonic_progress() {
    let path = copy_to_tmp("sample.mkv", "progress.mkv");
    let (f, e) = edit_of(&path, SRT, 1, LONG);
    let p = plan(&f, &e, true).unwrap();
    drop(f);
    let mut seen = Vec::new();
    edit::apply_with_progress(&path, &p, &mut |d, t| seen.push((d, t))).unwrap();
    assert!(seen.windows(2).all(|w| w[0].0 <= w[1].0));
    let (done, total) = *seen.last().unwrap();
    assert_eq!(done, total);
}

// ---------------------------------------------------------------- unknown-size elements

/// Marks the Segment and every Cluster as "unknown size" (as live recordings do), keeping the
/// width of each size field.
fn make_sizes_unknown(path: &Path) {
    let f = MkvFile::open(path).unwrap();
    let mut fields = vec![(f.segment().offset + 4, f.segment().header_len - 4)];
    fields.extend(f.clusters.iter().map(|c| (c.header.offset + 4, c.header.header_len - 4)));
    drop(f);
    let mut bytes = fs::read(path).unwrap();
    for (at, width) in fields {
        let value = ((1u64 << (7 * width)) - 1) | (1u64 << (7 * width));
        bytes[at as usize..at as usize + width as usize].copy_from_slice(&value.to_be_bytes()[8 - width as usize..]);
    }
    fs::write(path, bytes).unwrap();
}

#[test]
fn unknown_size_clusters_are_split_and_editable() {
    let path = copy_to_tmp("sample.mkv", "unknown.mkv");
    let known: Vec<(u64, u64)> =
        MkvFile::open(&path).unwrap().clusters.iter().map(|c| (c.header.offset, c.header.end)).collect();
    assert!(known.len() > 1, "the fixture needs several clusters");
    make_sizes_unknown(&path);

    let f = MkvFile::open(&path).unwrap();
    let found: Vec<(u64, u64)> = f.clusters.iter().map(|c| (c.header.offset, c.header.end)).collect();
    assert_eq!(found, known);
    drop(f);
    assert_eq!(texts(&path, SRT), ["Hello world", "Second line éàç", "Third"]);

    let (f, e) = edit_of(&path, SRT, 0, LONG);
    let p = plan(&f, &e, true).unwrap();
    drop(f);
    apply(&path, &p).unwrap();
    let f = MkvFile::open(&path).unwrap();
    let p = edit::plan_full(&f, &[], &[], &[insert(2500, "Brand new")], rewrite_allowed()).unwrap();
    drop(f);
    apply(&path, &p).unwrap();
    assert_index_ok(&path);
    assert_eq!(texts(&path, SRT), [LONG, "Second line éàç", "Brand new", "Third"]);
    assert_eq!(MkvFile::open(&path).unwrap().clusters.len(), known.len());
}

/// Writes the first `n` bytes of the patches, as a crash in the middle of `apply` would.
fn apply_partially(path: &Path, plan: &edit::Plan, mut n: usize) {
    let mut f = fs::OpenOptions::new().write(true).open(path).unwrap();
    for p in &plan.patches {
        let k = n.min(p.bytes.len());
        f.seek(SeekFrom::Start(p.offset)).unwrap();
        f.write_all(&p.bytes[..k]).unwrap();
        n -= k;
    }
}

#[test]
fn in_place_write_interrupted_at_any_byte_is_rolled_back() {
    let path = copy_to_tmp("sample.mkv", "cut_in_place.mkv");
    let original = fs::read(&path).unwrap();
    let (f, edits) = edit_of(&path, 3, 0, "x");
    let p = plan(&f, &edits, false).unwrap();
    drop(f);
    let total: usize = p.patches.iter().map(|p| p.bytes.len()).sum();
    for cut in 0..=total {
        fs::write(&path, &original).unwrap();
        write_journal(&path, &p).unwrap();
        apply_partially(&path, &p, cut);
        assert_eq!(recover(&path).unwrap(), Recovery::RolledBack, "cut at {cut}");
        assert_eq!(fs::read(&path).unwrap(), original, "cut at {cut}");
    }
}

#[test]
fn committed_rewrite_interrupted_while_copying_back_is_completed() {
    let path = copy_to_tmp("sample.mkv", "cut_rewrite.mkv");
    let original = fs::read(&path).unwrap();
    let (f, edits) = edit_of(&path, 3, 0, &"long text ".repeat(20));
    let p = plan(&f, &edits, true).unwrap();
    drop(f);
    apply(&path, &p).unwrap();
    let expected = fs::read(&path).unwrap();
    let start = p.rewrite.as_ref().unwrap().start as usize;
    for cut in [0, 1, 7, (expected.len() - start) / 2, expected.len() - start] {
        fs::write(&path, &original).unwrap();
        commit_rewrite(&path, &p).unwrap();
        let mut f = fs::OpenOptions::new().write(true).open(&path).unwrap();
        f.seek(SeekFrom::Start(start as u64)).unwrap();
        f.write_all(&expected[start..start + cut]).unwrap();
        drop(f);
        assert_eq!(recover(&path).unwrap(), Recovery::Completed, "cut at {cut}");
        assert_eq!(fs::read(&path).unwrap(), expected, "cut at {cut}");
    }
}

#[test]
fn damaged_journal_never_panics_nor_touches_the_file() {
    let path = copy_to_tmp("sample.mkv", "damaged_journal.mkv");
    let original = fs::read(&path).unwrap();
    let (f, edits) = edit_of(&path, 3, 0, "x");
    let p = plan(&f, &edits, false).unwrap();
    drop(f);
    write_journal(&path, &p).unwrap();
    let journal = fs::read(journal_path(&path)).unwrap();

    // Truncated anywhere: it was never committed, so it is discarded.
    for len in 0..journal.len() {
        fs::write(journal_path(&path), &journal[..len]).unwrap();
        assert!(matches!(recover(&path), Ok(Recovery::Nothing) | Err(_)), "length {len}");
        assert_eq!(fs::read(&path).unwrap(), original, "length {len}");
    }
    // One byte damaged: refused (checksum), or not recognised at all.
    for i in 0..journal.len() {
        let mut bad = journal.clone();
        bad[i] ^= 0x5A;
        fs::write(journal_path(&path), &bad).unwrap();
        assert!(matches!(recover(&path), Ok(Recovery::Nothing) | Err(_)), "byte {i}");
        assert_eq!(fs::read(&path).unwrap(), original, "byte {i}");
    }
    // Too short to hold anything, though it looks complete.
    for short in [&b"MKVJ1END!"[..], b"MKVR1END!", b"MKVJ2END!"] {
        fs::write(journal_path(&path), short).unwrap();
        assert!(recover(&path).is_err());
        assert_eq!(fs::read(&path).unwrap(), original);
    }
}

#[test]
fn journal_left_next_to_a_replaced_file_is_not_applied() {
    let path = copy_to_tmp("sample.mkv", "replaced.mkv");
    let (f, edits) = edit_of(&path, 3, 0, "x");
    let p = plan(&f, &edits, false).unwrap();
    drop(f);
    write_journal(&path, &p).unwrap();
    fs::copy(fixture("crc.mkv"), &path).unwrap(); // another file under the same name
    assert!(recover(&path).is_err());
    assert_eq!(fs::read(&path).unwrap(), fs::read(fixture("crc.mkv")).unwrap());
}

// ---------------------------------------------------------------- delete and add in one save

#[test]
fn line_added_in_the_same_save_takes_the_place_of_a_deleted_one() {
    // Every length up to the deleted text, including the one that would leave a single byte.
    for len in 1.."Second line éàç".len() {
        let path = copy_to_tmp("sample.mkv", "swap.mkv");
        let size = fs::metadata(&path).unwrap().len();
        let (f, blk) = delete_of(&path, SRT, 1);
        let text = "n".repeat(len);
        let new = [insert(blk.timestamp, &text)];
        let p = edit::plan_full(&f, &[], &[blk], &new, edit::Options::default()).unwrap();
        assert_eq!((p.level, p.new_len), (Level::InPlace, size), "length {len}");
        drop(f);
        apply(&path, &p).unwrap();
        assert_index_ok(&path);
        assert_eq!(texts(&path, SRT), ["Hello world", text.as_str(), "Third"]);
    }
}

#[test]
fn several_new_lines_share_the_space_of_a_deleted_one() {
    let path = copy_to_tmp("sample.mkv", "share.mkv");
    let size = fs::metadata(&path).unwrap().len();
    let (f, e) = edit_of(&path, SRT, 1, &"long ".repeat(60));
    let p = plan(&f, &e, true).unwrap();
    drop(f);
    apply(&path, &p).unwrap();
    let grown = fs::metadata(&path).unwrap().len();
    assert!(grown > size);

    let (f, blk) = delete_of(&path, SRT, 1);
    let new = [insert(blk.timestamp, "one"), insert(blk.timestamp + 1, "two"), insert(blk.timestamp + 2, "three")];
    let p = edit::plan_full(&f, &[], &[blk], &new, edit::Options::default()).unwrap();
    assert_eq!((p.level, p.new_len), (Level::InPlace, grown));
    drop(f);
    apply(&path, &p).unwrap();
    assert_index_ok(&path);
    assert_eq!(texts(&path, SRT), ["Hello world", "one", "two", "three", "Third"]);
    assert_eq!(texts(&path, 4).len(), 2);
}

// ---------------------------------------------------------------- new times for existing lines

/// (start, duration, text) of every line of `track`, in time order.
fn timed(path: &Path, track: u64) -> Vec<(i64, u64, String)> {
    let f = MkvFile::open(path).unwrap();
    let mut blocks = f.subtitle_blocks(track).unwrap();
    blocks.sort_by_key(|b| b.timestamp);
    blocks
        .iter()
        .map(|b| b.timestamp)
        .zip(blocks.iter().map(|b| b.duration.unwrap()))
        .zip(texts(path, track))
        .map(|((s, d), t)| (s, d, t))
        .collect()
}

fn line_of(f: &MkvFile, idx: usize) -> mkv::SubtitleBlock {
    let mut blocks = f.subtitle_blocks(SRT).unwrap();
    blocks.sort_by_key(|b| b.timestamp);
    blocks[idx]
}

/// Gives line `idx` of the SRT track new times and writes the result; returns how.
fn retime(
    path: &Path,
    idx: usize,
    timestamp: i64,
    duration: u64,
    text: Option<&str>,
    opts: edit::Options,
) -> Result<edit::Plan, edit::Error> {
    let f = MkvFile::open(path).unwrap();
    let block = line_of(&f, idx);
    let edits: Vec<Edit> = text.map(|t| Edit { block, new_data: t.as_bytes().to_vec() }).into_iter().collect();
    let p =
        edit::plan_retimed(&f, &edits, &[], &[], &[edit::Retime { block, timestamp, duration: Some(duration) }], opts)?;
    drop(f);
    apply(path, &p).unwrap();
    Ok(p)
}

#[test]
fn a_small_shift_is_patched_where_the_line_is() {
    for name in ["sample.mkv", "crc.mkv"] {
        let path = copy_to_tmp(name, &format!("retime_small_{name}"));
        let before = fs::read(&path).unwrap();
        let original = timed(&path, SRT);
        let (start, duration, text) = original[1].clone();
        // Later, earlier, then only the end.
        for (new_start, new_duration) in [(start + 300, duration), (start - 200, duration + 500), (start - 200, 400)] {
            let p = retime(&path, 1, new_start, new_duration, None, edit::Options::default()).unwrap();
            assert_eq!((p.level, p.new_len), (Level::InPlace, before.len() as u64), "{name}");
            assert_index_ok(&path);
            assert_eq!(timed(&path, SRT)[1], (new_start, new_duration, text.clone()), "{name}");
            assert_eq!(timed(&path, SRT)[0], original[0]);
            assert_eq!(timed(&path, SRT)[2], original[2]);
        }
        let after = fs::read(&path).unwrap();
        let changed = (0..before.len()).filter(|&i| before[i] != after[i]).count();
        assert!(changed < 80, "{name}: {changed} bytes changed");
    }
}

#[test]
fn a_shift_and_a_new_text_are_written_together() {
    let path = copy_to_tmp("sample.mkv", "retime_text.mkv");
    let (start, duration, _) = timed(&path, SRT)[1].clone();
    let p = retime(&path, 1, start + 100, duration, Some("Short"), edit::Options::default()).unwrap();
    assert_eq!(p.level, Level::InPlace);
    assert_index_ok(&path);
    assert_eq!(timed(&path, SRT)[1], (start + 100, duration, "Short".into()));
}

#[test]
fn a_line_moved_far_is_written_at_its_new_place() {
    for (name, idx, to) in [("sample.mkv", 0, 6000), ("sample.mkv", 2, 100), ("crc.mkv", 0, 6000), ("crc.mkv", 2, 100)]
    {
        let path = copy_to_tmp(name, &format!("retime_move_{to}_{name}"));
        let original = timed(&path, SRT);
        let video_and_ass = texts(&path, 4);
        let p = retime(&path, idx, to, 900, None, rewrite_allowed()).unwrap();
        assert_index_ok(&path);
        let mut expected = original.clone();
        let text = expected.remove(idx).2;
        expected.push((to, 900, text));
        expected.sort();
        assert_eq!(timed(&path, SRT), expected, "{name} {to} {:?}", p.level);
        assert_eq!(texts(&path, 4), video_and_ass);
        let f = MkvFile::open(&path).unwrap();
        assert_eq!(f.segment().end, f.bytes().len() as u64);
        // It is stored in the cluster that covers its new time.
        let moved = f.subtitle_blocks(SRT).unwrap().into_iter().find(|b| b.timestamp == to).unwrap();
        let covering = f.clusters.iter().filter(|c| c.timestamp as i64 <= to).max_by_key(|c| c.timestamp).unwrap();
        assert_eq!(moved.cluster.offset, covering.header.offset, "{name} {to}");
    }
}

#[test]
fn moving_a_line_that_shifts_the_file_needs_permission() {
    let path = copy_to_tmp("sample.mkv", "retime_refused.mkv");
    let original = fs::read(&path).unwrap();
    assert!(matches!(retime(&path, 2, 100, 900, None, edit::Options::default()), Err(edit::Error::NoRoom { .. })));
    assert_eq!(fs::read(&path).unwrap(), original);
}

#[test]
fn unchanged_times_write_nothing() {
    let path = copy_to_tmp("sample.mkv", "retime_same.mkv");
    let (start, duration, _) = timed(&path, SRT)[1].clone();
    let p = retime(&path, 1, start, duration, None, edit::Options::default()).unwrap();
    assert_eq!(p.level, Level::None);
}
