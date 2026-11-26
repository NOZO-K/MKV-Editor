use ebml::{read_size, Size};

/// Fixed part of a (Simple)Block payload.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlockInfo {
    pub track: u64,
    /// Timestamp relative to the cluster, in timestamp-scale ticks.
    pub rel_timecode: i16,
    pub flags: u8,
    /// Offset of the frame data inside the block payload.
    pub data_start: usize,
}

/// Parses the block header: track number (vint), int16 timecode, flags.
pub fn parse_block(payload: &[u8]) -> Option<BlockInfo> {
    let (size, n) = read_size(payload).ok()?;
    let Size::Known(track) = size else { return None };
    let rest = payload.get(n..)?;
    if rest.len() < 3 {
        return None;
    }
    Some(BlockInfo {
        track,
        rel_timecode: i16::from_be_bytes([rest[0], rest[1]]),
        flags: rest[2],
        data_start: n + 3,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_header() {
        let b = [0x83, 0x01, 0x00, 0x00, b'h', b'i'];
        let i = parse_block(&b).unwrap();
        assert_eq!((i.track, i.rel_timecode, i.flags, i.data_start), (3, 256, 0, 4));
        assert_eq!(&b[i.data_start..], b"hi");
    }
}
