//! `SnapshotHash`: the 32-byte hash carried in a snapshot archive name.

use std::fmt;
use std::str::FromStr;

use super::base58;
use super::error::InvalidSnapshotHash;

/// Hash of a snapshot, as carried in the archive name.
///
/// Parses and prints as `solana_hash::Hash` does: base58 text of exactly
/// 32 bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SnapshotHash([u8; base58::LEN_BYTES]);

impl SnapshotHash {
    /// Wraps 32 hash bytes.
    pub const fn new(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    /// The 32 hash bytes.
    pub const fn to_bytes(self) -> [u8; 32] {
        self.0
    }
}

impl FromStr for SnapshotHash {
    type Err = InvalidSnapshotHash;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        base58::decode_32(text)
            .map(Self)
            .ok_or_else(|| InvalidSnapshotHash(text.to_owned()))
    }
}

impl fmt::Display for SnapshotHash {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&base58::encode_32(&self.0))
    }
}

/// Base58 string, as `Display`.
impl serde::Serialize for SnapshotHash {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}
