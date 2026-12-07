//! Traits through which `pipeline` reaches the cluster and peers, with the
//! data they return. Implemented by `rpc` and `peer`.

mod cluster;
mod peer;

pub use cluster::{ClusterNode, ClusterSource, ClusterSourceError};
pub use peer::{PeerClient, PeerError, Probe, SpeedTest};
