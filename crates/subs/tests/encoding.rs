use mkv::MkvFile;
use std::{
    fs,
    path::{Path, PathBuf},
};

const SRT: u64 = 3;

/// A copy of the sample whose SRT lines are rewritten as `lines`, in `encoding`.
fn sample_with(name: &str, lines: &[&str], encoding: &str) -> PathBuf {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}.mkv"));
    fs::copy(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../testdata/sample.mkv"), &path).unwrap();
    let file = MkvFile::open(&path).unwrap();
    let track = file.tracks.iter().find(|t| t.number == SRT).unwrap().clone();
    let enc = subs::encoding_by_name(encoding);
    let mut cues = subs::load_cues(&file, &track, enc).unwrap();
    for (cue, line) in cues.iter_mut().zip(lines.iter().cycle()) {
        cue.text = line.to_string();
    }
    let plan = edit::plan(&file, &subs::pending_edits(&cues, enc).unwrap(), true).unwrap();
    drop(file);
    edit::apply(&path, &plan).unwrap();
    path
}

fn detected(path: &Path) -> &'static str {
    let file = MkvFile::open(path).unwrap();
    let track = file.tracks.iter().find(|t| t.number == SRT).unwrap();
    subs::auto_encoding(&file, track).unwrap().name()
}

#[test]
fn utf8_is_kept_when_the_bytes_allow_it() {
    let ascii = sample_with("enc_ascii", &["Hello there"], "UTF-8");
    assert_eq!(detected(&ascii), "UTF-8");
    let accented = sample_with("enc_utf8", &["Où étiez-vous passés ?"], "UTF-8");
    assert_eq!(detected(&accented), "UTF-8");
}

#[test]
fn legacy_encoding_is_detected() {
    let lines = ["Où étiez-vous passés, à la fin ?", "Ça a été très désagréable, même après l'été."];
    let path = sample_with("enc_1252", &lines, "windows-1252");
    assert_eq!(detected(&path), "windows-1252");
}

#[test]
fn unsupported_names_are_not_silently_replaced() {
    assert!(subs::known_encoding("windows-1250").is_some());
    assert!(subs::known_encoding("UTF-16LE").is_none());
    assert!(subs::known_encoding("klingon").is_none());
}
