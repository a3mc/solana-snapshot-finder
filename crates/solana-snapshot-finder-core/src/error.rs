//! `Error`: conditions that prevent any search.

use std::error::Error as StdError;
use std::io;
use std::path::PathBuf;

/// A condition that prevents any search. Unsuccessful searches are
/// `Report::outcome`.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// Every `--rpc` URL failed.
    #[error("cluster RPC {url} failed")]
    #[non_exhaustive]
    RpcUnreachable {
        /// Last URL tried.
        url: String,
        /// Its failure.
        #[source]
        source: Box<dyn StdError + Send + Sync>,
    },
    /// The RPC node is not in its own `getClusterNodes` and
    /// `--expected-shred-version` is not set.
    #[error(
        "shred version of RPC node {identity} not found in getClusterNodes; set --expected-shred-version"
    )]
    #[non_exhaustive]
    ShredVersionUnknown {
        /// `getIdentity` result.
        identity: String,
    },
    /// A snapshot directory is missing or not writable.
    #[error("snapshot directory {}", path.display())]
    #[non_exhaustive]
    SnapshotDir {
        /// The directory.
        path: PathBuf,
        /// The failed check.
        #[source]
        source: io::Error,
    },
    /// A defect or a resource failure outside the search.
    #[error("{context}")]
    #[non_exhaustive]
    Internal {
        /// What failed.
        context: &'static str,
        /// Its failure.
        #[source]
        source: Box<dyn StdError + Send + Sync>,
    },
}

impl Error {
    /// `error.kind` of `docs/OUTPUT.md`.
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::RpcUnreachable { .. } => "rpc_unreachable",
            Self::ShredVersionUnknown { .. } => "shred_version_unknown",
            Self::SnapshotDir { .. } => "snapshot_dir",
            Self::Internal { .. } => "internal",
        }
    }
}
