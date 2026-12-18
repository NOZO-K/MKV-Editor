//! Well formed files holding absurd numbers: refused or clamped, never wrapped into wrong values.

use mkv::MkvFile;
use std::{fs, path::PathBuf};

/// An element with an 8-byte size field.
fn element(id: u32, payload: &[u8]) -> Vec<u8> {
    let id: Vec<u8> = id.to_be_bytes().into_iter().skip_while(|&b| b == 0).collect();
    let mut size = (payload.len() as u64).to_be_bytes();
    size[0] = 0x01;
    [&id[..], &size, payload].concat()
}

fn uint(id: u32, value: u64) -> Vec<u8> {
    element(id, &value.to_be_bytes())
}

/// A file with one SRT track holding one line.
fn file(name: &str, scale: u64, cluster_time: u64, duration: u64) -> PathBuf {
    let header = element(0x1A45_DFA3, &element(0x4282, b"matroska"));
    let info = element(0x1549_A966, &uint(0x002A_D7B1, scale));
    let track = [uint(0xD7, 1), uint(0x83, 0x11), element(0x86, b"S_TEXT/UTF8")].concat();
    let tracks = element(0x1654_AE6B, &element(0xAE, &track));
    let group = [element(0xA1, &[0x81, 0, 0, 0, b'h', b'i']), uint(0x9B, duration)].concat();
    let cluster = element(0x1F43_B675, &[uint(0xE7, cluster_time), element(0xA0, &group)].concat());
    let segment = element(0x1853_8067, &[info, tracks, cluster].concat());
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}.mkv"));
    fs::write(&path, [header, segment].concat()).unwrap();
    path
}

#[test]
fn a_zero_timestamp_scale_is_refused() {
    assert!(matches!(MkvFile::open(&file("zero_scale", 0, 0, 1000)), Err(mkv::Error::Damaged(_))));
}

#[test]
fn a_cluster_time_beyond_the_signed_range_is_refused() {
    assert!(matches!(MkvFile::open(&file("late_cluster", 1_000_000, u64::MAX, 1000)), Err(mkv::Error::Damaged(_))));
}

#[test]
fn absurd_durations_and_scales_are_clamped() {
    for (name, scale, time, duration) in
        [("long_line", 1_000_000, 5, u64::MAX), ("huge_scale", u64::MAX, i64::MAX as u64, 1000)]
    {
        let f = MkvFile::open(&file(name, scale, time, duration)).unwrap();
        let track = subs::editable_tracks(&f)[0];
        let enc = subs::encoding_by_name("UTF-8");
        let cues = subs::load_cues(&f, track, enc).unwrap();
        assert!(cues[0].start_ms >= 0 && cues[0].duration_ms.unwrap() > 0, "{name}: {:?}", cues[0]);
        subs::export(&f, track, &cues, enc).unwrap();
    }
}
