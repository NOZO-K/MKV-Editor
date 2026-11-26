use crate::ids;
use ebml::{children, Header};

/// State of a Cluster's optional leading CRC-32 element.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CrcInfo {
    /// Absolute offset of the 4 CRC payload bytes (little endian).
    pub payload_offset: u64,
    /// Absolute offset where the covered data starts (right after the CRC element).
    pub covered_start: u64,
    pub stored: u32,
    pub computed: u32,
}

/// Returns CRC info if the cluster starts with a CRC-32 element.
pub fn cluster_crc(buf: &[u8], cluster: &Header) -> Option<CrcInfo> {
    let first = children(buf, cluster.data_offset(), cluster.end).next()?.ok()?;
    if first.id != ids::CRC32 || first.data_len() != 4 {
        return None;
    }
    let p = first.data_offset() as usize;
    let stored = u32::from_le_bytes(buf[p..p + 4].try_into().ok()?);
    Some(CrcInfo {
        payload_offset: first.data_offset(),
        covered_start: first.end,
        stored,
        computed: crc32fast::hash(&buf[first.end as usize..cluster.end as usize]),
    })
}
