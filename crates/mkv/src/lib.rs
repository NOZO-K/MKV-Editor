//! Matroska structure model built on top of the `ebml` crate.

mod block;
mod crc;
mod file;
pub mod ids;
mod index;

pub use block::{parse_block, BlockInfo};
pub use crc::{cluster_crc, CrcInfo};
pub use file::{ClusterInfo, Error, MkvFile, SubtitleBlock, Track, TrackKind};
pub use index::{check_index, index_refs, IndexKind, IndexRef};
