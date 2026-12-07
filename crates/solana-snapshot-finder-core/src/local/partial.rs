//! Leftover `<archive name>.partial` files of an interrupted download.

use std::io;
use std::path::{Path, PathBuf};

use super::scan::next_entry;
use crate::snapshot::{FullSnapshotArchive, IncrementalSnapshotArchive};

/// Suffix of a download in progress (`peer/download.rs`).
const PARTIAL_SUFFIX: &str = ".partial";

/// Removes regular files in `dir` named `<full or incremental archive
/// name>.partial` and returns their paths. Other entries are not touched.
pub async fn remove_partials(dir: &Path) -> io::Result<Vec<PathBuf>> {
    let mut entries = tokio::fs::read_dir(dir).await?;
    let mut removed = Vec::new();
    while let Some(entry) = next_entry(&mut entries, dir).await {
        let name = entry.file_name();
        let Some(archive) = name.to_str().and_then(|n| n.strip_suffix(PARTIAL_SUFFIX)) else {
            continue;
        };
        let is_archive = archive.parse::<FullSnapshotArchive>().is_ok()
            || archive.parse::<IncrementalSnapshotArchive>().is_ok();
        if is_archive && is_file(&entry).await {
            tokio::fs::remove_file(entry.path()).await?;
            removed.push(entry.path());
        }
    }
    Ok(removed)
}

/// Regular file, not followed through a symlink; `false` when unreadable.
async fn is_file(entry: &tokio::fs::DirEntry) -> bool {
    match entry.file_type().await {
        Ok(file_type) => file_type.is_file(),
        Err(err) => {
            tracing::debug!(path = %entry.path().display(), error = %err, "file type unreadable; kept");
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HASH: &str = "11111111111111111111111111111111";

    #[tokio::test(flavor = "current_thread")]
    async fn removes_only_archive_partials() {
        let dir = std::env::temp_dir().join(format!("ssf-partial-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let full = format!("snapshot-100-{HASH}.tar.zst.partial");
        let incremental = format!("incremental-snapshot-100-150-{HASH}.tar.zst.partial");
        for name in [&full, &incremental, "notes.partial", "genesis.tar.bz2"] {
            std::fs::write(dir.join(name), b"").unwrap();
        }
        let mut removed = remove_partials(&dir).await.unwrap();
        removed.sort();
        assert_eq!(removed, [dir.join(&incremental), dir.join(&full)]);
        assert!(dir.join("notes.partial").exists());
        assert!(dir.join("genesis.tar.bz2").exists());
    }

    #[tokio::test(flavor = "current_thread")]
    async fn keeps_partial_names_that_are_not_files() {
        let dir = std::env::temp_dir().join(format!("ssf-partial-dir-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let named_dir = dir.join(format!("snapshot-100-{HASH}.tar.zst.partial"));
        std::fs::create_dir_all(&named_dir).unwrap();
        assert_eq!(remove_partials(&dir).await.unwrap(), Vec::<PathBuf>::new());
        assert!(named_dir.is_dir());
    }
}
