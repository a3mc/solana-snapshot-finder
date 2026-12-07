//! `CandidateEntry`: one usable peer in candidate order.

use std::net::SocketAddr;

use crate::selection::{Candidate, RpcSource};
use crate::snapshot::{FullSnapshotArchive, IncrementalSnapshotArchive, Slot};

/// A usable peer as ranked for speed testing.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct CandidateEntry {
    rank: u64,
    identity: String,
    rpc_addr: SocketAddr,
    rpc_source: RpcSource,
    version: Option<String>,
    full: FullSnapshotArchive,
    incremental: Option<IncrementalSnapshotArchive>,
    slots_behind_tip: u64,
    probe_latency_ms: u64,
}

impl CandidateEntry {
    pub(crate) fn new(rank: u64, candidate: &Candidate, tip: Slot) -> Self {
        let node = candidate.node();
        Self {
            rank,
            identity: node.identity().to_owned(),
            rpc_addr: node.rpc_addr(),
            rpc_source: node.rpc_source(),
            version: node.version().map(str::to_owned),
            full: candidate.full().clone(),
            incremental: candidate.incremental().cloned(),
            slots_behind_tip: candidate.slots_behind(tip),
            probe_latency_ms: u64::try_from(candidate.probe_latency().as_millis())
                .unwrap_or(u64::MAX),
        }
    }

    /// 1-based position in candidate order.
    pub const fn rank(&self) -> u64 {
        self.rank
    }

    /// Identity pubkey, base58.
    pub fn identity(&self) -> &str {
        &self.identity
    }

    /// Probed RPC address.
    pub const fn rpc_addr(&self) -> SocketAddr {
        self.rpc_addr
    }

    /// `version` field of `getClusterNodes`.
    pub fn version(&self) -> Option<&str> {
        self.version.as_deref()
    }

    /// Full archive served.
    pub const fn full(&self) -> &FullSnapshotArchive {
        &self.full
    }

    /// Incremental archive served on `full`, after filters.
    pub const fn incremental(&self) -> Option<&IncrementalSnapshotArchive> {
        self.incremental.as_ref()
    }

    /// Tip slot minus the incremental slot, or the full slot without one.
    pub const fn slots_behind_tip(&self) -> u64 {
        self.slots_behind_tip
    }

    /// Time to the full snapshot redirect.
    pub const fn probe_latency_ms(&self) -> u64 {
        self.probe_latency_ms
    }
}
