//! Export of a track to a standalone subtitle file (`.srt`, `.ass`, `.ssa`, `.vtt`), always in UTF-8.

use crate::{block_text, decode, editable_kind, prefix_len, text_kind, Cue, Error};
use encoding_rs::Encoding;
use mkv::{MkvFile, Track};
use std::{
    fs,
    io::{self, Write},
    path::Path,
};

/// Used when a block stores no duration.
const DEFAULT_DURATION_MS: i64 = 2000;

/// File extension matching the format of a track.
pub fn export_extension(codec_id: &str) -> Option<&'static str> {
    match codec_id {
        "S_TEXT/UTF8" | "S_TEXT/ASCII" => Some("srt"),
        "S_TEXT/ASS" => Some("ass"),
        "S_TEXT/SSA" => Some("ssa"),
        "S_TEXT/WEBVTT" => Some("vtt"),
        _ => None,
    }
}

/// Builds the content of the subtitle file from `cues` (in time order), pending edits included.
/// `enc` is the encoding the cues were decoded with.
/// A line as `export_lines` needs it: one from the file, or one not saved yet.
pub struct ExportLine {
    pub start_ms: i64,
    pub duration_ms: Option<i64>,
    /// The block's bytes before the text (ASS fields).
    pub prefix: Vec<u8>,
    pub text: String,
}

impl From<&Cue> for ExportLine {
    fn from(c: &Cue) -> Self {
        Self { start_ms: c.start_ms, duration_ms: c.duration_ms, prefix: c.prefix.clone(), text: c.text.clone() }
    }
}

impl ExportLine {
    /// The export view of a line that `new_line` built.
    pub fn unsaved(track: &Track, line: &edit::Insert, start_ms: i64, end_ms: i64, text: &str) -> Self {
        let prefix = text_kind(&track.codec_id).map_or(0, |kind| prefix_len(kind, &line.data));
        Self { start_ms, duration_ms: Some(end_ms - start_ms), prefix: line.data[..prefix].to_vec(), text: text.into() }
    }
}

pub fn export(file: &MkvFile, track: &Track, cues: &[Cue], enc: &'static Encoding) -> Result<String, Error> {
    export_lines(file, track, &cues.iter().map(ExportLine::from).collect::<Vec<_>>(), enc)
}

/// Like `export`, for `lines` in time order.
pub fn export_lines(
    file: &MkvFile,
    track: &Track,
    cues: &[ExportLine],
    enc: &'static Encoding,
) -> Result<String, Error> {
    editable_kind(track)?;
    let format = export_extension(&track.codec_id).ok_or(Error::NotText(track.number))?;
    let header = track
        .codec_private
        .map_or_else(String::new, |(at, len)| header_text(&file.bytes()[at as usize..(at + len) as usize], enc));
    Ok(match format {
        "srt" => srt(cues),
        "vtt" => vtt(&header, cues),
        _ => ass(&header, cues, format == "ssa", enc),
    })
}

/// Writes an exported file. The source video is never accepted as the destination.
/// Without `overwrite`, an existing file is left alone.
pub fn write_export(source: &Path, destination: &Path, content: &str, overwrite: bool) -> io::Result<()> {
    let is_video = destination.extension().is_some_and(|e| e.eq_ignore_ascii_case("mkv"));
    let is_source = matches!((source.canonicalize(), destination.canonicalize()), (Ok(a), Ok(b)) if a == b);
    if is_video || is_source {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "subtitles cannot be exported over an .mkv file"));
    }
    let mut options = fs::OpenOptions::new();
    options.write(true);
    if overwrite {
        options.create(true).truncate(true);
    } else {
        options.create_new(true);
    }
    options.open(destination)?.write_all(content.as_bytes())
}

/// CodecPrivate should be UTF-8; old files may use the same legacy encoding as their lines.
fn header_text(bytes: &[u8], enc: &'static Encoding) -> String {
    let text = match std::str::from_utf8(bytes) {
        Ok(s) => s.to_string(),
        Err(_) => decode(bytes, enc).0,
    };
    text.trim_start_matches('\u{feff}').trim_end_matches('\0').replace("\r\n", "\n").trim_end().to_string()
}

fn end_ms(cues: &[ExportLine], i: usize) -> i64 {
    let start = cues[i].start_ms;
    if let Some(d) = cues[i].duration_ms {
        start.saturating_add(d)
    } else {
        let next = cues[i + 1..].iter().map(|c| c.start_ms).find(|&s| s > start);
        let longest = start.saturating_add(DEFAULT_DURATION_MS);
        next.map_or(longest, |n| n.min(longest))
    }
}

/// `hh:mm:ss<sep>mmm`
fn stamp(ms: i64, separator: char) -> String {
    let ms = ms.max(0);
    format!("{:02}:{:02}:{:02}{separator}{:03}", ms / 3_600_000, ms / 60_000 % 60, ms / 1000 % 60, ms % 1000)
}

/// `h:mm:ss.cc`
fn ass_stamp(ms: i64) -> String {
    let cs = (ms.max(0) + 5) / 10;
    format!("{}:{:02}:{:02}.{:02}", cs / 360_000, cs / 6000 % 60, cs / 100 % 60, cs % 100)
}

/// In SRT and WebVTT an empty line ends the cue, so none may remain inside the text.
fn without_empty_lines(text: &str) -> String {
    text.lines().filter(|l| !l.trim().is_empty()).collect::<Vec<_>>().join("\n")
}

fn srt(cues: &[ExportLine]) -> String {
    let mut out = String::new();
    for (i, c) in cues.iter().enumerate() {
        let (start, end) = (stamp(c.start_ms, ','), stamp(end_ms(cues, i), ','));
        out += &format!("{}\n{start} --> {end}\n{}\n\n", i + 1, without_empty_lines(&c.text));
    }
    out
}

fn vtt(header: &str, cues: &[ExportLine]) -> String {
    let mut out = match header {
        "" => "WEBVTT".to_string(),
        h if h.starts_with("WEBVTT") => h.to_string(),
        h => format!("WEBVTT\n\n{h}"),
    };
    out += "\n\n";
    for (i, c) in cues.iter().enumerate() {
        let (start, end) = (stamp(c.start_ms, '.'), stamp(end_ms(cues, i), '.'));
        out += &format!("{start} --> {end}\n{}\n\n", without_empty_lines(&c.text));
    }
    out
}

/// A block stores `ReadOrder,Layer,Style,Name,MarginL,MarginR,MarginV,Effect,Text`: the times come
/// from the container and ReadOrder gives the order of the lines in the original script.
fn ass(header: &str, cues: &[ExportLine], ssa: bool, enc: &'static Encoding) -> String {
    let mut events: Vec<(u64, String)> = cues
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let prefix = decode(&c.prefix, enc).0;
            let mut fields: Vec<&str> = prefix.split(',').collect();
            if fields.len() < 9 {
                fields = vec!["", "0", "Default", "", "0", "0", "0", "", ""];
            }
            let read_order = fields[0].trim().parse().unwrap_or(u64::MAX);
            let layer = if ssa { "Marked=0" } else { fields[1] };
            let line = format!(
                "Dialogue: {layer},{},{},{},{}",
                ass_stamp(c.start_ms),
                ass_stamp(end_ms(cues, i)),
                fields[2..8].join(","),
                block_text(&c.text, true)
            );
            (read_order, line)
        })
        .collect();
    events.sort_by_key(|e| e.0); // stable: equal numbers stay in time order
    insert_events(header, events.into_iter().map(|e| e.1).collect(), ssa)
}

/// Places the Dialogue lines at the end of the `[Events]` section of the header, creating the
/// section if needed. Sections following it are kept after the lines.
fn insert_events(header: &str, events: Vec<String>, ssa: bool) -> String {
    let first = if ssa { "Marked" } else { "Layer" };
    let format = format!("Format: {first}, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text");
    let mut lines: Vec<String> = header.lines().map(str::to_string).collect();
    let section = lines.iter().position(|l| l.trim().eq_ignore_ascii_case("[Events]"));
    let section = section.unwrap_or_else(|| {
        if !lines.is_empty() {
            lines.push(String::new());
        }
        lines.push("[Events]".into());
        lines.len() - 1
    });
    let next = lines[section + 1..].iter().position(|l| l.starts_with('['));
    let mut at = next.map_or(lines.len(), |n| section + 1 + n);
    while lines[at - 1].trim().is_empty() {
        at -= 1;
    }
    let mut block = Vec::new();
    if !lines[section + 1..at].iter().any(|l| l.starts_with("Format:")) {
        block.push(format);
    }
    block.extend(events);
    lines.splice(at..at, block);
    lines.join("\n") + "\n"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timestamps() {
        assert_eq!(stamp(3_723_456, ','), "01:02:03,456");
        assert_eq!(ass_stamp(3_723_456), "1:02:03.46");
        assert_eq!(ass_stamp(59_996), "0:01:00.00");
    }

    #[test]
    fn empty_lines_are_removed_from_a_cue() {
        assert_eq!(without_empty_lines("a\r\n\r\nb\n"), "a\nb");
    }

    #[test]
    fn dialogue_lines_stay_inside_the_events_section() {
        let header = "[Script Info]\n\n[Events]\nFormat: Layer, Text\n\n[Fonts]\nx";
        let out = insert_events(header, vec!["Dialogue: 1".into()], false);
        assert_eq!(out, "[Script Info]\n\n[Events]\nFormat: Layer, Text\nDialogue: 1\n\n[Fonts]\nx\n");
    }

    #[test]
    fn missing_events_section_is_created() {
        let out = insert_events("", vec!["Dialogue: 1".into()], true);
        assert!(out.starts_with("[Events]\nFormat: Marked, Start"), "{out}");
        assert!(out.ends_with("Dialogue: 1\n"));
    }
}
