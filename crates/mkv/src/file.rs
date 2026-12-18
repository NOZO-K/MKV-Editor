use crate::{block::parse_block, ids};
use ebml::{children, read_header, read_uint, Header, Size};
use memmap2::Mmap;
use std::{fs::File, path::Path};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum Error {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("not a Matroska file (EBML magic or DocType mismatch)")]
    NotMkv,
    #[error("no Segment element found")]
    NoSegment,
    #[error("malformed EBML data: {0}")]
    Ebml(#[from] ebml::VintError),
    #[error("damaged file: {0}")]
    Damaged(&'static str),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrackKind {
    Video,
    Audio,
    Subtitle,
    Other(u64),
}

#[derive(Debug, Clone)]
pub struct Track {
    pub number: u64,
    pub kind: TrackKind,
    pub codec_id: String,
    pub language: Option<String>,
    pub name: Option<String>,
    /// The frame data is compressed or encrypted (ContentEncodings): the bytes stored in the
    /// blocks are not the text itself.
    pub content_encoded: bool,
    /// Absolute location of CodecPrivate payload (offset, len), e.g. the ASS header.
    pub codec_private: Option<(u64, u64)>,
}

#[derive(Debug, Clone, Copy)]
pub struct ClusterInfo {
    pub header: Header,
    pub timestamp: u64,
}

/// A subtitle block located in the file (nothing is copied).
#[derive(Debug, Clone, Copy)]
pub struct SubtitleBlock {
    pub track: u64,
    /// Absolute timestamp in timestamp-scale ticks (usually ms).
    pub timestamp: i64,
    pub duration: Option<u64>,
    /// The element that holds the block: BlockGroup (normal) or SimpleBlock.
    pub container: Header,
    /// The Block element itself.
    pub block: Header,
    /// End (exclusive) of the element that directly contains `block`
    /// (the BlockGroup, or the Cluster for a SimpleBlock). Padding may not cross it.
    pub parent_end: u64,
    /// The Cluster holding this block.
    pub cluster: Header,
    /// Absolute offset / length of the text bytes.
    pub text_offset: u64,
    pub text_len: u64,
}

pub struct MkvFile {
    mmap: Mmap,
    segment: Header,
    pub tracks: Vec<Track>,
    pub clusters: Vec<ClusterInfo>,
    /// Nanoseconds per timestamp tick (default 1_000_000 = 1 ms).
    pub timestamp_scale: u64,
    /// All top-level children of the Segment, in file order.
    pub top_level: Vec<Header>,
}

impl MkvFile {
    pub fn open(path: &Path) -> Result<Self, Error> {
        let file = File::open(path)?;
        #[allow(unsafe_code)] // the only unsafe code of the project
        // SAFETY: read-only map; concurrent external truncation is a documented risk.
        let mmap = unsafe { Mmap::map(&file)? };
        Self::from_mmap(mmap)
    }

    fn from_mmap(mmap: Mmap) -> Result<Self, Error> {
        let buf = &mmap[..];
        let len = buf.len() as u64;
        let mut top = children(buf, 0, len);
        let head = top.next().ok_or(Error::NotMkv)??;
        if head.id != ids::EBML {
            return Err(Error::NotMkv);
        }
        let is_mkv = children(buf, head.data_offset(), head.end).filter_map(Result::ok).any(|h| {
            h.id == ids::DOCTYPE && matches!(&buf[h.data_offset() as usize..h.end as usize], b"matroska" | b"webm")
        });
        if !is_mkv {
            return Err(Error::NotMkv);
        }
        let segment = top.filter_map(Result::ok).find(|h| h.id == ids::SEGMENT).ok_or(Error::NoSegment)?;

        let mut tracks = Vec::new();
        let mut clusters = Vec::new();
        let mut top_level = Vec::new();
        let mut timestamp_scale = 1_000_000u64;
        let mut pos = segment.data_offset();
        while pos < segment.end {
            let mut h = read_header(buf, pos, segment.end)?;
            if h.id == ids::CLUSTERS && h.size == Size::Unknown {
                h.end = unknown_cluster_end(buf, &h)?;
            }
            pos = h.end;
            match h.id {
                ids::INFO => {
                    if let Some(c) = children(buf, h.data_offset(), h.end)
                        .filter_map(Result::ok)
                        .find(|c| c.id == ids::TIMESTAMP_SCALE)
                    {
                        timestamp_scale = read_uint(&buf[c.data_offset() as usize..c.end as usize]);
                        if timestamp_scale == 0 {
                            return Err(Error::Damaged("the timestamp scale is zero"));
                        }
                    }
                }
                ids::TRACKS => tracks = parse_tracks(buf, &h)?,
                ids::CLUSTERS => {
                    let ts = children(buf, h.data_offset(), h.end)
                        .filter_map(Result::ok)
                        .find(|c| c.id == ids::TIMESTAMP)
                        .map_or(0, |c| read_uint(&buf[c.data_offset() as usize..c.end as usize]));
                    // Line times are signed: later than this, they would turn negative.
                    if i64::try_from(ts).is_err() {
                        return Err(Error::Damaged("a cluster timestamp is out of range"));
                    }
                    clusters.push(ClusterInfo { header: h, timestamp: ts });
                }
                _ => {}
            }
            top_level.push(h);
        }
        Ok(Self { mmap, segment, tracks, clusters, timestamp_scale, top_level })
    }

    pub fn bytes(&self) -> &[u8] {
        &self.mmap
    }

    pub fn segment(&self) -> &Header {
        &self.segment
    }

    /// Converts timestamp ticks to milliseconds, clamped to the range of the result.
    pub fn ticks_to_ms(&self, ticks: i64) -> i64 {
        let ms = i128::from(ticks).saturating_mul(i128::from(self.timestamp_scale)) / 1_000_000;
        ms.clamp(i64::MIN.into(), i64::MAX.into()) as i64
    }

    pub fn subtitle_tracks(&self) -> impl Iterator<Item = &Track> {
        self.tracks.iter().filter(|t| t.kind == TrackKind::Subtitle)
    }

    /// Locates every block of `track` across all clusters (headers only are read).
    pub fn subtitle_blocks(&self, track: u64) -> Result<Vec<SubtitleBlock>, Error> {
        let buf = self.bytes();
        let mut out = Vec::new();
        for c in &self.clusters {
            for el in children(buf, c.header.data_offset(), c.header.end) {
                let el = el?;
                match el.id {
                    ids::BLOCK_GROUP => {
                        let mut block = None;
                        let mut duration = None;
                        for sub in children(buf, el.data_offset(), el.end) {
                            let sub = sub?;
                            match sub.id {
                                ids::BLOCK => block = Some(sub),
                                ids::BLOCK_DURATION => {
                                    duration = Some(read_uint(&buf[sub.data_offset() as usize..sub.end as usize]));
                                }
                                _ => {}
                            }
                        }
                        if let Some(b) = block {
                            if let Some(sb) = make_block(buf, c, el, b, duration, track, el.end) {
                                out.push(sb);
                            }
                        }
                    }
                    ids::SIMPLE_BLOCK => {
                        if let Some(sb) = make_block(buf, c, el, el, None, track, c.header.end) {
                            out.push(sb);
                        }
                    }
                    _ => {}
                }
            }
        }
        Ok(out)
    }
}

/// A Cluster of unknown size (live recordings) stops where the next Segment-level element starts.
fn unknown_cluster_end(buf: &[u8], cluster: &Header) -> Result<u64, Error> {
    const SEGMENT_LEVEL: [u32; 8] =
        [ids::CLUSTERS, ids::CUES, ids::TAGS, ids::SEEK_HEAD, ids::INFO, ids::TRACKS, ids::CHAPTERS, ids::ATTACHMENTS];
    let mut pos = cluster.data_offset();
    while pos < cluster.end {
        let child = read_header(buf, pos, cluster.end)?;
        if SEGMENT_LEVEL.contains(&child.id) {
            break;
        }
        pos = child.end;
    }
    Ok(pos)
}

fn make_block(
    buf: &[u8],
    cluster: &ClusterInfo,
    container: Header,
    block: Header,
    duration: Option<u64>,
    track: u64,
    parent_end: u64,
) -> Option<SubtitleBlock> {
    let payload = &buf[block.data_offset() as usize..block.end as usize];
    let info = parse_block(payload)?;
    if info.track != track {
        return None;
    }
    let text_offset = block.data_offset() + info.data_start as u64;
    Some(SubtitleBlock {
        track,
        timestamp: (cluster.timestamp as i64).saturating_add(i64::from(info.rel_timecode)),
        duration,
        container,
        block,
        parent_end,
        cluster: cluster.header,
        text_offset,
        text_len: block.end - text_offset,
    })
}

fn parse_tracks(buf: &[u8], tracks: &Header) -> Result<Vec<Track>, Error> {
    let mut out = Vec::new();
    for entry in children(buf, tracks.data_offset(), tracks.end) {
        let entry = entry?;
        if entry.id != ids::TRACK_ENTRY {
            continue;
        }
        let mut t = Track {
            number: 0,
            kind: TrackKind::Other(0),
            codec_id: String::new(),
            language: None,
            name: None,
            content_encoded: false,
            codec_private: None,
        };
        for f in children(buf, entry.data_offset(), entry.end) {
            let f = f?;
            let data = &buf[f.data_offset() as usize..f.end as usize];
            let text = || String::from_utf8_lossy(data).trim_end_matches('\0').to_string();
            match f.id {
                ids::TRACK_NUMBER => t.number = read_uint(data),
                ids::TRACK_TYPE => {
                    t.kind = match read_uint(data) {
                        1 => TrackKind::Video,
                        2 => TrackKind::Audio,
                        0x11 => TrackKind::Subtitle,
                        n => TrackKind::Other(n),
                    }
                }
                ids::CODEC_ID => t.codec_id = text(),
                ids::LANGUAGE => t.language = Some(text()),
                ids::NAME => t.name = Some(text()),
                ids::CONTENT_ENCODINGS => t.content_encoded = true,
                ids::CODEC_PRIVATE => t.codec_private = Some((f.data_offset(), f.data_len())),
                _ => {}
            }
        }
        out.push(t);
    }
    Ok(out)
}
