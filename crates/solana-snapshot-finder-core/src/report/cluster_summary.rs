//! `ClusterSummary`: the cluster RPC answers the run used.

use crate::snapshot::Slot;

/// Cluster state at the start of the last search attempt.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ClusterSummary {
    rpc_url: String,
    tip_slot: Slot,
    shred_version: Option<u16>,
    tip_queried_at_unix_ms: u64,
    slot_time_ms: Option<u64>,
}

impl ClusterSummary {
    pub(crate) const fn new(
        rpc_url: String,
        tip_slot: Slot,
        shred_version: Option<u16>,
        tip_queried_at_unix_ms: u64,
        slot_time_ms: Option<u64>,
    ) -> Self {
        Self {
            rpc_url,
            tip_slot,
            shred_version,
            tip_queried_at_unix_ms,
            slot_time_ms,
        }
    }

    /// `--rpc` URL that answered.
    pub fn rpc_url(&self) -> &str {
        &self.rpc_url
    }

    /// `getSlot`, commitment `finalized`.
    pub const fn tip_slot(&self) -> Slot {
        self.tip_slot
    }

    /// Shred version every probed node matched; `None` when the local
    /// snapshot ended the run and the `--rpc` node is not in its own
    /// `getClusterNodes`.
    pub const fn shred_version(&self) -> Option<u16> {
        self.shred_version
    }

    /// From `getRecentPerformanceSamples` of `rpc_url`, else of the first
    /// later `--rpc` URL where the call succeeds; `None` when the samples
    /// hold no slots or time, or the call failed on every URL.
    pub const fn slot_time_ms(&self) -> Option<u64> {
        self.slot_time_ms
    }
}
