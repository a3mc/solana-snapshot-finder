//! `ArchiveFormat`: compression of a snapshot archive, read from its extension.
//!
//! Mirrors Agave `snapshots/src/archive_format.rs`.

use std::fmt;

/// Compression of a snapshot archive, as named by its file extension.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize)]
#[non_exhaustive]
pub enum ArchiveFormat {
    /// `.tar.zst`
    #[serde(rename = "tar.zst")]
    TarZstd,
    /// `.tar.lz4`
    #[serde(rename = "tar.lz4")]
    TarLz4,
}

impl ArchiveFormat {
    /// Every format.
    const ALL: [Self; 2] = [Self::TarZstd, Self::TarLz4];

    /// Extension without the leading dot, e.g. `tar.zst`.
    pub const fn extension(self) -> &'static str {
        match self {
            Self::TarZstd => "tar.zst",
            Self::TarLz4 => "tar.lz4",
        }
    }

    /// First 4 bytes of an archive in this format: the zstd and LZ4 frame
    /// magic numbers (RFC 8878 section 3.1.1; LZ4 frame format, section 2).
    pub const fn magic(self) -> [u8; 4] {
        match self {
            Self::TarZstd => [0x28, 0xB5, 0x2F, 0xFD],
            Self::TarLz4 => [0x04, 0x22, 0x4D, 0x18],
        }
    }

    /// Splits `name` into the part before `.<extension>` and the format.
    pub(crate) fn split_extension(name: &str) -> Option<(&str, Self)> {
        Self::ALL.into_iter().find_map(|format| {
            let stem = name.strip_suffix(format.extension())?.strip_suffix('.')?;
            Some((stem, format))
        })
    }
}

impl fmt::Display for ArchiveFormat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.extension())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_every_extension() {
        for format in ArchiveFormat::ALL {
            let name = format!(
                "snapshot-43-11111111111111111111111111111111.{}",
                format.extension()
            );
            assert_eq!(
                ArchiveFormat::split_extension(&name),
                Some(("snapshot-43-11111111111111111111111111111111", format))
            );
        }
    }

    /// `bad!ext` is Agave's invalid-extension case in `snapshots/src/paths.rs`.
    #[test]
    fn rejects_other_extension() {
        assert_eq!(
            ArchiveFormat::split_extension("snapshot-43-11111111111111111111111111111111.bad!ext"),
            None
        );
    }
}
