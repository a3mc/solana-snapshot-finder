//! `HttpPeerClient`: `PeerClient` over plain HTTP to `<rpc address>`.

use std::net::SocketAddr;
use std::num::NonZeroU64;
use std::path::{Path, PathBuf};
use std::time::Duration;

use super::download::RateBounds;
use super::{download, probe, speed_test};
use crate::selection::{ArchiveKind, serving_limit};
use crate::source::{PeerClient, PeerError, Probe, SpeedTest};

/// Longest wait for data on an open connection during a download. Agave
/// downloads snapshots with `reqwest::blocking::Client::new()` (solana-sdk
/// `file-download`), whose default 30 s timeout applies to each body read.
const READ_TIMEOUT: Duration = Duration::from_secs(30);

/// Time from the start of a download after which its average rate is
/// checked against the serving limit.
const FLOOR_START: Duration = Duration::from_mins(1);

#[derive(Debug, Clone)]
pub struct HttpPeerClient {
    http: reqwest::Client,
    probe_timeout: Duration,
    max_rate_bps: Option<NonZeroU64>,
}

impl HttpPeerClient {
    /// Redirects are not followed: a probe reads the `Location` header.
    /// No idle connections are kept: reqwest keeps them 90 s without a
    /// per-host limit (`ClientBuilder` defaults), which over thousands of
    /// probed nodes exceeds the open file limit.
    pub fn new(
        probe_timeout: Duration,
        max_rate_bps: Option<NonZeroU64>,
    ) -> Result<Self, reqwest::Error> {
        let http = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .pool_max_idle_per_host(0)
            .connect_timeout(probe_timeout)
            .read_timeout(READ_TIMEOUT)
            .build()?;
        Ok(Self {
            http,
            probe_timeout,
            max_rate_bps,
        })
    }
}

impl PeerClient for HttpPeerClient {
    async fn probe(&self, addr: SocketAddr) -> Result<Probe, PeerError> {
        probe::probe(&self.http, addr, self.probe_timeout).await
    }

    async fn speed_test(
        &self,
        addr: SocketAddr,
        file_name: &str,
        duration: Duration,
    ) -> Result<SpeedTest, PeerError> {
        speed_test::speed_test(&self.http, addr, file_name, duration, self.probe_timeout).await
    }

    async fn download(
        &self,
        addr: SocketAddr,
        file_name: &str,
        kind: ArchiveKind,
        dir: &Path,
        on_bytes: &(dyn Fn(u64, u64) + Sync),
    ) -> Result<PathBuf, PeerError> {
        let bounds = RateBounds {
            max_bps: self.max_rate_bps,
            limit: serving_limit(kind),
            floor_start: FLOOR_START,
        };
        download::download(&self.http, addr, file_name, dir, bounds, on_bytes).await
    }
}
