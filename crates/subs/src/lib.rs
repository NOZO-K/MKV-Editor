//! Subtitle model: decoding/encoding with a user-selected character encoding, cue list, pending edits.

mod export;

pub use export::{export, export_extension, export_lines, write_export, ExportLine};

use chardetng::{EncodingDetector, Iso2022JpDetection, Utf8Detection};
pub use encoding_rs::Encoding;
use mkv::{MkvFile, SubtitleBlock, Track, TrackKind};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum Error {
    #[error(transparent)]
    Mkv(#[from] mkv::Error),
    #[error("cue #{index}: character '{ch}' cannot be represented in {encoding}")]
    Unmappable { index: usize, ch: char, encoding: &'static str },
    #[error("track {0} is not an editable text subtitle track")]
    NotText(u64),
    #[error("track {0} is compressed or encrypted, which is not supported for editing")]
    Encoded(u64),
    #[error("the end time must be after the start time")]
    BadTimes,
    #[error("the text is empty")]
    EmptyText,
}

/// Encodings offered for display/saving (WHATWG names; note ISO-8859-1 maps to windows-1252).
pub const ENCODINGS: &[&str] = &[
    "UTF-8",
    "windows-1252",
    "ISO-8859-2",
    "ISO-8859-15",
    "windows-1250",
    "windows-1251",
    "windows-1253",
    "windows-1254",
    "windows-1256",
    "KOI8-R",
    "Shift_JIS",
    "EUC-JP",
    "GBK",
    "Big5",
    "EUC-KR",
];

pub fn encoding_by_name(name: &str) -> &'static Encoding {
    Encoding::for_label(name.as_bytes()).unwrap_or(encoding_rs::UTF_8)
}

/// Like `encoding_by_name`, but `None` for a name that is not an encoding this program can write.
pub fn known_encoding(name: &str) -> Option<&'static Encoding> {
    // UTF-16 can be decoded but not encoded.
    Encoding::for_label(name.as_bytes()).filter(|&e| e.output_encoding() == e)
}

/// Decodes bytes; second value is true if invalid sequences were replaced by U+FFFD.
pub fn decode(bytes: &[u8], enc: &'static Encoding) -> (String, bool) {
    let (s, _, had_errors) = enc.decode(bytes);
    (s.into_owned(), had_errors)
}

/// Encodes text; fails (instead of silently losing data) when a character is not representable.
pub fn encode(text: &str, enc: &'static Encoding) -> Result<Vec<u8>, char> {
    let (bytes, used, had_errors) = enc.encode(text);
    if had_errors || used != enc {
        let bad = text
            .chars()
            .find(|c| {
                let mut b = [0u8; 4];
                enc.encode(c.encode_utf8(&mut b)).2
            })
            .unwrap_or('?');
        return Err(bad);
    }
    Ok(bytes.into_owned())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextKind {
    Plain,
    /// ASS/SSA: `ReadOrder,Layer,Style,Name,MarginL,MarginR,MarginV,Effect,Text` – only Text is edited.
    Ass,
}

pub fn text_kind(codec_id: &str) -> Option<TextKind> {
    match codec_id {
        "S_TEXT/UTF8" | "S_TEXT/ASCII" | "S_TEXT/WEBVTT" => Some(TextKind::Plain),
        "S_TEXT/ASS" | "S_TEXT/SSA" => Some(TextKind::Ass),
        _ => None,
    }
}

/// Length of the non-text prefix of a block's frame data.
fn prefix_len(kind: TextKind, data: &[u8]) -> usize {
    if kind == TextKind::Plain {
        return 0;
    }
    let mut commas = 0;
    for (i, &b) in data.iter().enumerate() {
        if b == b',' {
            commas += 1;
            if commas == 8 {
                return i + 1;
            }
        }
    }
    0
}

#[derive(Debug, Clone)]
pub struct Cue {
    /// 1-based position in time order.
    pub index: usize,
    pub start_ms: i64,
    pub duration_ms: Option<i64>,
    pub block: SubtitleBlock,
    /// Untouched bytes preceding the text (ASS fields), kept verbatim on save.
    pub prefix: Vec<u8>,
    pub original: String,
    pub text: String,
    pub had_decode_errors: bool,
}

impl Cue {
    pub fn is_modified(&self) -> bool {
        self.text != self.original
    }
}

/// The kind of text `track` holds, or why it cannot be edited.
fn editable_kind(track: &Track) -> Result<TextKind, Error> {
    let kind = text_kind(&track.codec_id).ok_or(Error::NotText(track.number))?;
    if track.content_encoded {
        return Err(Error::Encoded(track.number));
    }
    Ok(kind)
}

pub fn editable_tracks(file: &MkvFile) -> Vec<&Track> {
    file.tracks.iter().filter(|t| t.kind == TrackKind::Subtitle && editable_kind(t).is_ok()).collect()
}

/// Number of text subtitle tracks left out of `editable_tracks` because they are compressed
/// or encrypted.
pub fn encoded_text_tracks(file: &MkvFile) -> usize {
    file.tracks
        .iter()
        .filter(|t| t.kind == TrackKind::Subtitle && matches!(editable_kind(t), Err(Error::Encoded(_))))
        .count()
}

pub fn load_cues(file: &MkvFile, track: &Track, enc: &'static Encoding) -> Result<Vec<Cue>, Error> {
    let kind = editable_kind(track)?;
    let mut blocks = file.subtitle_blocks(track.number)?;
    blocks.sort_by_key(|b| b.timestamp);
    let buf = file.bytes();
    Ok(blocks
        .into_iter()
        .enumerate()
        .map(|(i, b)| {
            let data = &buf[b.text_offset as usize..(b.text_offset + b.text_len) as usize];
            let p = prefix_len(kind, data);
            let (text, errs) = decode(&data[p..], enc);
            Cue {
                index: i + 1,
                start_ms: file.ticks_to_ms(b.timestamp),
                duration_ms: b.duration.map(|d| file.ticks_to_ms(signed(d))),
                block: b,
                prefix: data[..p].to_vec(),
                original: text.clone(),
                text,
                had_decode_errors: errs,
            }
        })
        .collect())
}

/// Builds the edits for every modified cue. Unmodified cues are never rewritten
/// (their original bytes are preserved even if the chosen encoding decodes them lossily).
pub fn pending_edits(cues: &[Cue], enc: &'static Encoding) -> Result<Vec<edit::Edit>, Error> {
    let mut out = Vec::new();
    for c in cues.iter().filter(|c| c.is_modified()) {
        let text = block_text(&c.text, !c.prefix.is_empty());
        let body = encode(&text, enc).map_err(|ch| Error::Unmappable { index: c.index, ch, encoding: enc.name() })?;
        let mut data = c.prefix.clone();
        data.extend(body);
        out.push(edit::Edit { block: c.block, new_data: data });
    }
    Ok(out)
}

/// ASS stores a line break as the two characters `\N`; a raw newline is not valid there.
fn block_text(text: &str, is_ass: bool) -> String {
    if is_ass {
        text.replace("\r\n", "\\N").replace('\n', "\\N")
    } else {
        text.to_string()
    }
}

fn ticks(file: &MkvFile, ms: i64) -> i64 {
    let ticks = i128::from(ms) * 1_000_000 / i128::from(file.timestamp_scale.max(1));
    ticks.clamp(i64::MIN.into(), i64::MAX.into()) as i64
}

/// A duration read from the file, as a signed time: an absurdly long one stays long.
fn signed(duration: u64) -> i64 {
    i64::try_from(duration).unwrap_or(i64::MAX)
}

/// New times for a line of the file; `end_ms` is `None` to leave a line without duration that way.
/// A side that does not change keeps its exact value in ticks.
pub fn retime(file: &MkvFile, cue: &Cue, start_ms: i64, end_ms: Option<i64>) -> Result<edit::Retime, Error> {
    if start_ms < 0 || end_ms.is_some_and(|end| end <= start_ms) {
        return Err(Error::BadTimes);
    }
    let block = cue.block;
    let timestamp = if start_ms == cue.start_ms { block.timestamp } else { ticks(file, start_ms) };
    let old_end_ms = cue.duration_ms.map(|d| cue.start_ms.saturating_add(d));
    let duration = match end_ms {
        None => block.duration,
        Some(end) => {
            let end = match block.duration {
                Some(d) if Some(end) == old_end_ms => block.timestamp.saturating_add(signed(d)),
                _ => ticks(file, end),
            };
            Some(end.saturating_sub(timestamp).max(1) as u64)
        }
    };
    Ok(edit::Retime { block, timestamp, duration })
}

/// Builds a new line for `track`. For ASS, the style is copied from the line preceding it and
/// it takes the smallest ReadOrder unused by `cues` and by `others`, the new lines already built
/// for the same save.
#[allow(clippy::too_many_arguments)] // one per property of the line, plus its context
pub fn new_line(
    file: &MkvFile,
    track: &Track,
    cues: &[Cue],
    start_ms: i64,
    end_ms: i64,
    text: &str,
    enc: &'static Encoding,
    others: &[edit::Insert],
) -> Result<edit::Insert, Error> {
    let kind = editable_kind(track)?;
    if start_ms < 0 || end_ms <= start_ms {
        return Err(Error::BadTimes);
    }
    if text.trim().is_empty() {
        return Err(Error::EmptyText);
    }
    let mut data = Vec::new();
    if kind == TextKind::Ass {
        let field = |c: &Cue, n: usize| c.prefix.split(|&b| b == b',').nth(n).map(<[u8]>::to_vec);
        // Smallest unused ReadOrder: a re-added line gets the deleted one's number back, so it
        // takes no more bytes than before and keeps its place when the track is extracted.
        let number = |f: &[u8]| std::str::from_utf8(f).ok()?.trim().parse::<u64>().ok();
        let used: std::collections::HashSet<u64> = cues
            .iter()
            .filter_map(|c| number(&field(c, 0)?))
            .chain(others.iter().filter_map(|i| number(i.data.split(|&b| b == b',').next()?)))
            .collect();
        let read_order = (0u64..).find(|n| !used.contains(n)).unwrap_or(0);
        let style = cues
            .iter()
            .rev()
            .find(|c| c.start_ms <= start_ms)
            .or_else(|| cues.first())
            .and_then(|c| field(c, 2))
            .unwrap_or_else(|| b"Default".to_vec());
        data.extend(format!("{read_order},0,").into_bytes());
        data.extend(style);
        data.extend_from_slice(b",,0,0,0,,");
    }
    let body = encode(&block_text(text, kind == TextKind::Ass), enc).map_err(|ch| Error::Unmappable {
        index: 0,
        ch,
        encoding: enc.name(),
    })?;
    data.extend(body);
    Ok(edit::Insert {
        track: track.number,
        timestamp: ticks(file, start_ms),
        duration: ticks(file, end_ms - start_ms).max(1) as u64,
        data,
    })
}

/// Parses `h:mm:ss.mmm`, `mm:ss.mmm` or `ss.mmm` (`,` also accepted as decimal separator).
pub fn parse_time(s: &str) -> Option<i64> {
    let s = s.trim().replace(',', ".");
    let mut parts: Vec<&str> = s.split(':').collect();
    if parts.len() > 3 {
        return None;
    }
    let last = parts.pop()?;
    let (sec, frac) = last.split_once('.').unwrap_or((last, ""));
    let digits = |t: &str| !t.is_empty() && t.len() <= 6 && t.bytes().all(|b| b.is_ascii_digit());
    if !digits(sec) || !(frac.is_empty() || digits(frac) && frac.len() <= 3) {
        return None;
    }
    let mut total = 0i64;
    for p in parts {
        if !digits(p) {
            return None;
        }
        total = total * 60 + p.parse::<i64>().ok()?;
    }
    let ms: i64 = format!("{frac:0<3}").parse().ok()?;
    Some((total * 60 + sec.parse::<i64>().ok()?) * 1000 + ms)
}

/// Best-guess encoding of the subtitle text bytes of a track.
pub fn detect_encoding(file: &MkvFile, track: &Track) -> Result<&'static Encoding, Error> {
    let kind = editable_kind(track)?;
    let buf = file.bytes();
    let mut det = EncodingDetector::new(Iso2022JpDetection::Allow);
    for b in file.subtitle_blocks(track.number)? {
        let data = &buf[b.text_offset as usize..(b.text_offset + b.text_len) as usize];
        det.feed(&data[prefix_len(kind, data)..], false);
    }
    det.feed(b"", true);
    Ok(det.guess(None, Utf8Detection::Allow))
}

/// The encoding to open a track with: UTF-8, as the Matroska format requires, unless the bytes
/// say otherwise. A track that is mostly valid UTF-8 with a few damaged lines stays UTF-8.
pub fn auto_encoding(file: &MkvFile, track: &Track) -> Result<&'static Encoding, Error> {
    let kind = editable_kind(track)?;
    let buf = file.bytes();
    let (mut accented, mut invalid) = (0usize, 0usize);
    for b in file.subtitle_blocks(track.number)? {
        let data = &buf[b.text_offset as usize..(b.text_offset + b.text_len) as usize];
        match std::str::from_utf8(&data[prefix_len(kind, data)..]) {
            Ok(s) if !s.is_ascii() => accented += 1,
            Ok(_) => {}
            Err(_) => invalid += 1,
        }
    }
    if invalid == 0 || accented > invalid {
        Ok(encoding_rs::UTF_8)
    } else {
        detect_encoding(file, track)
    }
}

pub fn format_time(ms: i64) -> String {
    let ms = ms.max(0);
    format!("{}:{:02}:{:02}.{:03}", ms / 3_600_000, ms / 60_000 % 60, ms / 1000 % 60, ms % 1000)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ass_prefix() {
        let d = b"3,0,Default,,0,0,0,,Hello, world";
        let p = prefix_len(TextKind::Ass, d);
        assert_eq!(&d[p..], b"Hello, world");
        assert_eq!(prefix_len(TextKind::Plain, d), 0);
    }

    #[test]
    fn encoding_roundtrip_and_errors() {
        let w = encoding_by_name("windows-1252");
        assert_eq!(encode("é", w).unwrap(), vec![0xE9]);
        assert_eq!(decode(&[0xE9], w).0, "é");
        assert_eq!(encode("日本", w), Err('日'));
        let sj = encoding_by_name("Shift_JIS");
        assert_eq!(decode(&encode("日本語", sj).unwrap(), sj).0, "日本語");
        assert!(decode(&[0xE9], encoding_by_name("UTF-8")).1);
    }

    #[test]
    fn time_parsing() {
        assert_eq!(parse_time("1:02:03.456"), Some(3_723_456));
        assert_eq!(parse_time("02:03,5"), Some(123_500));
        assert_eq!(parse_time("7"), Some(7_000));
        for bad in ["", "abc", "1:2:3:4", "1.2345", "-1", "1:"] {
            assert_eq!(parse_time(bad), None, "{bad}");
        }
    }

    #[test]
    fn ass_line_breaks() {
        assert_eq!(block_text("a\nb", true), "a\\Nb");
        assert_eq!(block_text("a\nb", false), "a\nb");
    }

    #[test]
    fn time_format() {
        assert_eq!(format_time(3_723_456), "1:02:03.456");
    }
}
