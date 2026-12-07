//! `FakePeers`: `PeerClient` with fixed answers per address, for pipeline tests.

use std::collections::HashMap;
use std::future::{Future, ready};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::selection::ArchiveKind;
use crate::source::{PeerClient, PeerError, Probe, SpeedTest};

/// Failure kinds, built into a fresh `PeerError` on each call.
#[derive(Debug, Clone, Copy)]
pub enum Fail {
    Timeout,
    Refused,
    NotFound,
    Status(u16),
    BadLocation,
    Disk,
}

impl Fail {
    fn error(self) -> PeerError {
        match self {
            Self::Timeout => PeerError::Timeout,
            Self::Refused => PeerError::Transport("refused".into()),
            Self::NotFound => PeerError::NotFound,
            Self::Status(status) => PeerError::HttpStatus(status),
            Self::BadLocation => PeerError::InvalidLocation("/x".to_owned()),
            Self::Disk => PeerError::Io(std::io::Error::other("disk full")),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Peer {
    /// Answers in call order; the last one repeats.
    pub probes: Vec<Result<Probe, Fail>>,
    pub speed: Result<SpeedTest, Fail>,
    pub download: Result<(), Fail>,
}

impl Peer {
    pub fn serving(full: &str, incremental: Option<&str>, latency_ms: u64) -> Self {
        Self {
            probes: vec![Ok(Probe::new(
                full.parse().unwrap(),
                incremental.map(|name| name.parse().unwrap()),
                Duration::from_millis(latency_ms),
            ))],
            speed: Err(Fail::Refused),
            download: Err(Fail::Refused),
        }
    }

    pub fn failing(fail: Fail) -> Self {
        Self {
            probes: vec![Err(fail)],
            speed: Err(fail),
            download: Err(fail),
        }
    }
}

type Downloads = Arc<Mutex<Vec<(SocketAddr, String)>>>;

#[derive(Debug, Clone, Default)]
pub struct FakePeers {
    peers: Arc<HashMap<SocketAddr, Peer>>,
    probe_calls: Arc<Mutex<HashMap<SocketAddr, usize>>>,
    /// `(addr, file name)` of each download, in call order.
    pub downloads: Downloads,
}

impl FakePeers {
    pub fn new(peers: impl IntoIterator<Item = (&'static str, Peer)>) -> Self {
        Self {
            peers: Arc::new(
                peers
                    .into_iter()
                    .map(|(addr, peer)| (addr.parse().unwrap(), peer))
                    .collect(),
            ),
            ..Self::default()
        }
    }

    pub fn probe_calls(&self, addr: &str) -> usize {
        let addr: SocketAddr = addr.parse().unwrap();
        self.probe_calls
            .lock()
            .unwrap()
            .get(&addr)
            .copied()
            .unwrap_or(0)
    }
}

impl FakePeers {
    fn next_probe(&self, addr: SocketAddr) -> Result<Probe, PeerError> {
        let mut calls = self.probe_calls.lock().unwrap();
        let count = calls.entry(addr).or_insert(0);
        let call = *count;
        *count += 1;
        drop(calls);
        let peer = self.peers.get(&addr).ok_or(PeerError::Timeout)?;
        peer.probes[call.min(peer.probes.len() - 1)]
            .clone()
            .map_err(Fail::error)
    }
}

impl PeerClient for FakePeers {
    fn probe(&self, addr: SocketAddr) -> impl Future<Output = Result<Probe, PeerError>> + Send {
        ready(self.next_probe(addr))
    }

    fn speed_test(
        &self,
        addr: SocketAddr,
        _file_name: &str,
        _duration: Duration,
    ) -> impl Future<Output = Result<SpeedTest, PeerError>> + Send {
        ready(
            self.peers
                .get(&addr)
                .map_or(Err(PeerError::Timeout), |peer| {
                    peer.speed.map_err(Fail::error)
                }),
        )
    }

    fn download(
        &self,
        addr: SocketAddr,
        file_name: &str,
        _kind: ArchiveKind,
        dir: &Path,
        on_bytes: &(dyn Fn(u64, u64) + Sync),
    ) -> impl Future<Output = Result<PathBuf, PeerError>> + Send {
        self.downloads
            .lock()
            .unwrap()
            .push((addr, file_name.to_owned()));
        let result = self
            .peers
            .get(&addr)
            .ok_or(PeerError::Timeout)
            .and_then(|peer| peer.download.map_err(Fail::error))
            .map(|()| {
                on_bytes(1, 1);
                dir.join(file_name)
            });
        ready(result)
    }
}
