//! Archive download to `<name>.partial`, renamed to `<name>` when complete.
//!
//! Agave serves archives whole (no `Range`), so a partial file is never
//! resumed: it is removed on failure and on cancellation.

use std::net::SocketAddr;
use std::num::NonZeroU64;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use reqwest::StatusCode;
use tokio::fs::File;
use tokio::io::AsyncWriteExt;

use crate::snapshot::ArchiveFormat;
use crate::source::PeerError;

/// Upper and lower bound of the download rate.
#[derive(Debug, Clone, Copy)]
pub struct RateBounds {
    /// `--max-rate`.
    pub max_bps: Option<NonZeroU64>,
    /// Time from the start within which the transfer must be able to finish
    /// at the average rate since the start.
    pub limit: Duration,
    /// Time from the start after which `limit` is checked.
    pub floor_start: Duration,
}

pub async fn download(
    http: &reqwest::Client,
    addr: SocketAddr,
    file_name: &str,
    dir: &Path,
    bounds: RateBounds,
    on_bytes: &(dyn Fn(u64, u64) + Sync),
) -> Result<PathBuf, PeerError> {
    let magic = ArchiveFormat::split_extension(file_name)
        .ok_or(PeerError::NotAnArchive)?
        .1
        .magic();
    let mut response = http
        .get(format!("http://{addr}/{file_name}"))
        .send()
        .await?;
    if response.status() != StatusCode::OK {
        return Err(PeerError::HttpStatus(response.status().as_u16()));
    }
    // Without a length, a body cut by a clean close cannot be told from a complete one.
    let expected = response
        .content_length()
        .ok_or(PeerError::NoContentLength)?;
    let mut partial = Partial::create(dir.join(format!("{file_name}.partial"))).await?;
    let start = Instant::now();
    let mut received: u64 = 0;
    let mut head = Vec::with_capacity(magic.len());
    while let Some(chunk) = response.chunk().await? {
        if head.len() < magic.len() {
            head.extend(chunk.iter().take(magic.len() - head.len()));
            if !magic.starts_with(&head) {
                return Err(PeerError::NotAnArchive);
            }
        }
        partial.file.write_all(&chunk).await?;
        received = received.saturating_add(chunk.len() as u64);
        on_bytes(received, expected);
        if let Some(rate) = bounds.max_bps {
            tokio::time::sleep(throttle_delay(received, rate, start.elapsed())).await;
        }
        let elapsed = start.elapsed();
        let remaining = expected.saturating_sub(received);
        if elapsed >= bounds.floor_start && !can_finish(elapsed, remaining, received, bounds.limit)
        {
            return Err(PeerError::TooSlow);
        }
    }
    if expected != received {
        return Err(PeerError::Truncated { expected, received });
    }
    if head.len() < magic.len() {
        return Err(PeerError::NotAnArchive);
    }
    finish(&mut partial.file, received).await?;
    let path = dir.join(file_name);
    tokio::fs::rename(&partial.path, &path).await?;
    partial.path = PathBuf::new();
    Ok(path)
}

/// Flushes, checks the length on disk against `received`, and syncs.
///
/// tokio `File::sync_all` discards the error of a pending write; `flush`
/// returns it.
async fn finish(file: &mut File, received: u64) -> Result<(), PeerError> {
    file.flush().await?;
    let on_disk = file.metadata().await?.len();
    if on_disk != received {
        return Err(PeerError::Io(std::io::Error::other(format!(
            "{on_disk} bytes on disk, {received} received"
        ))));
    }
    file.sync_all().await?;
    Ok(())
}

/// Whether `remaining` bytes at the average rate `received / elapsed`
/// finish within `limit` of the start.
fn can_finish(elapsed: Duration, remaining: u64, received: u64, limit: Duration) -> bool {
    if remaining == 0 {
        return true;
    }
    let remaining_micros = u128::from(remaining)
        .saturating_mul(elapsed.as_micros())
        .checked_div(u128::from(received))
        .unwrap_or(u128::MAX);
    elapsed.as_micros().saturating_add(remaining_micros) <= limit.as_micros()
}

/// Time to wait so that `received` bytes take at least `received / rate`.
fn throttle_delay(received: u64, rate: NonZeroU64, elapsed: Duration) -> Duration {
    let target_micros = u128::from(received) * 1_000_000 / u128::from(rate.get());
    let target = Duration::from_micros(u64::try_from(target_micros).unwrap_or(u64::MAX));
    target.saturating_sub(elapsed)
}

/// Removes the file on drop unless `path` was cleared after the rename.
struct Partial {
    path: PathBuf,
    file: File,
}

impl Partial {
    async fn create(path: PathBuf) -> std::io::Result<Self> {
        let file = File::create(&path).await?;
        Ok(Self { path, file })
    }
}

impl Drop for Partial {
    fn drop(&mut self) {
        // Runs on cancellation, where no await is possible; one unlink.
        if !self.path.as_os_str().is_empty() {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

#[cfg(test)]
#[path = "download_tests.rs"]
mod tests;
