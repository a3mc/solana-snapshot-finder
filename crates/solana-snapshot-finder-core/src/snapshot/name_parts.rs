//! Field parsers shared by the full and incremental archive name parsers.
//!
//! Match Agave `snapshots/src/paths.rs`: a slot is `[[:digit:]]+` parsed as
//! `u64`; a hash is parsed as `solana_hash::Hash`.

use super::error::ArchiveNameError;
use super::slot::Slot;
use super::snapshot_hash::SnapshotHash;

/// Parses a slot field: one or more ASCII digits, value within `u64`.
pub(super) fn slot_field(name: &str, field: &str) -> Result<Slot, ArchiveNameError> {
    let digits_only = !field.is_empty() && field.bytes().all(|b| b.is_ascii_digit());
    digits_only
        .then(|| field.parse::<u64>().ok())
        .flatten()
        .map(Slot::new)
        .ok_or_else(|| ArchiveNameError::Slot {
            name: name.to_owned(),
            field: field.to_owned(),
        })
}

/// Parses the hash field.
pub(super) fn hash_field(name: &str, field: &str) -> Result<SnapshotHash, ArchiveNameError> {
    field.parse().map_err(|source| ArchiveNameError::Hash {
        name: name.to_owned(),
        source,
    })
}
