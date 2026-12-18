//! Position references stored in SeekHead and Cues (they must be fixed when bytes move).

use crate::{file::MkvFile, ids};
use ebml::{children, read_header, read_uint};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IndexKind {
    /// SeekHead entry: Segment-relative position of the element with this ID.
    Seek { id: u32 },
    /// CueClusterPosition: Segment-relative position of a Cluster.
    CueCluster,
    /// CueRelativePosition: position of a block relative to the start of its Cluster's data;
    /// `cluster_pos` is the CueClusterPosition from the same CueTrackPositions.
    CueRelative { cluster_pos: u64 },
}

/// A fixed-width unsigned integer in the file holding a position.
#[derive(Debug, Clone, Copy)]
pub struct IndexRef {
    pub value_offset: u64,
    pub width: usize,
    pub value: u64,
    pub kind: IndexKind,
}

pub fn index_refs(file: &MkvFile) -> Vec<IndexRef> {
    let buf = file.bytes();
    let data = |h: &ebml::Header| &buf[h.data_offset() as usize..h.end as usize];
    let mk = |h: &ebml::Header, kind| IndexRef {
        value_offset: h.data_offset(),
        width: h.data_len() as usize,
        value: read_uint(data(h)),
        kind,
    };
    // A position is an unsigned integer of 1 to 8 bytes: anything else is damaged data.
    let usable = |h: &ebml::Header| (1..=8).contains(&h.data_len());
    let mut out = Vec::new();
    for top in &file.top_level {
        match top.id {
            ids::SEEK_HEAD => {
                for seek in children(buf, top.data_offset(), top.end).flatten().filter(|s| s.id == ids::SEEK) {
                    let (mut id, mut pos) = (0u32, None);
                    for f in children(buf, seek.data_offset(), seek.end).flatten() {
                        match f.id {
                            ids::SEEK_ID => id = read_uint(data(&f)) as u32,
                            ids::SEEK_POSITION => pos = Some(f),
                            _ => {}
                        }
                    }
                    if let Some(p) = pos.filter(usable) {
                        out.push(mk(&p, IndexKind::Seek { id }));
                    }
                }
            }
            ids::CUES => {
                for cp in children(buf, top.data_offset(), top.end).flatten().filter(|c| c.id == ids::CUE_POINT) {
                    for tp in
                        children(buf, cp.data_offset(), cp.end).flatten().filter(|t| t.id == ids::CUE_TRACK_POSITIONS)
                    {
                        let (mut cl, mut rel) = (None, None);
                        for f in children(buf, tp.data_offset(), tp.end).flatten() {
                            match f.id {
                                ids::CUE_CLUSTER_POSITION => cl = Some(f),
                                ids::CUE_RELATIVE_POSITION => rel = Some(f),
                                _ => {}
                            }
                        }
                        if let Some(c) = cl.filter(usable) {
                            out.push(mk(&c, IndexKind::CueCluster));
                            if let Some(r) = rel.filter(usable) {
                                out.push(mk(&r, IndexKind::CueRelative { cluster_pos: read_uint(data(&c)) }));
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    }
    out
}

/// Checks that every SeekHead/Cues position points at the right kind of element.
/// Returns human-readable problems (empty = consistent).
pub fn check_index(file: &MkvFile) -> Vec<String> {
    let buf = file.bytes();
    let len = buf.len() as u64;
    let base = file.segment().data_offset();
    let id_at = |abs: u64| (abs < len).then(|| read_header(buf, abs, len).ok()).flatten();
    let mut problems = Vec::new();
    for r in index_refs(file) {
        match r.kind {
            IndexKind::Seek { id } => match id_at(base.saturating_add(r.value)) {
                Some(h) if h.id == id => {}
                other => problems.push(format!(
                    "SeekHead: position {} should hold 0x{id:X}, found {:?}",
                    r.value,
                    other.map(|h| h.id)
                )),
            },
            IndexKind::CueCluster => match id_at(base.saturating_add(r.value)) {
                Some(h) if h.id == ids::CLUSTERS => {}
                other => problems.push(format!(
                    "Cues: cluster position {} is not a Cluster (found {:?})",
                    r.value,
                    other.map(|h| h.id)
                )),
            },
            IndexKind::CueRelative { cluster_pos } => {
                let ok = id_at(base.saturating_add(cluster_pos))
                    .and_then(|c| id_at(c.data_offset().saturating_add(r.value)))
                    .is_some_and(|h| h.id == ids::BLOCK_GROUP || h.id == ids::SIMPLE_BLOCK);
                if !ok {
                    problems
                        .push(format!("Cues: relative position {} (cluster {cluster_pos}) is not a block", r.value));
                }
            }
        }
    }
    problems
}
