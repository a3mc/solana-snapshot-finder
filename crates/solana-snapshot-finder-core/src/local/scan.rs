//! Highest local full archive and highest incremental archive per base slot.

use std::collections::BTreeMap;
use std::collections::btree_map::Entry;
use std::io;
use std::path::{Path, PathBuf};
use std::str::FromStr;

use tokio::fs::{DirEntry, ReadDir};

use crate::error::Error;
use crate::snapshot::{FullSnapshotArchive, IncrementalSnapshotArchive, Slot};

/// Agave `SNAPSHOT_ARCHIVE_DOWNLOAD_DIR`: archives downloaded by validator
/// bootstrap, read with the archives of the parent directory.
const REMOTE_DIR: &str = "remote";

/// Archives with their paths.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LocalArchives {
    full: Option<(FullSnapshotArchive, PathBuf)>,
    /// Highest incremental per base slot: a downloaded full archive loads
    /// with the incremental archives already on its slot.
    incrementals: BTreeMap<Slot, (IncrementalSnapshotArchive, PathBuf)>,
}

impl LocalArchives {
    /// Paths are the bare file names.
    #[cfg(test)]
    pub fn new(
        full: Option<FullSnapshotArchive>,
        incremental: Option<IncrementalSnapshotArchive>,
    ) -> Self {
        Self {
            full: full.map(|f| {
                let path = PathBuf::from(f.to_string());
                (f, path)
            }),
            incrementals: incremental
                .map(|i| {
                    let path = PathBuf::from(i.to_string());
                    (i.base_slot(), (i, path))
                })
                .into_iter()
                .collect(),
        }
    }

    /// Highest slot, as Agave `get_highest_full_snapshot_archive_info`.
    pub fn full(&self) -> Option<&FullSnapshotArchive> {
        self.full.as_ref().map(|(full, _)| full)
    }

    /// Highest slot on `full`, as Agave `get_highest_incremental_snapshot_archive_info`.
    pub fn incremental(&self) -> Option<&IncrementalSnapshotArchive> {
        self.incremental_on(self.full()?.slot())
            .map(|(incremental, _)| incremental)
    }

    /// Highest slot with base slot `base`, with its path.
    pub fn incremental_on(&self, base: Slot) -> Option<(&IncrementalSnapshotArchive, &Path)> {
        self.incrementals
            .get(&base)
            .map(|(incremental, path)| (incremental, path.as_path()))
    }

    /// Paths of the archives Agave loads: `full`, then `incremental`.
    pub fn files(&self) -> Vec<PathBuf> {
        let Some((full, path)) = &self.full else {
            return Vec::new();
        };
        let incremental = self.incremental_on(full.slot()).map(|(_, path)| path);
        std::iter::once(path.as_path())
            .chain(incremental)
            .map(Path::to_path_buf)
            .collect()
    }

    /// Slot of the snapshot Agave loads: `incremental`, else `full`.
    pub fn snapshot_slot(&self) -> Option<Slot> {
        self.incremental()
            .map(IncrementalSnapshotArchive::slot)
            .or_else(|| self.full().map(FullSnapshotArchive::slot))
    }

    /// Path of the highest local full archive if it has the slot and hash of `full`.
    pub fn same_full(&self, full: &FullSnapshotArchive) -> Option<&Path> {
        self.full
            .as_ref()
            .filter(|(have, _)| have.slot() == full.slot() && have.hash() == full.hash())
            .map(|(_, path)| path.as_path())
    }

    /// Agave would load a local archive instead of a snapshot on `full`:
    /// `full` is below the local full archive or at its slot with another
    /// hash (Agave orders full archives by slot only,
    /// `snapshots/src/snapshot_archive_info.rs`). Under `--slot` (`target`),
    /// also when a local incremental on `full` is above the target; the
    /// local snapshot slot is not compared, as at a cluster restart it is
    /// normally past the target.
    pub fn is_newer(&self, full: &FullSnapshotArchive, target: Option<Slot>) -> bool {
        let shadows = self.full().is_some_and(|have| {
            have.slot() > full.slot() || (have.slot() == full.slot() && have.hash() != full.hash())
        });
        shadows
            || target.is_some_and(|target| {
                self.incremental_on(full.slot())
                    .is_some_and(|(have, _)| have.slot() > target)
            })
    }
}

/// Full archives from `full_dir`, incremental archives from `incremental_dir`.
///
/// Each directory is read with its `remote/` subdirectory, as Agave
/// `snapshot_archives_iter`. Names that are not archive names are ignored.
/// The error names the directory that could not be read.
pub async fn scan(full_dir: &Path, incremental_dir: &Path) -> Result<LocalArchives, Error> {
    let full = archive_paths(full_dir)
        .await?
        .into_iter()
        .filter_map(parsed::<FullSnapshotArchive>)
        .max_by_key(|(full, _)| full.slot());
    let mut incrementals = BTreeMap::new();
    for (incremental, path) in archive_paths(incremental_dir)
        .await?
        .into_iter()
        .filter_map(parsed::<IncrementalSnapshotArchive>)
    {
        match incrementals.entry(incremental.base_slot()) {
            Entry::Vacant(entry) => {
                entry.insert((incremental, path));
            }
            // The last of equal slots; Agave's pick is unspecified (`sort_unstable`).
            Entry::Occupied(mut entry) if entry.get().0.slot() <= incremental.slot() => {
                entry.insert((incremental, path));
            }
            Entry::Occupied(_) => {}
        }
    }
    Ok(LocalArchives { full, incrementals })
}

/// The archive named by the file name of `path`, with `path`.
fn parsed<T: FromStr>(path: PathBuf) -> Option<(T, PathBuf)> {
    let archive = path.file_name()?.to_str()?.parse().ok()?;
    Some((archive, path))
}

/// Paths of the entries of `dir` and, if it is a directory, `dir/remote`.
async fn archive_paths(dir: &Path) -> Result<Vec<PathBuf>, Error> {
    let mut paths = file_paths(dir).await.map_err(|source| Error::SnapshotDir {
        path: dir.to_path_buf(),
        source,
    })?;
    let remote = dir.join(REMOTE_DIR);
    match file_paths(&remote).await {
        Ok(found) => paths.extend(found),
        Err(err) if err.kind() == io::ErrorKind::NotFound => {}
        Err(err) if err.kind() == io::ErrorKind::NotADirectory => {
            tracing::info!(path = %remote.display(), "not a directory; no remote archives read");
        }
        // Unreadable: it may hold the archive Agave loads.
        Err(source) => {
            return Err(Error::SnapshotDir {
                path: remote,
                source,
            });
        }
    }
    Ok(paths)
}

async fn file_paths(dir: &Path) -> io::Result<Vec<PathBuf>> {
    let mut entries = tokio::fs::read_dir(dir).await?;
    let mut paths = Vec::new();
    while let Some(entry) = next_entry(&mut entries, dir).await {
        paths.push(entry.path());
    }
    Ok(paths)
}

/// Next entry of `entries`, skipping unreadable ones as Agave
/// `snapshot_archives_iter`. The iterator ends after an error.
pub(super) async fn next_entry(entries: &mut ReadDir, dir: &Path) -> Option<DirEntry> {
    loop {
        match entries.next_entry().await {
            Ok(entry) => return entry,
            Err(err) => {
                tracing::debug!(dir = %dir.display(), error = %err, "directory entry skipped");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    const HASH: &str = "11111111111111111111111111111111";

    fn temp_dir(test: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ssf-scan-{test}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn touch(dir: &Path, name: &str) {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(dir.join(name), b"").unwrap();
    }

    #[tokio::test(flavor = "current_thread")]
    async fn picks_highest_full_and_its_highest_incremental_across_remote() {
        let dir = temp_dir("highest");
        let remote = dir.join(REMOTE_DIR);
        touch(&dir, &format!("snapshot-100-{HASH}.tar.zst"));
        touch(&remote, &format!("snapshot-200-{HASH}.tar.zst"));
        touch(
            &dir,
            &format!("incremental-snapshot-100-300-{HASH}.tar.zst"),
        );
        touch(
            &remote,
            &format!("incremental-snapshot-200-250-{HASH}.tar.zst"),
        );
        touch(
            &dir,
            &format!("incremental-snapshot-200-240-{HASH}.tar.zst"),
        );
        let local = scan(&dir, &dir).await.unwrap();
        assert_eq!(local.full().unwrap().slot().get(), 200);
        assert_eq!(local.incremental().unwrap().slot().get(), 250);
        assert_eq!(local.snapshot_slot(), Some(Slot::new(250)));
        assert_eq!(
            local.files(),
            [
                remote.join(format!("snapshot-200-{HASH}.tar.zst")),
                remote.join(format!("incremental-snapshot-200-250-{HASH}.tar.zst")),
            ]
        );
    }

    #[tokio::test(flavor = "current_thread")]
    async fn reads_incremental_from_its_own_dir() {
        let dir = temp_dir("separate");
        let full_dir = dir.join("full");
        let incremental_dir = dir.join("incremental");
        touch(&full_dir, &format!("snapshot-100-{HASH}.tar.zst"));
        touch(
            &full_dir,
            &format!("incremental-snapshot-100-300-{HASH}.tar.zst"),
        );
        touch(
            &incremental_dir,
            &format!("incremental-snapshot-100-200-{HASH}.tar.zst"),
        );
        let local = scan(&full_dir, &incremental_dir).await.unwrap();
        assert_eq!(local.incremental().unwrap().slot().get(), 200);
    }

    #[test]
    fn is_newer_as_agave_loads() {
        let full = |slot: u64, byte: u8| -> FullSnapshotArchive {
            let hash = crate::snapshot::SnapshotHash::new([byte; 32]);
            format!("snapshot-{slot}-{hash}.tar.zst").parse().unwrap()
        };
        let local = LocalArchives::new(Some(full(100, 1)), Some(have_at(100, 180)));
        assert_eq!(
            local.same_full(&full(100, 1)),
            Some(Path::new(&full(100, 1).to_string()))
        );
        assert_eq!(local.same_full(&full(100, 2)), None);
        // Full archive below, or at its slot with another hash.
        assert!(local.is_newer(&full(90, 1), None));
        assert!(local.is_newer(&full(100, 2), None));
        assert!(!local.is_newer(&full(100, 1), None));
        assert!(!local.is_newer(&full(150, 1), None));
        // Local incremental on the full archive above `--slot`.
        let orphan = LocalArchives::new(None, Some(have_at(200, 260)));
        let slot = Slot::new;
        assert!(orphan.is_newer(&full(200, 1), Some(slot(250))));
        assert!(!orphan.is_newer(&full(200, 1), Some(slot(260))));
        assert!(!orphan.is_newer(&full(200, 1), None));
        assert!(!LocalArchives::default().is_newer(&full(1, 1), None));
    }

    /// Cluster restart: the local snapshot is past `--slot`; Agave loads the
    /// higher full archive with its incremental.
    #[test]
    fn slot_target_ignores_a_local_snapshot_past_it() {
        let full = |slot: u64| -> FullSnapshotArchive {
            format!("snapshot-{slot}-{HASH}.tar.zst").parse().unwrap()
        };
        let local = LocalArchives::new(Some(full(100)), Some(have_at(100, 180)));
        let target = Some(Slot::new(150));
        assert!(!local.is_newer(&full(120), target));
        assert!(local.is_newer(&full(90), target));
    }

    fn have_at(base: u64, slot: u64) -> IncrementalSnapshotArchive {
        format!("incremental-snapshot-{base}-{slot}-{HASH}.tar.zst")
            .parse()
            .unwrap()
    }

    #[tokio::test(flavor = "current_thread")]
    async fn keeps_incrementals_on_other_base_slots() {
        let dir = temp_dir("other-base");
        touch(&dir, &format!("snapshot-100-{HASH}.tar.zst"));
        touch(
            &dir,
            &format!("incremental-snapshot-100-150-{HASH}.tar.zst"),
        );
        touch(
            &dir,
            &format!("incremental-snapshot-200-400-{HASH}.tar.zst"),
        );
        touch(
            &dir,
            &format!("incremental-snapshot-200-500-{HASH}.tar.zst"),
        );
        let local = scan(&dir, &dir).await.unwrap();
        assert_eq!(local.incremental().unwrap().slot().get(), 150);
        let (on_200, _) = local.incremental_on(Slot::new(200)).unwrap();
        assert_eq!(on_200.slot().get(), 500);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn ignores_partial_and_other_files() {
        let dir = temp_dir("partial");
        touch(&dir, &format!("snapshot-300-{HASH}.tar.zst.partial"));
        touch(&dir, "genesis.tar.bz2");
        assert_eq!(scan(&dir, &dir).await.unwrap(), LocalArchives::default());
    }

    #[tokio::test(flavor = "current_thread")]
    async fn remote_file_is_ignored() {
        let dir = temp_dir("remote-file");
        touch(&dir, REMOTE_DIR);
        touch(&dir, &format!("snapshot-100-{HASH}.tar.zst"));
        let local = scan(&dir, &dir).await.unwrap();
        assert_eq!(local.full().unwrap().slot().get(), 100);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn missing_snapshot_dir_is_an_error() {
        let dir = temp_dir("missing").join("absent");
        let Err(Error::SnapshotDir { path, source }) = scan(&dir, &dir).await else {
            panic!("expected a snapshot_dir error");
        };
        assert_eq!(path, dir);
        assert_eq!(source.kind(), io::ErrorKind::NotFound);
    }
}
