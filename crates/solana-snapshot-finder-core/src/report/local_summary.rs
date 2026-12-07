//! `LocalSummary`: snapshot directories and the archives found in them.

use std::path::{Path, PathBuf};

use crate::snapshot::{FullSnapshotArchive, IncrementalSnapshotArchive};

/// Local archives at run start.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct LocalSummary {
    snapshot_dir: PathBuf,
    incremental_snapshot_dir: PathBuf,
    full: Option<FullSnapshotArchive>,
    incremental: Option<IncrementalSnapshotArchive>,
    files: Vec<PathBuf>,
    removed_partials: Vec<PathBuf>,
}

impl LocalSummary {
    pub(crate) const fn new(
        snapshot_dir: PathBuf,
        incremental_snapshot_dir: PathBuf,
        full: Option<FullSnapshotArchive>,
        incremental: Option<IncrementalSnapshotArchive>,
        files: Vec<PathBuf>,
        removed_partials: Vec<PathBuf>,
    ) -> Self {
        Self {
            snapshot_dir,
            incremental_snapshot_dir,
            full,
            incremental,
            files,
            removed_partials,
        }
    }

    /// `--snapshot-dir`.
    pub fn snapshot_dir(&self) -> &Path {
        &self.snapshot_dir
    }

    /// Highest local full archive, as Agave loads it.
    pub const fn full(&self) -> Option<&FullSnapshotArchive> {
        self.full.as_ref()
    }

    /// Highest local incremental archive on `full`.
    pub const fn incremental(&self) -> Option<&IncrementalSnapshotArchive> {
        self.incremental.as_ref()
    }

    /// Paths of `full` and `incremental`.
    pub fn files(&self) -> &[PathBuf] {
        &self.files
    }

    /// Leftover `.partial` files removed at startup.
    pub fn removed_partials(&self) -> &[PathBuf] {
        &self.removed_partials
    }
}
