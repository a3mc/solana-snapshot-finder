//! Snapshot vocabulary: slots, snapshot hashes, archive formats, and the
//! full and incremental snapshot archive names served by validators.
//!
//! Pure data and parsing; performs no I/O and depends on no other module.

mod archive_format;
mod base58;
mod error;
mod full_archive;
mod incremental_archive;
mod name_parts;
mod slot;
mod snapshot_hash;

pub use archive_format::ArchiveFormat;
pub use error::{ArchiveNameError, InvalidSnapshotHash};
pub use full_archive::FullSnapshotArchive;
pub use incremental_archive::IncrementalSnapshotArchive;
pub use slot::Slot;
pub use snapshot_hash::SnapshotHash;
