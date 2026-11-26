//! Minimal EBML reading primitives (variable-length integers, element headers).

mod reader;
mod vint;
pub use reader::{children, read_header, read_uint, Children, Header};
pub use vint::{read_id, read_size, write_size, Size, VintError};

/// EBML Void element ID (padding).
pub const ID_VOID: u32 = 0xEC;
