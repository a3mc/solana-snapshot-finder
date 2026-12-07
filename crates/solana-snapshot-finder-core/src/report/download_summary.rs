//! `DownloadSummary`: what happened to each archive.

use std::path::{Path, PathBuf};
use std::time::Duration;

/// What happened to one archive.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum DownloadStatus {
    /// Written to the snapshot directory.
    Downloaded,
    /// Local full archive with the same slot and hash; local incremental on
    /// the full archive's slot at or above every incremental obtainable.
    SkippedLocalMatch,
    /// Not wanted: `--slot` at the full archive, or the full download failed.
    NotNeeded,
    /// No peer serves an incremental archive on the full archive.
    Unavailable,
    /// Every download attempt failed.
    Failed,
}

/// One archive's download.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ArchiveDownload {
    status: DownloadStatus,
    file: Option<PathBuf>,
    bytes: u64,
    duration_ms: u64,
    avg_throughput_bps: u64,
}

impl ArchiveDownload {
    pub(crate) const fn without_transfer(status: DownloadStatus) -> Self {
        Self {
            status,
            file: None,
            bytes: 0,
            duration_ms: 0,
            avg_throughput_bps: 0,
        }
    }

    /// `SkippedLocalMatch`: the local archive at `file` is kept.
    pub(crate) fn kept(file: PathBuf) -> Self {
        Self {
            file: Some(file),
            ..Self::without_transfer(DownloadStatus::SkippedLocalMatch)
        }
    }

    pub(crate) fn downloaded(file: PathBuf, bytes: u64, duration: Duration) -> Self {
        let micros = duration.as_micros().max(1);
        Self {
            status: DownloadStatus::Downloaded,
            file: Some(file),
            bytes,
            duration_ms: u64::try_from(duration.as_millis()).unwrap_or(u64::MAX),
            avg_throughput_bps: u64::try_from(u128::from(bytes) * 1_000_000 / micros)
                .unwrap_or(u64::MAX),
        }
    }

    /// What happened to the archive.
    pub const fn status(&self) -> DownloadStatus {
        self.status
    }

    /// Path of the downloaded archive, or of the local archive kept.
    pub fn file(&self) -> Option<&Path> {
        self.file.as_deref()
    }

    /// Bytes written.
    pub const fn bytes(&self) -> u64 {
        self.bytes
    }

    /// Transfer time of the successful download.
    pub const fn duration_ms(&self) -> u64 {
        self.duration_ms
    }

    /// `bytes` over `duration_ms`.
    pub const fn avg_throughput_bps(&self) -> u64 {
        self.avg_throughput_bps
    }
}

/// Full and incremental archive downloads.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct DownloadSummary {
    full: ArchiveDownload,
    incremental: ArchiveDownload,
}

impl DownloadSummary {
    pub(crate) const fn new(full: ArchiveDownload, incremental: ArchiveDownload) -> Self {
        Self { full, incremental }
    }

    /// The full archive.
    pub const fn full(&self) -> &ArchiveDownload {
        &self.full
    }

    /// The incremental archive actually fetched (`docs/CLI.md`, Download order).
    pub const fn incremental(&self) -> &ArchiveDownload {
        &self.incremental
    }
}
