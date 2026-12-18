//! Damaged files must be refused with an error, never crash the program.
//!
//! The mutations are pseudo-random but reproducible: a failure names its fixture and seed.
//! `ROBUSTNESS_ITERS=50000 cargo test -p subs --test robustness` runs a longer campaign.

use mkv::MkvFile;
use std::{
    collections::BTreeMap,
    fs,
    panic::{catch_unwind, AssertUnwindSafe},
    path::{Path, PathBuf},
    sync::Mutex,
};

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
}

/// Offsets of the element headers: damaging those exercises the parser far more than
/// damaging the video data.
fn header_offsets(buf: &[u8], start: u64, end: u64, depth: u8, out: &mut Vec<usize>) {
    const MASTERS: [u32; 9] = [0x18538067, 0x1F43B675, 0xA0, 0x1654AE6B, 0xAE, 0x1C53BB6B, 0xBB, 0x114D9B74, 0x4DBB];
    for h in ebml::children(buf, start, end).map_while(Result::ok) {
        out.push(h.offset as usize);
        if depth < 4 && MASTERS.contains(&h.id) {
            header_offsets(buf, h.data_offset(), h.end, depth + 1, out);
        }
    }
}

fn mutate(original: &[u8], headers: &[usize], rng: &mut Rng) -> Vec<u8> {
    let mut data = original.to_vec();
    for _ in 0..1 + rng.below(6) {
        let at = if rng.below(4) == 0 {
            rng.below(data.len())
        } else {
            (headers[rng.below(headers.len())] + rng.below(12)).min(data.len() - 1)
        };
        match rng.below(6) {
            0 => data[at] = 0x00,
            1 => data[at] = 0xFF,
            2 => data[at] ^= 1 << rng.below(8),
            3 => data[at] = rng.next() as u8,
            // a huge 8-byte value
            4 => (at..(at + 8).min(data.len()))
                .enumerate()
                .for_each(|(i, p)| data[p] = if i == 0 { 0x01 } else { 0xFF - rng.below(2) as u8 }),
            _ => data.truncate(at.max(1)),
        }
        if data.len() < 16 {
            break;
        }
    }
    data
}

/// Everything the application can do with a file it has just opened.
fn exercise(path: &Path) {
    let enc = subs::encoding_by_name("UTF-8");
    let Ok(file) = MkvFile::open(path) else { return };
    mkv::check_index(&file);
    for h in &file.clusters {
        mkv::cluster_crc(file.bytes(), &h.header);
    }
    subs::encoded_text_tracks(&file);
    for track in subs::editable_tracks(&file) {
        let _ = subs::detect_encoding(&file, track);
        let Ok(mut cues) = subs::load_cues(&file, track, enc) else { continue };
        let _ = subs::export(&file, track, &cues, enc);
        for c in &cues {
            edit::max_data_len(&file, &c.block);
        }
        let Some(first) = cues.first_mut() else { continue };
        first.text.push_str(" and a noticeably longer ending that cannot fit in place");
        let Ok(edits) = subs::pending_edits(&cues, enc) else { continue };
        let deletes: Vec<_> = cues.iter().skip(1).take(1).map(|c| c.block).collect();
        let start = cues[cues.len() - 1].start_ms.saturating_add(100);
        let inserts: Vec<_> = subs::new_line(&file, track, &cues, start, start.saturating_add(900), "new", enc, &[])
            .into_iter()
            .collect();
        // A small shift, patched in place, and a large one, which moves the line.
        let retimes: Vec<_> = [(cues.len() - 1, 100), (0, 9_000)]
            .into_iter()
            .filter_map(|(i, shift)| {
                let start = cues[i].start_ms.saturating_add(shift);
                subs::retime(&file, &cues[i], start, Some(start.saturating_add(700))).ok()
            })
            .collect();
        for (compact_deletions, retimes) in [(false, &[][..]), (true, &[][..]), (false, &retimes[..])] {
            let opts = edit::Options { allow_rewrite: true, compact_deletions };
            let Ok(plan) = edit::plan_retimed(&file, &edits, &deletes, &inserts, retimes, opts) else { continue };
            let copy = path.with_extension("applied.mkv");
            fs::copy(path, &copy).unwrap();
            edit::apply(&copy, &plan).expect("an accepted plan must be applicable");
            let _ = MkvFile::open(&copy);
        }
    }
}

#[test]
fn damaged_files_never_panic() {
    let iterations: u64 = std::env::var("ROBUSTNESS_ITERS").ok().and_then(|v| v.parse().ok()).unwrap_or(400);
    let testdata = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../testdata");
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("damaged.mkv");
    let default_hook = std::panic::take_hook();
    static LOCATION: Mutex<String> = Mutex::new(String::new());
    std::panic::set_hook(Box::new(|info| {
        *LOCATION.lock().unwrap() = info.location().map(std::string::ToString::to_string).unwrap_or_default();
    }));
    // panic location -> first case that triggered it
    let mut failures = BTreeMap::new();
    for name in ["sample.mkv", "crc.mkv", "zlib.mkv"] {
        let original = fs::read(testdata.join(name)).unwrap();
        let mut headers = Vec::new();
        header_offsets(&original, 0, original.len() as u64, 0, &mut headers);
        for seed in 1..=iterations {
            let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15));
            fs::write(&path, mutate(&original, &headers, &mut rng)).unwrap();
            if let Err(p) = catch_unwind(AssertUnwindSafe(|| exercise(&path))) {
                let msg = p
                    .downcast_ref::<String>()
                    .cloned()
                    .or_else(|| p.downcast_ref::<&str>().map(std::string::ToString::to_string))
                    .unwrap_or_default();
                let at = LOCATION.lock().unwrap().clone();
                failures.entry(at.clone()).or_insert_with(|| format!("{at}: {msg} ({name} seed {seed})"));
            }
        }
    }
    std::panic::set_hook(default_hook);
    assert!(failures.is_empty(), "{:#?}", failures.values().collect::<Vec<_>>());
}
