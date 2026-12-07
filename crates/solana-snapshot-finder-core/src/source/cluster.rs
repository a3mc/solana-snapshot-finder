//! `ClusterSource`: tip slot, gossip node list, and slot time of the cluster.

use std::error::Error;
use std::future::Future;
use std::net::SocketAddr;

use crate::selection::SlotTime;
use crate::snapshot::Slot;

/// A node listed by `getClusterNodes`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClusterNode {
    identity: String,
    gossip: Option<SocketAddr>,
    rpc: Option<SocketAddr>,
    version: Option<String>,
    shred_version: Option<u16>,
}

impl ClusterNode {
    pub const fn new(
        identity: String,
        gossip: Option<SocketAddr>,
        rpc: Option<SocketAddr>,
        version: Option<String>,
        shred_version: Option<u16>,
    ) -> Self {
        Self {
            identity,
            gossip,
            rpc,
            version,
            shred_version,
        }
    }

    /// Identity pubkey, base58.
    pub fn identity(&self) -> &str {
        &self.identity
    }

    pub const fn gossip(&self) -> Option<SocketAddr> {
        self.gossip
    }

    /// RPC address published in gossip.
    pub const fn rpc(&self) -> Option<SocketAddr> {
        self.rpc
    }

    pub fn version(&self) -> Option<&str> {
        self.version.as_deref()
    }

    pub const fn shred_version(&self) -> Option<u16> {
        self.shred_version
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ClusterSourceError {
    #[error("request failed")]
    Transport(#[source] Box<dyn Error + Send + Sync>),
    #[error("HTTP status {0}")]
    HttpStatus(u16),
    #[error("JSON-RPC error {code}: {message}")]
    Rpc { code: i64, message: String },
    #[error("invalid response")]
    InvalidResponse(#[source] Box<dyn Error + Send + Sync>),
}

/// Cluster RPC queries. Futures are `Send` for use in spawned tasks.
pub trait ClusterSource {
    /// Finalized slot.
    fn tip_slot(&self) -> impl Future<Output = Result<Slot, ClusterSourceError>> + Send;

    /// Identity pubkey of the RPC node, base58.
    fn identity(&self) -> impl Future<Output = Result<String, ClusterSourceError>> + Send;

    fn cluster_nodes(
        &self,
    ) -> impl Future<Output = Result<Vec<ClusterNode>, ClusterSourceError>> + Send;

    /// `None` when the samples hold no slots or no time.
    fn slot_time(
        &self,
    ) -> impl Future<Output = Result<Option<SlotTime>, ClusterSourceError>> + Send;
}
