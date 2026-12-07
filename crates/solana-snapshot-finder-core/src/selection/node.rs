//! `Node`: a cluster node as listed by `getClusterNodes`, with the RPC address probed.

use std::net::SocketAddr;

/// Where the probed RPC address came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum RpcSource {
    /// `rpc` field of `getClusterNodes`.
    Gossip,
    /// Gossip IP and `--private-rpc-port`.
    PrivateRpc,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Node {
    identity: String,
    rpc_addr: SocketAddr,
    rpc_source: RpcSource,
    version: Option<String>,
}

impl Node {
    pub const fn new(
        identity: String,
        rpc_addr: SocketAddr,
        rpc_source: RpcSource,
        version: Option<String>,
    ) -> Self {
        Self {
            identity,
            rpc_addr,
            rpc_source,
            version,
        }
    }

    /// Identity pubkey, base58.
    pub fn identity(&self) -> &str {
        &self.identity
    }

    pub const fn rpc_addr(&self) -> SocketAddr {
        self.rpc_addr
    }

    pub const fn rpc_source(&self) -> RpcSource {
        self.rpc_source
    }

    /// `version` field of `getClusterNodes`.
    pub fn version(&self) -> Option<&str> {
        self.version.as_deref()
    }
}
