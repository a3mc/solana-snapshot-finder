//! `IncrementalSnapshotArchive`: name of an incremental snapshot archive,
//! `incremental-snapshot-<base_slot>-<slot>-<hash>.<ext>`.

use std::fmt;
use std::str::FromStr;

use super::archive_format::ArchiveFormat;
use super::error::ArchiveNameError;
use super::name_parts::{hash_field, slot_field};
use super::slot::Slot;
use super::snapshot_hash::SnapshotHash;

const PREFIX: &str = "incremental-snapshot-";
const KIND: &str = "incremental";

/// An incremental snapshot archive, identified by its file name.
///
/// Applies on top of the full snapshot at `base_slot`. Parse with
/// [`str::parse`]; [`fmt::Display`] prints the file name back.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize)]
pub struct IncrementalSnapshotArchive {
    base_slot: Slot,
    slot: Slot,
    hash: SnapshotHash,
    format: ArchiveFormat,
}

impl IncrementalSnapshotArchive {
    /// Slot of the full snapshot this archive applies to.
    pub const fn base_slot(&self) -> Slot {
        self.base_slot
    }

    /// Slot of the incremental snapshot.
    pub const fn slot(&self) -> Slot {
        self.slot
    }

    /// Hash of the incremental snapshot.
    pub const fn hash(&self) -> SnapshotHash {
        self.hash
    }

    /// Compression of the archive.
    pub const fn format(&self) -> ArchiveFormat {
        self.format
    }
}

impl FromStr for IncrementalSnapshotArchive {
    type Err = ArchiveNameError;

    fn from_str(name: &str) -> Result<Self, Self::Err> {
        let shape = || ArchiveNameError::Shape(name.to_owned(), KIND);
        let (stem, format) = ArchiveFormat::split_extension(name).ok_or_else(shape)?;
        let fields = stem.strip_prefix(PREFIX).ok_or_else(shape)?;
        let (base, rest) = fields.split_once('-').ok_or_else(shape)?;
        let (slot, hash) = rest.split_once('-').ok_or_else(shape)?;
        Ok(Self {
            base_slot: slot_field(name, base)?,
            slot: slot_field(name, slot)?,
            hash: hash_field(name, hash)?,
            format,
        })
    }
}

impl fmt::Display for IncrementalSnapshotArchive {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{PREFIX}{}-{}-{}.{}",
            self.base_slot, self.slot, self.hash, self.format
        )
    }
}

#[cfg(test)]
mod tests {
    //! Cases from Agave `snapshots/src/paths.rs`,
    //! `test_parse_incremental_snapshot_archive_filename`.
    use super::*;

    /// Agave's `Hash::default()`: 32 zero bytes.
    fn default_hash() -> String {
        super::super::base58::encode_32(&[0; 32])
    }

    /// Stands in for Agave's `Hash::new_unique()`: any valid non-default hash.
    fn unique_hash() -> String {
        super::super::base58::encode_32(&[0x5a; 32])
    }

    fn parse(name: &str) -> Result<IncrementalSnapshotArchive, ArchiveNameError> {
        name.parse()
    }

    #[test]
    fn serializes_base_slot_slot_hash_format() {
        let name = format!("incremental-snapshot-43-234-{}.tar.lz4", default_hash());
        let json = serde_json::to_value(parse(&name).unwrap()).unwrap();
        assert_eq!(
            json,
            serde_json::json!({
                "base_slot": 43,
                "slot": 234,
                "hash": default_hash(),
                "format": "tar.lz4",
            })
        );
    }

    #[test]
    fn parses_valid_names() {
        let name = format!("incremental-snapshot-43-234-{}.tar.zst", default_hash());
        let zst = parse(&name).unwrap();
        assert_eq!(zst.base_slot(), Slot::new(43));
        assert_eq!(zst.slot(), Slot::new(234));
        assert_eq!(zst.hash().to_bytes(), [0; 32]);
        assert_eq!(zst.format(), ArchiveFormat::TarZstd);

        let name = format!("incremental-snapshot-45-456-{}.tar.lz4", default_hash());
        let lz4 = parse(&name).unwrap();
        assert_eq!(lz4.base_slot(), Slot::new(45));
        assert_eq!(lz4.slot(), Slot::new(456));
        assert_eq!(lz4.hash().to_bytes(), [0; 32]);
        assert_eq!(lz4.format(), ArchiveFormat::TarLz4);
    }

    #[test]
    fn prints_name_as_agave_builds_it() {
        let name = format!("incremental-snapshot-43-234-{}.tar.zst", default_hash());
        assert_eq!(parse(&name).unwrap().to_string(), name);
    }

    #[test]
    fn rejects_invalid_names() {
        let unique = unique_hash();
        for name in [
            "invalid".to_owned(),
            format!("snapshot-42-{unique}.tar.zst"),
            "incremental-snapshot-bad!slot-bad!slot-bad!hash.bad!ext".to_owned(),
            format!("incremental-snapshot-bad!slot-56785678-{unique}.tar.zst"),
            format!("incremental-snapshot-12345678-bad!slot-{unique}.tar.zst"),
            "incremental-snapshot-12341234-56785678-bad!HASH.tar.zst".to_owned(),
            format!("incremental-snapshot-12341234-56785678-{unique}.bad!ext"),
        ] {
            assert!(parse(&name).is_err(), "accepted {name}");
        }
    }
}
