use thiserror::Error;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum VintError {
    #[error("unexpected end of data")]
    Eof,
    #[error("invalid variable-length integer")]
    Invalid,
    #[error("value {0} cannot be encoded in {1} byte(s)")]
    TooLarge(u64, usize),
}

/// Element data size: known, or "unknown" (all value bits set, used by live streams).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Size {
    Known(u64),
    Unknown,
}

/// Reads an element ID (marker bits kept). Returns `(id, bytes_consumed)`.
pub fn read_id(buf: &[u8]) -> Result<(u32, usize), VintError> {
    let first = *buf.first().ok_or(VintError::Eof)?;
    let len = first.leading_zeros() as usize + 1;
    if len > 4 {
        return Err(VintError::Invalid);
    }
    let bytes = buf.get(..len).ok_or(VintError::Eof)?;
    Ok((bytes.iter().fold(0u32, |a, &b| (a << 8) | u32::from(b)), len))
}

/// Reads an element data size (marker bit removed). Returns `(size, bytes_consumed)`.
pub fn read_size(buf: &[u8]) -> Result<(Size, usize), VintError> {
    let first = *buf.first().ok_or(VintError::Eof)?;
    let len = first.leading_zeros() as usize + 1;
    if len > 8 {
        return Err(VintError::Invalid);
    }
    let bytes = buf.get(..len).ok_or(VintError::Eof)?;
    let mask = if len == 8 { 0 } else { 0xFFu8 >> len };
    let mut value = u64::from(bytes[0] & mask);
    for &b in &bytes[1..] {
        value = (value << 8) | u64::from(b);
    }
    let max = (1u64 << (7 * len)) - 1;
    let size = if value == max { Size::Unknown } else { Size::Known(value) };
    Ok((size, len))
}

/// Encodes `value` as a size vint using exactly `len` bytes (1..=8).
/// Fixed-length encoding is what lets us keep parent sizes unchanged.
pub fn write_size(value: u64, len: usize) -> Result<Vec<u8>, VintError> {
    if !(1..=8).contains(&len) {
        return Err(VintError::Invalid);
    }
    // all-ones is reserved for "unknown"
    if value >= (1u64 << (7 * len)) - 1 {
        return Err(VintError::TooLarge(value, len));
    }
    let mut out = vec![0u8; len];
    let mut v = value;
    for i in (0..len).rev() {
        out[i] = (v & 0xFF) as u8;
        v >>= 8;
    }
    out[0] |= 1 << (8 - len);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn id_roundtrip() {
        assert_eq!(read_id(&[0x1A, 0x45, 0xDF, 0xA3]), Ok((0x1A45DFA3, 4)));
        assert_eq!(read_id(&[0xEC]), Ok((0xEC, 1)));
        assert_eq!(read_id(&[0x0F]), Err(VintError::Invalid));
        assert_eq!(read_id(&[0x1A, 0x45]), Err(VintError::Eof));
    }

    #[test]
    fn size_known_and_unknown() {
        assert_eq!(read_size(&[0x81]), Ok((Size::Known(1), 1)));
        assert_eq!(read_size(&[0x40, 0x02]), Ok((Size::Known(2), 2)));
        assert_eq!(read_size(&[0xFF]), Ok((Size::Unknown, 1)));
        assert_eq!(read_size(&[0x01, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF]), Ok((Size::Unknown, 8)));
        assert_eq!(read_size(&[0x00]), Err(VintError::Invalid));
    }

    #[test]
    fn size_fixed_length_roundtrip() {
        for len in 1..=8usize {
            for v in [0u64, 1, 126.min((1 << (7 * len)) - 2), (1u64 << (7 * len)) - 2] {
                let enc = write_size(v, len).unwrap();
                assert_eq!(enc.len(), len);
                assert_eq!(read_size(&enc), Ok((Size::Known(v), len)));
            }
        }
        assert_eq!(write_size(127, 1), Err(VintError::TooLarge(127, 1)));
    }
}
