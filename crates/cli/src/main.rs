use mkv::{ids, MkvFile, TrackKind};
use std::{collections::BTreeMap, path::Path, process::ExitCode};

fn name_of(id: u32) -> String {
    match id {
        ids::SEEK_HEAD => "SeekHead".into(),
        ids::INFO => "Info".into(),
        ids::TRACKS => "Tracks".into(),
        ids::CLUSTERS => "Cluster".into(),
        ids::CUES => "Cues".into(),
        ids::TAGS => "Tags".into(),
        ids::ATTACHMENTS => "Attachments".into(),
        ids::CHAPTERS => "Chapters".into(),
        ebml::ID_VOID => "Void".into(),
        other => format!("0x{other:X}"),
    }
}

fn list(path: &Path) -> Result<(), mkv::Error> {
    let f = MkvFile::open(path)?;
    let seg = f.segment();
    println!("Segment @{} data={} bytes", seg.offset, seg.data_len());

    println!("\nTop-level layout:");
    let mut counts: BTreeMap<String, (usize, u64)> = BTreeMap::new();
    for h in &f.top_level {
        let e = counts.entry(name_of(h.id)).or_default();
        e.0 += 1;
        e.1 += h.end - h.offset;
    }
    for (n, (c, b)) in &counts {
        println!("  {n:<12} x{c:<5} {b} bytes");
    }

    println!("\nTracks:");
    for t in &f.tracks {
        let kind = match t.kind {
            TrackKind::Video => "video",
            TrackKind::Audio => "audio",
            TrackKind::Subtitle => "subtitle",
            TrackKind::Other(_) => "other",
        };
        print!(
            "  #{:<2} {:<9} {:<14} lang={}",
            t.number,
            kind,
            t.codec_id,
            t.language.as_deref().unwrap_or("-")
        );
        if t.kind == TrackKind::Subtitle {
            let blocks = f.subtitle_blocks(t.number)?;
            print!("  blocks={}", blocks.len());
        }
        println!();
    }
    Ok(())
}

type Encoding = &'static encoding_rs::Encoding;

/// The `--encoding` choice, or else what the track's bytes call for.
fn encoding_for(f: &MkvFile, track: u64, chosen: Option<Encoding>) -> Encoding {
    if let Some(enc) = chosen {
        return enc;
    }
    let detected = f.tracks.iter().find(|t| t.number == track).and_then(|t| subs::auto_encoding(f, t).ok());
    let enc = detected.unwrap_or(encoding_rs::UTF_8);
    if enc != encoding_rs::UTF_8 {
        eprintln!("(encoding detected: {}; use --encoding to choose another)", enc.name());
    }
    enc
}

fn dump(path: &Path, track: u64, chosen: Option<Encoding>) -> Result<(), mkv::Error> {
    let f = MkvFile::open(path)?;
    let enc = encoding_for(&f, track, chosen);
    for b in f.subtitle_blocks(track)? {
        let (text, _) = subs::decode(&f.bytes()[b.text_offset as usize..(b.text_offset + b.text_len) as usize], enc);
        println!("{:>8} +{:<6} @{:<8} {}", b.timestamp, b.duration.unwrap_or(0), b.text_offset, text.replace('\n', "\\n"));
    }
    Ok(())
}

fn set(path: &Path, track: u64, index: usize, text: &str, chosen: Option<Encoding>, allow_rewrite: bool) -> Result<(), Box<dyn std::error::Error>> {
    match edit::recover(path)? {
        edit::Recovery::RolledBack => eprintln!("(rolled back an interrupted edit)"),
        edit::Recovery::Completed => eprintln!("(finished an interrupted edit)"),
        edit::Recovery::Nothing => {}
    }
    let f = MkvFile::open(path)?;
    let t = f.tracks.iter().find(|t| t.number == track).ok_or("no such track")?.clone();
    let enc = encoding_for(&f, track, chosen);
    let mut cues = subs::load_cues(&f, &t, enc)?;
    let cue = cues.get_mut(index.checked_sub(1).ok_or("index is 1-based")?).ok_or("no such cue")?;
    cue.text = text.replace("\\n", "\n");
    let edits = subs::pending_edits(&cues, enc)?;
    let plan = edit::plan(&f, &edits, allow_rewrite)?;
    println!("level={:?} bytes_written={} file_len {} -> {}", plan.level, plan.bytes_written(), plan.orig_len, plan.new_len);
    drop(f);
    edit::apply(path, &plan)?;
    Ok(())
}

fn delete(path: &Path, track: u64, index: usize, compact: bool, allow_rewrite: bool) -> Result<(), Box<dyn std::error::Error>> {
    let f = MkvFile::open(path)?;
    let t = f.tracks.iter().find(|t| t.number == track).ok_or("no such track")?.clone();
    // Deleting writes no text: the encoding is irrelevant.
    let cues = subs::load_cues(&f, &t, encoding_rs::UTF_8)?;
    let cue = cues.get(index.checked_sub(1).ok_or("index is 1-based")?).ok_or("no such cue")?;
    let freed = cue.block.container.end - cue.block.container.offset;
    let plan = edit::plan_with(&f, &[], &[cue.block], edit::Options { allow_rewrite, compact_deletions: compact })?;
    println!("level={:?} freed={} bytes file_len {} -> {}", plan.level, freed, plan.orig_len, plan.new_len);
    drop(f);
    edit::apply(path, &plan)?;
    Ok(())
}

fn add(path: &Path, track: u64, start: &str, end: &str, text: &str, chosen: Option<Encoding>, allow_rewrite: bool) -> Result<(), Box<dyn std::error::Error>> {
    edit::recover(path)?;
    let f = MkvFile::open(path)?;
    let t = f.tracks.iter().find(|t| t.number == track).ok_or("no such track")?.clone();
    let enc = encoding_for(&f, track, chosen);
    let cues = subs::load_cues(&f, &t, enc)?;
    let time = |s: &str| subs::parse_time(s).ok_or("invalid time (expected h:mm:ss.mmm)");
    let line = subs::new_line(&f, &t, &cues, time(start)?, time(end)?, &text.replace("\\n", "\n"), enc)?;
    let opts = edit::Options { allow_rewrite, compact_deletions: false };
    let plan = edit::plan_full(&f, &[], &[], &[line], opts)?;
    println!("level={:?} bytes_written={} file_len {} -> {}", plan.level, plan.bytes_written(), plan.orig_len, plan.new_len);
    drop(f);
    edit::apply(path, &plan)?;
    Ok(())
}

fn export(path: &Path, track: u64, destination: &Path, chosen: Option<Encoding>) -> Result<(), Box<dyn std::error::Error>> {
    let f = MkvFile::open(path)?;
    let t = f.tracks.iter().find(|t| t.number == track).ok_or("no such track")?;
    let enc = encoding_for(&f, track, chosen);
    let cues = subs::load_cues(&f, t, enc)?;
    let damaged = cues.iter().filter(|c| c.had_decode_errors).count();
    if damaged > 0 {
        eprintln!("warning: {damaged} line(s) have bytes that are invalid in {}; try another encoding", enc.name());
    }
    subs::write_export(path, destination, &subs::export(&f, t, &cues, enc)?, false)?;
    println!("{} line(s) exported", cues.len());
    Ok(())
}

fn verify(path: &Path) -> Result<(), mkv::Error> {
    let f = MkvFile::open(path)?;
    let mut with_crc = 0;
    let mut bad = 0;
    for h in &f.top_level {
        if let Some(i) = mkv::cluster_crc(f.bytes(), h) {
            with_crc += 1;
            if i.stored != i.computed {
                bad += 1;
                println!("BAD CRC element 0x{:X} @{}: stored {:08x} computed {:08x}", h.id, h.offset, i.stored, i.computed);
            }
        }
    }
    let index_problems = mkv::check_index(&f);
    for p in &index_problems {
        println!("INDEX: {p}");
    }
    println!(
        "clusters={} elements_with_crc={} bad_crc={} index_refs={} index_problems={}",
        f.clusters.len(), with_crc, bad, mkv::index_refs(&f).len(), index_problems.len()
    );
    Ok(())
}

fn main() -> ExitCode {
    let mut args: Vec<String> = std::env::args().collect();
    let allow_rewrite = args.iter().any(|a| a == "--allow-rewrite");
    args.retain(|a| a != "--allow-rewrite");
    // `--encoding <name>`, or a trailing positional name for `set` and `export`.
    let mut encoding = None;
    if let Some(i) = args.iter().position(|a| a == "--encoding") {
        if i + 1 >= args.len() {
            eprintln!("--encoding needs a name, e.g. --encoding windows-1252");
            return ExitCode::from(2);
        }
        encoding = Some(args.remove(i + 1));
        args.remove(i);
    }
    let positional = match args.get(1).map(String::as_str) {
        Some("set") => args.get(6).cloned(),
        Some("export") => args.get(5).cloned(),
        _ => None,
    };
    let encoding = match encoding.or(positional) {
        Some(name) => match subs::known_encoding(&name) {
            Some(enc) => Some(enc),
            None => {
                eprintln!("unknown or unsupported encoding: {name}");
                return ExitCode::from(2);
            }
        },
        None => None,
    };
    let res = match args.get(1).map(String::as_str) {
        Some("list") if args.len() == 3 => list(Path::new(&args[2])),
        Some("dump") if args.len() == 4 => match args[3].parse() {
            Ok(t) => dump(Path::new(&args[2]), t, encoding),
            Err(_) => {
                eprintln!("track must be a number");
                return ExitCode::from(2);
            }
        },
        Some("delete") if args.len() >= 5 => {
            let (Ok(t), Ok(i)) = (args[3].parse(), args[4].parse()) else {
                eprintln!("track and cue index must be numbers");
                return ExitCode::from(2);
            };
            let compact = args.iter().any(|a| a == "--compact");
            if let Err(e) = delete(Path::new(&args[2]), t, i, compact, allow_rewrite) {
                eprintln!("error: {e}");
                return ExitCode::FAILURE;
            }
            Ok(())
        }
        Some("add") if args.len() == 7 => {
            let Ok(t) = args[3].parse() else {
                eprintln!("track must be a number");
                return ExitCode::from(2);
            };
            if let Err(e) = add(Path::new(&args[2]), t, &args[4], &args[5], &args[6], encoding, allow_rewrite) {
                eprintln!("error: {e}");
                return ExitCode::FAILURE;
            }
            Ok(())
        }
        Some("export") if args.len() == 5 || args.len() == 6 => {
            let Ok(t) = args[3].parse() else {
                eprintln!("track must be a number");
                return ExitCode::from(2);
            };
            if let Err(e) = export(Path::new(&args[2]), t, Path::new(&args[4]), encoding) {
                eprintln!("error: {e}");
                return ExitCode::FAILURE;
            }
            Ok(())
        }
        Some("verify") if args.len() == 3 => verify(Path::new(&args[2])),
        Some("set") if args.len() >= 6 => {
            let (Ok(t), Ok(i)) = (args[3].parse(), args[4].parse()) else {
                eprintln!("track and cue index must be numbers");
                return ExitCode::from(2);
            };
            if let Err(e) = set(Path::new(&args[2]), t, i, &args[5], encoding, allow_rewrite) {
                eprintln!("error: {e}");
                return ExitCode::FAILURE;
            }
            Ok(())
        }
        _ => {
            eprintln!("usage: mkvsub list <file.mkv>\n       mkvsub dump <file.mkv> <track-number>\n       mkvsub set <file.mkv> <track> <cue#> <text> [encoding] [--allow-rewrite]   (edits IN PLACE)\n       mkvsub delete <file.mkv> <track> <cue#> [--compact] [--allow-rewrite]   (default: space becomes a Void)\n       mkvsub add <file.mkv> <track> <start> <end> <text> [--allow-rewrite]\n       (add --encoding <name> to dump/set/add/export; detected from the track by default)\n       mkvsub export <file.mkv> <track> <output.srt|ass|ssa|vtt> [encoding]\n       mkvsub verify <file.mkv>   (cluster CRC check)");
            return ExitCode::from(2);
        }
    };
    match res {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}
