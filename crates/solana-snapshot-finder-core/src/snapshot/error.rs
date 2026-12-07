//! Errors from parsing snapshot hashes and archive names.

/// Text that is not base58 of exactly 32 bytes.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("invalid snapshot hash `{0}`: expected base58 of exactly 32 bytes")]
pub struct InvalidSnapshotHash(pub(crate) String);

/// A file name that is not a valid snapshot archive name.
///
/// Every variant carries the full name.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum ArchiveNameError {
    /// Prefix, field count, or extension do not match the archive kind.
    #[error("`{0}` is not a {1} snapshot archive name")]
    Shape(String, &'static str),
    /// A slot field is not one or more digits within `u64`.
    #[error("`{name}`: invalid slot `{field}`")]
    Slot {
        /// The archive name.
        name: String,
        /// The slot field as found.
        field: String,
    },
    /// The hash field is not a valid snapshot hash.
    #[error("`{name}`: {source}")]
    Hash {
        /// The archive name.
        name: String,
        /// The hash error.
        source: InvalidSnapshotHash,
    },
}
