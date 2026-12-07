//! Discovery, verification, and download of Solana snapshots.
//!
//! Enumerates cluster nodes over JSON-RPC (`getClusterNodes`), probes each
//! node's `/snapshot.tar.bz2` and `/incremental-snapshot.tar.bz2` redirects,
//! filters and ranks candidates by slot age, latency, and version, counts
//! peers that serve the same snapshot, and downloads full and incremental
//! archives. Returns one `Report` per run and prints nothing.
//! Module map: `ARCHITECTURE.md`.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod config;
mod error;
mod finder;
mod local;
mod peer;
mod pipeline;
mod progress;
mod report;
mod rpc;
mod selection;
mod snapshot;
mod source;
#[cfg(test)]
mod test_server;

pub use config::{Cluster, Config};
pub use error::Error;
pub use finder::Finder;
pub use progress::{Event, Phase, Progress};
pub use report::{
    Agreement, ArchiveDownload, CandidateEntry, ClusterSummary, Decision, Discovery,
    DownloadStatus, DownloadSummary, LocalSummary, Outcome, Report, Skipped, TestResult,
    TestedPeer, Timing,
};
pub use selection::{InvalidExclusion, PeerExclusion, RpcSource, SnapshotExclusion};
pub use snapshot::{
    ArchiveFormat, ArchiveNameError, FullSnapshotArchive, IncrementalSnapshotArchive,
    InvalidSnapshotHash, Slot, SnapshotHash,
};
