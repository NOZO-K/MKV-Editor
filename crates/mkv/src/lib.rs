//! Matroska structure model built on top of the `ebml` crate.

pub mod ids;
mod file;
mod block;
mod crc;
mod index;

pub use block::{parse_block, BlockInfo};
pub use file::{ClusterInfo, Error, MkvFile, SubtitleBlock, Track, TrackKind};
pub use crc::{cluster_crc, CrcInfo};
pub use index::{check_index, index_refs, IndexKind, IndexRef};
