//! `PeerClient`: snapshot redirect probe, speed test, and download from one node.

use std::error::Error;
use std::future::Future;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::selection::ArchiveKind;
use crate::snapshot::{FullSnapshotArchive, IncrementalSnapshotArchive};

/// Archives a node redirects to, and the time to the full snapshot redirect.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Probe {
    full: FullSnapshotArchive,
    incremental: Option<IncrementalSnapshotArchive>,
    latency: Duration,
}

impl Probe {
    pub const fn new(
        full: FullSnapshotArchive,
        incremental: Option<IncrementalSnapshotArchive>,
        latency: Duration,
    ) -> Self {
        Self {
            full,
            incremental,
            latency,
        }
    }

    pub const fn full(&self) -> &FullSnapshotArchive {
        &self.full
    }

    pub const fn incremental(&self) -> Option<&IncrementalSnapshotArchive> {
        self.incremental.as_ref()
    }

    pub const fn latency(&self) -> Duration {
        self.latency
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpeedTest {
    throughput_bps: u64,
    content_length: u64,
}

impl SpeedTest {
    pub const fn new(throughput_bps: u64, content_length: u64) -> Self {
        Self {
            throughput_bps,
            content_length,
        }
    }

    pub const fn throughput_bps(self) -> u64 {
        self.throughput_bps
    }

    /// `Content-Length` of the tested archive.
    pub const fn content_length(self) -> u64 {
        self.content_length
    }
}

#[derive(Debug, thiserror::Error)]
pub enum PeerError {
    #[error("request timed out")]
    Timeout,
    #[error("request failed")]
    Transport(#[source] Box<dyn Error + Send + Sync>),
    #[error("HTTP status {0}")]
    HttpStatus(u16),
    #[error("no snapshot served")]
    NotFound,
    #[error("invalid redirect location `{0}`")]
    InvalidLocation(String),
    #[error("received {received} of {expected} bytes")]
    Truncated { expected: u64, received: u64 },
    #[error("response has no Content-Length")]
    NoContentLength,
    #[error("body does not start with the archive format's magic number")]
    NotAnArchive,
    #[error("transfer rate cannot finish within the serving limit")]
    TooSlow,
    #[error("snapshot file I/O")]
    Io(#[from] std::io::Error),
}

/// HTTP requests to one node. Futures are `Send` for use in spawned tasks.
pub trait PeerClient {
    /// Full and incremental snapshot redirects.
    fn probe(&self, addr: SocketAddr) -> impl Future<Output = Result<Probe, PeerError>> + Send;

    /// Reads `file_name` for `duration` or until the body ends.
    fn speed_test(
        &self,
        addr: SocketAddr,
        file_name: &str,
        duration: Duration,
    ) -> impl Future<Output = Result<SpeedTest, PeerError>> + Send;

    /// Downloads `file_name`, an archive of `kind`, into `dir`; `on_bytes`
    /// receives the bytes received and the `Content-Length`.
    /// Returns the final path.
    fn download(
        &self,
        addr: SocketAddr,
        file_name: &str,
        kind: ArchiveKind,
        dir: &Path,
        on_bytes: &(dyn Fn(u64, u64) + Sync),
    ) -> impl Future<Output = Result<PathBuf, PeerError>> + Send;
}
