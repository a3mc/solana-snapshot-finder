//! `FullSnapshotArchive`: name of a full snapshot archive,
//! `snapshot-<slot>-<hash>.<ext>`.

use std::fmt;
use std::str::FromStr;

use super::archive_format::ArchiveFormat;
use super::error::ArchiveNameError;
use super::name_parts::{hash_field, slot_field};
use super::slot::Slot;
use super::snapshot_hash::SnapshotHash;

const PREFIX: &str = "snapshot-";
const KIND: &str = "full";

/// A full snapshot archive, identified by its file name.
///
/// Parse with [`str::parse`]; [`fmt::Display`] prints the file name back.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize)]
pub struct FullSnapshotArchive {
    slot: Slot,
    hash: SnapshotHash,
    format: ArchiveFormat,
}

impl FullSnapshotArchive {
    /// Slot of the snapshot.
    pub const fn slot(&self) -> Slot {
        self.slot
    }

    /// Hash of the snapshot.
    pub const fn hash(&self) -> SnapshotHash {
        self.hash
    }

    /// Compression of the archive.
    pub const fn format(&self) -> ArchiveFormat {
        self.format
    }
}

impl FromStr for FullSnapshotArchive {
    type Err = ArchiveNameError;

    fn from_str(name: &str) -> Result<Self, Self::Err> {
        let shape = || ArchiveNameError::Shape(name.to_owned(), KIND);
        let (stem, format) = ArchiveFormat::split_extension(name).ok_or_else(shape)?;
        let fields = stem.strip_prefix(PREFIX).ok_or_else(shape)?;
        let (slot, hash) = fields.split_once('-').ok_or_else(shape)?;
        Ok(Self {
            slot: slot_field(name, slot)?,
            hash: hash_field(name, hash)?,
            format,
        })
    }
}

impl fmt::Display for FullSnapshotArchive {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{PREFIX}{}-{}.{}", self.slot, self.hash, self.format)
    }
}

#[cfg(test)]
mod tests {
    //! Cases from Agave `snapshots/src/paths.rs`,
    //! `test_parse_full_snapshot_archive_filename`.
    use super::*;

    /// Agave's `Hash::default()`: 32 zero bytes.
    fn default_hash() -> String {
        super::super::base58::encode_32(&[0; 32])
    }

    /// Stands in for Agave's `Hash::new_unique()`: any valid non-default hash.
    fn unique_hash() -> String {
        super::super::base58::encode_32(&[0x5a; 32])
    }

    fn parse(name: &str) -> Result<FullSnapshotArchive, ArchiveNameError> {
        name.parse()
    }

    #[test]
    fn parses_valid_names() {
        let zst = parse(&format!("snapshot-43-{}.tar.zst", default_hash())).unwrap();
        assert_eq!(zst.slot(), Slot::new(43));
        assert_eq!(zst.hash().to_bytes(), [0; 32]);
        assert_eq!(zst.format(), ArchiveFormat::TarZstd);

        let lz4 = parse(&format!("snapshot-45-{}.tar.lz4", default_hash())).unwrap();
        assert_eq!(lz4.slot(), Slot::new(45));
        assert_eq!(lz4.hash().to_bytes(), [0; 32]);
        assert_eq!(lz4.format(), ArchiveFormat::TarLz4);
    }

    #[test]
    fn serializes_slot_hash_format() {
        let name = format!("snapshot-43-{}.tar.zst", default_hash());
        let json = serde_json::to_value(parse(&name).unwrap()).unwrap();
        assert_eq!(
            json,
            serde_json::json!({ "slot": 43, "hash": default_hash(), "format": "tar.zst" })
        );
    }

    #[test]
    fn prints_name_as_agave_builds_it() {
        let name = format!("snapshot-43-{}.tar.zst", default_hash());
        assert_eq!(parse(&name).unwrap().to_string(), name);
    }

    #[test]
    fn rejects_invalid_names() {
        let unique = unique_hash();
        for name in [
            "invalid".to_owned(),
            "snapshot-bad!slot-bad!hash.bad!ext".to_owned(),
            "snapshot-12345678-bad!hash.bad!ext".to_owned(),
            format!("snapshot-12345678-{unique}.bad!ext"),
            "snapshot-12345678-bad!hash.tar.zst".to_owned(),
            format!("snapshot-bad!slot-{unique}.bad!ext"),
            format!("snapshot-bad!slot-{unique}.tar.zst"),
            "snapshot-bad!slot-bad!hash.tar.zst".to_owned(),
        ] {
            assert!(parse(&name).is_err(), "accepted {name}");
        }
    }
}
