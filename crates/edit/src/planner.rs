use ebml::{read_header, write_size, Size, VintError, ID_VOID};
use mkv::{cluster_crc, ids, index_refs, IndexKind, MkvFile, SubtitleBlock};
use std::collections::{BTreeMap, HashMap, HashSet};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum Error {
    #[error("EBML encoding error: {0}")]
    Vint(#[from] VintError),
    #[error("subtitle data too large to encode")]
    TooLarge,
    #[error("{count} subtitle(s) do not fit in the space available; inserting them requires rewriting the end of the file ({rewrite_bytes} bytes)")]
    NoRoom { count: usize, rewrite_bytes: u64 },
    #[error("compacting the deleted subtitles requires rewriting the end of the file ({rewrite_bytes} bytes)")]
    CompactNeedsRewrite { rewrite_bytes: u64 },
    #[error("the Segment size field is too small for the new size")]
    SegmentSize,
    #[error("an index position (SeekHead/Cues) no longer fits in its fixed-width field; remux the file once with mkvmerge")]
    IndexOverflow,
    #[error("no cluster can hold a subtitle starting at tick {timestamp} (too far from any video/audio data)")]
    NoCluster { timestamp: i64 },
    #[error("unsupported layout: {0}")]
    Unsupported(&'static str),
    #[error("file changed on disk since it was opened (length mismatch)")]
    Stale,
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("journal file is corrupt")]
    BadJournal,
}

/// Replace the frame data (prefix + text bytes) of one subtitle block.
#[derive(Debug, Clone)]
pub struct Edit {
    pub block: SubtitleBlock,
    pub new_data: Vec<u8>,
}

/// A new subtitle line, written as a BlockGroup (Block + BlockDuration).
#[derive(Debug, Clone)]
pub struct Insert {
    pub track: u64,
    /// Start time and duration in timestamp-scale ticks.
    pub timestamp: i64,
    pub duration: u64,
    /// Frame data (prefix + text bytes).
    pub data: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    /// Nothing to write.
    None,
    /// Everything fits where it is (EBML Void padding): same-length patches only.
    InPlace,
    /// Something grew: the end of the file is shifted and its index positions corrected.
    Rewrite,
}

/// Replacement of the old byte range `[start, end)` by `bytes` (any length).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Op {
    pub start: u64,
    pub end: u64,
    pub bytes: Vec<u8>,
}

impl Op {
    fn delta(&self) -> i64 {
        self.bytes.len() as i64 - (self.end - self.start) as i64
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Patch {
    pub offset: u64,
    pub bytes: Vec<u8>,
}

/// Everything from `start` to the end of the file is rewritten (shifted) according to `ops`.
#[derive(Debug, Clone)]
pub struct Rewrite {
    pub start: u64,
    pub ops: Vec<Op>,
}

#[derive(Debug, Clone)]
pub struct Plan {
    pub level: Level,
    /// Same-length patches located before any shift.
    pub patches: Vec<Patch>,
    pub rewrite: Option<Rewrite>,
    pub orig_len: u64,
    pub new_len: u64,
}

impl Plan {
    pub fn bytes_written(&self) -> u64 {
        let rw = self.rewrite.as_ref().map_or(0, |r| self.new_len - r.start);
        self.patches.iter().map(|p| p.bytes.len() as u64).sum::<u64>() + rw
    }
}

/// "85 B", "1.2 GB"…
pub fn human_size(n: u64) -> String {
    const U: [&str; 4] = ["B", "KB", "MB", "GB"];
    let (mut v, mut i) = (n as f64, 0);
    while v >= 1024.0 && i < 3 {
        v /= 1024.0;
        i += 1;
    }
    if i == 0 { format!("{n} B") } else { format!("{v:.1} {}", U[i]) }
}

impl Plan {
    /// What applying this plan does, in one sentence.
    pub fn summary(&self) -> String {
        match (self.level, &self.rewrite) {
            (Level::None, _) => "Nothing to write.".into(),
            (_, None) => format!("Written in place ({}); the file size does not change.", human_size(self.bytes_written())),
            (_, Some(rw)) => format!(
                "The end of the file will be shifted: {} rewritten, using as much temporary disk space; {} → {}.",
                human_size(self.new_len - rw.start),
                human_size(self.orig_len),
                human_size(self.new_len)
            ),
        }
    }
}

/// Builds an EBML Void element occupying exactly `total` bytes (0 or >= 2).
pub fn void_bytes(total: usize) -> Result<Vec<u8>, Error> {
    match total {
        0 => return Ok(Vec::new()),
        1 => return Err(Error::TooLarge),
        _ => {}
    }
    for vl in 1..=8usize {
        if total < 1 + vl {
            continue;
        }
        let data = total - 1 - vl;
        if let Ok(sz) = write_size(data as u64, vl) {
            let mut v = Vec::with_capacity(total);
            v.push(ID_VOID as u8);
            v.extend(sz);
            v.resize(total, 0);
            return Ok(v);
        }
    }
    Err(Error::TooLarge)
}

fn min_size_len(value: u64) -> usize {
    (1..=8).find(|&l| write_size(value, l).is_ok()).unwrap_or(8)
}

/// Single-byte-ID element with a minimal size field.
fn block_bytes(id: u8, hdr: &[u8], data: &[u8]) -> Vec<u8> {
    let len = (hdr.len() + data.len()) as u64;
    let mut v = vec![id];
    v.extend(write_size(len, min_size_len(len)).unwrap());
    v.extend_from_slice(hdr);
    v.extend_from_slice(data);
    v
}

/// End of the region a block may occupy: its own end plus directly following Void elements.
fn region_end(buf: &[u8], b: &SubtitleBlock) -> u64 {
    let mut end = b.block.end;
    while end < b.parent_end {
        match read_header(buf, end, b.parent_end) {
            Ok(h) if h.id == ID_VOID && h.end > end => end = h.end,
            _ => break,
        }
    }
    end
}

/// Tries to rewrite the block inside `region_len` bytes; returns the bytes (block + Void filler).
fn fit_in_region(id: u8, hdr: &[u8], data: &[u8], region_len: usize) -> Option<Vec<u8>> {
    let payload_len = hdr.len() + data.len();
    for sz_len in 1..=8usize {
        let Ok(sz) = write_size(payload_len as u64, sz_len) else { continue };
        let total = 1 + sz_len + payload_len;
        if total > region_len {
            return None;
        }
        let filler = region_len - total;
        if filler == 0 || filler >= 2 {
            let mut v = Vec::with_capacity(region_len);
            v.push(id);
            v.extend(sz);
            v.extend_from_slice(hdr);
            v.extend_from_slice(data);
            v.extend(void_bytes(filler).ok()?);
            return Some(v);
        }
    }
    None
}

/// Largest frame-data length (prefix + text bytes) that block can hold without moving anything.
pub fn max_data_len(file: &MkvFile, b: &SubtitleBlock) -> usize {
    let buf = file.bytes();
    let region_len = (region_end(buf, b) - b.block.offset) as usize;
    let hdr = &buf[b.block.data_offset() as usize..b.text_offset as usize];
    let probe = |n: usize| fit_in_region(b.block.id as u8, hdr, &vec![0u8; n], region_len).is_some();
    let (mut lo, mut hi) = (0usize, region_len);
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        if probe(mid) { lo = mid } else { hi = mid - 1 }
    }
    (lo..(lo + 9).min(region_len + 1)).rev().find(|&n| probe(n)).unwrap_or(lo)
}

/// How far (in ns) a reused Void may sit *after* data later than the new subtitle: players read
/// sequentially, so a block stored too late would reach them after its display time.
const LATE_TOLERANCE_NS: u64 = 500_000_000;

/// Where a new BlockGroup goes: the byte range it replaces (empty range = pure insertion).
struct Slot {
    start: u64,
    end: u64,
    bytes: Vec<u8>,
    /// Length of the new lines at the beginning of `bytes`, the rest being padding.
    used: usize,
}

fn element(id: u8, payload: &[u8]) -> Vec<u8> {
    block_bytes(id, &[], payload)
}

fn new_block_group(ins: &Insert, rel: i16) -> Result<Vec<u8>, Error> {
    let mut block = write_size(ins.track, min_size_len(ins.track))?;
    block.extend(rel.to_be_bytes());
    block.push(0); // flags: no lacing
    block.extend_from_slice(&ins.data);
    let dur = ins.duration.to_be_bytes();
    let skip = (ins.duration.leading_zeros() as usize / 8).min(7);
    let mut group = element(ids::BLOCK as u8, &block);
    group.extend(element(ids::BLOCK_DURATION as u8, &dur[skip..]));
    Ok(element(ids::BLOCK_GROUP as u8, &group))
}

/// The same BlockGroup with its size field one byte wider, for a room that would otherwise be
/// left with a single byte: too small for a Void.
fn widen_group(group: &[u8]) -> Result<Vec<u8>, Error> {
    let width = 1 + group[1].leading_zeros() as usize;
    let payload = &group[1 + width..];
    let mut out = vec![group[0]];
    out.extend(write_size(payload.len() as u64, width + 1)?);
    out.extend_from_slice(payload);
    Ok(out)
}

/// Chooses the cluster covering the new subtitle, then either a reserved area of that cluster
/// that is large enough, or the insertion point that keeps blocks in time order.
///
/// A reserved area is made of Voids and of the subtitles deleted by this same plan (`freed`,
/// container offsets). `filled` gives, per area start, how many bytes earlier new lines of this
/// plan already use in it.
fn place_insert(
    file: &MkvFile,
    ins: &Insert,
    taken: &[Op],
    freed: &HashSet<u64>,
    filled: &HashMap<u64, usize>,
) -> Result<(mkv::ClusterInfo, Slot), Error> {
    let buf = file.bytes();
    let no_cluster = || Error::NoCluster { timestamp: ins.timestamp };
    let cluster = file
        .clusters
        .iter()
        .filter(|c| c.timestamp as i64 <= ins.timestamp)
        .max_by_key(|c| c.timestamp)
        .or_else(|| file.clusters.iter().min_by_key(|c| c.timestamp))
        .copied()
        .ok_or_else(no_cluster)?;
    let rel = i16::try_from(ins.timestamp.saturating_sub(cluster.timestamp as i64)).map_err(|_| no_cluster())?;
    let group = new_block_group(ins, rel)?;
    let tolerance = (LATE_TOLERANCE_NS / file.timestamp_scale.max(1)) as i64;

    let free = |s: u64, e: u64| !taken.iter().any(|o| s < o.end && o.start < e);
    // Fits an area [s, e): the lines already placed there, this one, then a smaller Void.
    let fill = |s: u64, e: u64| -> Option<Slot> {
        let used = filled.get(&s).copied().unwrap_or(0);
        let mut bytes = if used == 0 {
            if !free(s, e) {
                return None;
            }
            Vec::new()
        } else {
            taken.iter().find(|o| o.start == s && o.end == e)?.bytes[..used].to_vec()
        };
        let room = (e - s) as usize - used;
        let group = if room == group.len() + 1 { widen_group(&group).ok()? } else { group.clone() };
        let rest = room.checked_sub(group.len())?;
        bytes.extend(group);
        let used = bytes.len();
        bytes.extend(void_bytes(rest).ok()?);
        Some(Slot { start: s, end: e, bytes, used })
    };

    let h = cluster.header;
    let mut run: Option<(u64, u64)> = None;
    let mut latest = i64::MIN; // latest block timestamp stored before the current position
    let mut insert_at = None;
    for el in ebml::children(buf, h.data_offset(), h.end) {
        let el = el.map_err(Error::Vint)?;
        if el.id == ID_VOID || freed.contains(&el.offset) {
            let start = run.map_or(el.offset, |r| r.0);
            run = Some((start, el.end));
            continue;
        }
        if let Some((s, e)) = run.take() {
            if latest <= ins.timestamp.saturating_add(tolerance) {
                if let Some(slot) = fill(s, e) {
                    return Ok((cluster, slot));
                }
            }
        }
        let block = match el.id {
            ids::SIMPLE_BLOCK => Some(el),
            ids::BLOCK_GROUP => ebml::children(buf, el.data_offset(), el.end).flatten().find(|c| c.id == ids::BLOCK),
            _ => None,
        };
        let Some(info) = block.and_then(|b| mkv::parse_block(&buf[b.data_offset() as usize..b.end as usize])) else {
            continue;
        };
        let ts = (cluster.timestamp as i64).saturating_add(info.rel_timecode as i64);
        if insert_at.is_none() && ts > ins.timestamp {
            insert_at = Some(el.offset);
        }
        latest = latest.max(ts);
    }
    if let Some((s, e)) = run {
        if latest <= ins.timestamp.saturating_add(tolerance) {
            if let Some(slot) = fill(s, e) {
                return Ok((cluster, slot));
            }
        }
    }
    let at = insert_at.unwrap_or(h.end);
    if !free(at, at) && taken.iter().any(|o| o.start < at && at < o.end) {
        return Err(Error::Unsupported("insertion point overlaps another change; save it separately"));
    }
    Ok((cluster, Slot { start: at, end: at, bytes: group, used: 0 }))
}

/// New position of old absolute offset `x` once all ops are applied.
fn map_pos(ops: &[Op], x: u64) -> u64 {
    let shift: i64 = ops.iter().filter(|o| o.end <= x).map(Op::delta).sum();
    (x as i64 + shift) as u64
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Options {
    /// Permit shifting the end of the file (growth, or compaction).
    pub allow_rewrite: bool,
    /// What to do with the space of deleted subtitles: `false` = turn it into an EBML Void
    /// (file size unchanged, no shift); `true` = remove the bytes (file shrinks, tail shifted).
    pub compact_deletions: bool,
}

/// Cues entries that point at a deleted block become stale: neutralise them with a same-length
/// Void (the whole CuePoint when all its positions are stale, else just the stale positions).
fn cue_voids(file: &MkvFile, deletes: &[SubtitleBlock]) -> Result<Vec<Op>, Error> {
    let buf = file.bytes();
    let base = file.segment().data_offset();
    let hit = |abs: u64| deletes.iter().any(|d| abs >= d.container.offset && abs < d.container.end);
    let mut out = Vec::new();
    for top in file.top_level.iter().filter(|h| h.id == ids::CUES) {
        for cp in ebml::children(buf, top.data_offset(), top.end).flatten().filter(|c| c.id == ids::CUE_POINT) {
            let mut all = 0usize;
            let mut stale = Vec::new();
            for tp in ebml::children(buf, cp.data_offset(), cp.end).flatten().filter(|t| t.id == ids::CUE_TRACK_POSITIONS) {
                all += 1;
                let (mut cl, mut rel) = (None, None);
                for f in ebml::children(buf, tp.data_offset(), tp.end).flatten() {
                    let v = ebml::read_uint(&buf[f.data_offset() as usize..f.end as usize]);
                    match f.id {
                        ids::CUE_CLUSTER_POSITION => cl = Some(v),
                        ids::CUE_RELATIVE_POSITION => rel = Some(v),
                        _ => {}
                    }
                }
                let target = cl
                    .zip(rel)
                    .and_then(|(c, r)| {
                        let h = read_header(buf, base.saturating_add(c), buf.len() as u64).ok()?;
                        Some(h.data_offset().saturating_add(r))
                    });
                if target.is_some_and(hit) {
                    stale.push(tp);
                }
            }
            let victims = if !stale.is_empty() && stale.len() == all { vec![cp] } else { stale };
            for v in victims {
                out.push(Op { start: v.offset, end: v.end, bytes: void_bytes((v.end - v.offset) as usize)? });
            }
        }
    }
    Ok(out)
}

/// `allow_rewrite`: permit shifting the end of the file when a subtitle does not fit in place.
pub fn plan(file: &MkvFile, edits: &[Edit], allow_rewrite: bool) -> Result<Plan, Error> {
    plan_with(file, edits, &[], Options { allow_rewrite, compact_deletions: false })
}

/// Text edits plus deletions of whole subtitle blocks.
pub fn plan_with(file: &MkvFile, edits: &[Edit], deletes: &[SubtitleBlock], opts: Options) -> Result<Plan, Error> {
    plan_full(file, edits, deletes, &[], opts)
}

/// Full planner: text edits, deletions and new lines.
pub fn plan_full(
    file: &MkvFile,
    edits: &[Edit],
    deletes: &[SubtitleBlock],
    inserts: &[Insert],
    opts: Options,
) -> Result<Plan, Error> {
    let allow_rewrite = opts.allow_rewrite;
    let buf = file.bytes();
    let orig_len = buf.len() as u64;
    let mut ops: Vec<Op> = Vec::new();
    let mut cluster_delta: BTreeMap<u64, i64> = BTreeMap::new();
    let mut grown = 0usize;

    // --- A0. deletions ----------------------------------------------------------------------
    let cue_void_ops = if deletes.is_empty() { Vec::new() } else { cue_voids(file, deletes)? };
    // Without compaction, the deleted lines become Voids further down, once the new lines have
    // had a chance to take their place.
    let mut freed = HashSet::new();
    for d in deletes {
        let c = &d.container;
        if opts.compact_deletions {
            ops.push(Op { start: c.offset, end: c.end, bytes: Vec::new() });
            *cluster_delta.entry(d.cluster.offset).or_default() -= (c.end - c.offset) as i64;
        } else {
            freed.insert(c.offset);
        }
    }

    ops.extend(cue_void_ops.iter().cloned());

    // --- A. block edits -------------------------------------------------------------------
    let deleted: HashSet<u64> = deletes.iter().map(|d| d.block.offset).collect();
    for e in edits.iter().filter(|e| !deleted.contains(&e.block.block.offset)) {
        let b = &e.block;
        let orig_data = &buf[b.text_offset as usize..(b.text_offset + b.text_len) as usize];
        if orig_data == e.new_data.as_slice() {
            continue;
        }
        let hdr = &buf[b.block.data_offset() as usize..b.text_offset as usize];
        let (start, end) = (b.block.offset, region_end(buf, b));
        if let Some(bytes) = fit_in_region(b.block.id as u8, hdr, &e.new_data, (end - start) as usize) {
            ops.push(Op { start, end, bytes });
            continue;
        }
        // Grows: replace the block (and absorbed Voids) by a bigger one, fix the BlockGroup size.
        grown += 1;
        let new_block = block_bytes(b.block.id as u8, hdr, &e.new_data);
        let mut d_total = new_block.len() as i64 - (end - start) as i64;
        let d_block = d_total;
        ops.push(Op { start, end, bytes: new_block });
        if b.container.offset != b.block.offset {
            let c = &b.container; // BlockGroup: 1-byte ID + size field
            let old_w = c.header_len as usize - 1;
            let new_payload = ((c.end - c.data_offset()) as i64 + d_block) as u64;
            let w = old_w.max(min_size_len(new_payload));
            ops.push(Op { start: c.offset + 1, end: c.data_offset(), bytes: write_size(new_payload, w)? });
            d_total += (w - old_w) as i64;
        }
        *cluster_delta.entry(b.cluster.offset).or_default() += d_total;
    }

    // --- A2. new lines --------------------------------------------------------------------
    let mut ordered: Vec<&Insert> = inserts.iter().collect();
    ordered.sort_by_key(|i| i.timestamp);
    let mut filled = HashMap::new();
    for ins in ordered {
        let (cluster, slot) = place_insert(file, ins, &ops, &freed, &filled)?;
        let delta = slot.bytes.len() as i64 - (slot.end - slot.start) as i64;
        if delta != 0 {
            grown += 1;
            *cluster_delta.entry(cluster.header.offset).or_default() += delta;
        }
        if slot.used > 0 && filled.insert(slot.start, slot.used).is_some() {
            // The area already holds a new line: replace what was planned for it.
            ops.retain(|o| (o.start, o.end) != (slot.start, slot.end));
        }
        ops.push(Op { start: slot.start, end: slot.end, bytes: slot.bytes });
    }

    // --- A3. deleted lines that no new line has replaced -----------------------------------
    for d in deletes {
        let c = &d.container;
        if freed.contains(&c.offset) && !ops.iter().any(|o| o.start <= c.offset && c.end <= o.end) {
            ops.push(Op { start: c.offset, end: c.end, bytes: void_bytes((c.end - c.offset) as usize)? });
        }
    }

    // --- B. cluster / segment sizes (only if something changed length) ---------------------
    for (&coff, &d) in &cluster_delta {
        let c = file.clusters.iter().find(|c| c.header.offset == coff).unwrap().header;
        if let Size::Known(_) = c.size {
            let old_w = c.header_len as usize - 4;
            let new_size = (c.data_len() as i64 + d) as u64;
            let w = old_w.max(min_size_len(new_size));
            ops.push(Op { start: c.offset + 4, end: c.data_offset(), bytes: write_size(new_size, w)? });
        }
    }
    let total_delta: i64 = ops.iter().map(Op::delta).sum();
    let seg = file.segment();
    if total_delta != 0 {
        if let Size::Known(_) = seg.size {
            let field_len = seg.header_len as usize - 4;
            let new_size = (seg.data_len() as i64 + total_delta) as u64;
            let sz = write_size(new_size, field_len).map_err(|_| Error::SegmentSize)?;
            ops.push(Op { start: seg.offset + 4, end: seg.data_offset(), bytes: sz });
        }
    }
    ops.sort_by_key(|o| (o.start, o.end));

    // --- C. SeekHead / Cues positions that point past a shift -------------------------------
    if total_delta != 0 || ops.iter().any(|o| o.delta() != 0) {
        for c in &file.clusters {
            if c.header.offset < ops.iter().find(|o| o.delta() != 0).map_or(u64::MAX, |o| o.start) {
                continue;
            }
            let first = ebml::children(buf, c.header.data_offset(), c.header.end).take(4).flatten();
            if first.into_iter().any(|h| h.id == ids::CLUSTER_POSITION || h.id == ids::CLUSTER_PREV_SIZE) {
                return Err(Error::Unsupported("clusters carry Position/PrevSize elements"));
            }
        }
        let base = seg.data_offset();
        let structural = ops.clone();
        for r in index_refs(file) {
            if cue_void_ops.iter().any(|o| r.value_offset >= o.start && r.value_offset < o.end) {
                continue; // entry was neutralised above
            }
            // Entries already pointing nowhere (damaged index) are left as they are.
            let new_val = match r.kind {
                IndexKind::Seek { .. } | IndexKind::CueCluster => {
                    let Some(target) = base.checked_add(r.value).filter(|&t| t <= orig_len) else { continue };
                    map_pos(&structural, target).saturating_sub(base)
                }
                IndexKind::CueRelative { cluster_pos } => {
                    let Ok(ch) = read_header(buf, base.saturating_add(cluster_pos), orig_len) else { continue };
                    let data_off = ch.data_offset();
                    let Some(target) = data_off.checked_add(r.value).filter(|&t| t <= orig_len) else { continue };
                    map_pos(&structural, target).saturating_sub(map_pos(&structural, data_off))
                }
            };
            if new_val != r.value {
                if r.width < 8 && new_val >> (8 * r.width) != 0 {
                    return Err(Error::IndexOverflow);
                }
                ops.push(Op { start: r.value_offset, end: r.value_offset + r.width as u64, bytes: new_val.to_be_bytes()[8 - r.width..].to_vec() });
            }
        }
        ops.sort_by_key(|o| (o.start, o.end));
    }

    // --- D. CRC-32 of every top-level element that carries one (Cluster, Cues, SeekHead, ...) ----
    let mut crc_ops = Vec::new();
    for h in &file.top_level {
        let Some(crc) = cluster_crc(buf, h) else { continue };
        let inside: Vec<&Op> = ops.iter().filter(|o| o.start >= crc.covered_start && o.end <= h.end).collect();
        if inside.is_empty() {
            continue;
        }
        let mut data = Vec::new();
        let mut pos = crc.covered_start;
        for o in inside {
            data.extend_from_slice(&buf[pos as usize..o.start as usize]);
            data.extend_from_slice(&o.bytes);
            pos = o.end;
        }
        data.extend_from_slice(&buf[pos as usize..h.end as usize]);
        let new_crc = crc32fast::hash(&data);
        if new_crc != crc.stored {
            crc_ops.push(Op { start: crc.payload_offset, end: crc.payload_offset + 4, bytes: new_crc.to_le_bytes().to_vec() });
        }
    }
    ops.extend(crc_ops);
    ops.sort_by_key(|o| (o.start, o.end));

    // --- E. split into same-length head patches and the shifted rewrite --------------------
    let new_len = (orig_len as i64 + ops.iter().map(Op::delta).sum::<i64>()) as u64;
    let level_none = ops.is_empty();
    let first_shift = ops.iter().position(|o| o.delta() != 0);
    let (patches, rewrite) = match first_shift {
        None => (ops.into_iter().map(|o| Patch { offset: o.start, bytes: o.bytes }).collect(), None),
        Some(i) => {
            let rest = ops.split_off(i);
            let start = rest[0].start;
            let head = ops.into_iter().map(|o| Patch { offset: o.start, bytes: o.bytes }).collect();
            (head, Some(Rewrite { start, ops: rest }))
        }
    };
    if let (Some(rw), false) = (&rewrite, allow_rewrite) {
        let rewrite_bytes = new_len - rw.start;
        return Err(if grown > 0 { Error::NoRoom { count: grown, rewrite_bytes } } else { Error::CompactNeedsRewrite { rewrite_bytes } });
    }
    let level = if level_none {
        Level::None
    } else if rewrite.is_some() {
        Level::Rewrite
    } else {
        Level::InPlace
    };
    Ok(Plan { level, patches, rewrite, orig_len, new_len })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn void_sizes() {
        assert!(void_bytes(1).is_err());
        assert_eq!(void_bytes(2).unwrap(), vec![0xEC, 0x80]);
        for n in [2usize, 3, 10, 128, 129, 130, 5000, 20000] {
            let v = void_bytes(n).unwrap();
            assert_eq!(v.len(), n);
            let h = read_header(&v, 0, n as u64).unwrap();
            assert_eq!((h.id, h.end), (ID_VOID, n as u64));
        }
    }

    #[test]
    fn fits_with_any_filler() {
        let hdr = [0x83, 0, 0, 0];
        let data = vec![b'x'; 12];
        let r = fit_in_region(0xA1, &hdr, &data, 1 + 1 + 4 + 12 + 1).unwrap();
        assert_eq!(r.len(), 1 + 1 + 4 + 12 + 1);
        assert!(fit_in_region(0xA1, &hdr, &data, 10).is_none());
    }

    #[test]
    fn position_mapping() {
        let ops = vec![Op { start: 100, end: 110, bytes: vec![0; 25] }];
        assert_eq!(map_pos(&ops, 50), 50);
        assert_eq!(map_pos(&ops, 100), 100); // element starting at the replaced range
        assert_eq!(map_pos(&ops, 110), 125);
        assert_eq!(map_pos(&ops, 999), 1014);
    }
}
