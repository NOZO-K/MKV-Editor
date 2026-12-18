use crate::vint::{read_id, read_size, Size, VintError};

/// Parsed element header located at an absolute offset in the file buffer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Header {
    pub id: u32,
    /// Absolute offset of the first header byte.
    pub offset: u64,
    /// Length of ID + size field.
    pub header_len: u8,
    pub size: Size,
    /// Absolute end offset (exclusive), clamped to the parent end.
    /// Unknown-size elements extend to the parent end.
    pub end: u64,
}

impl Header {
    pub fn data_offset(&self) -> u64 {
        self.offset + u64::from(self.header_len)
    }
    pub fn data_len(&self) -> u64 {
        self.end - self.data_offset()
    }
}

/// Reads the element header at `pos`, bounded by `parent_end`.
pub fn read_header(buf: &[u8], pos: u64, parent_end: u64) -> Result<Header, VintError> {
    // `pos` may come from an index entry of a damaged file: out of range is an error.
    let limit = parent_end.min(buf.len() as u64) as usize;
    let slice = buf.get(pos as usize..limit).ok_or(VintError::Eof)?;
    let (id, id_len) = read_id(slice)?;
    let (size, size_len) = read_size(&slice[id_len..])?;
    let header_len = id_len + size_len;
    let data_start = pos + header_len as u64;
    let end = match size {
        Size::Known(n) => data_start.saturating_add(n).min(parent_end),
        Size::Unknown => parent_end,
    };
    Ok(Header { id, offset: pos, header_len: header_len as u8, size, end })
}

/// Iterator over the direct children found in `[start, end)`.
pub struct Children<'a> {
    buf: &'a [u8],
    pos: u64,
    end: u64,
    failed: bool,
}

pub fn children(buf: &[u8], start: u64, end: u64) -> Children<'_> {
    Children { buf, pos: start, end: end.min(buf.len() as u64), failed: false }
}

impl Iterator for Children<'_> {
    type Item = Result<Header, VintError>;
    fn next(&mut self) -> Option<Self::Item> {
        if self.failed || self.pos >= self.end {
            return None;
        }
        match read_header(self.buf, self.pos, self.end) {
            Ok(h) => {
                self.pos = h.end;
                Some(Ok(h))
            }
            Err(e) => {
                self.failed = true;
                Some(Err(e))
            }
        }
    }
}

/// Reads an unsigned integer element payload (big endian, 0..=8 bytes).
pub fn read_uint(data: &[u8]) -> u64 {
    data.iter().fold(0u64, |a, &b| (a << 8) | u64::from(b))
}
