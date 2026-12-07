//! `Discovery`: node counts of the discover phase, and skip counts per reason.

use crate::selection::SkipReason;
use crate::source::PeerError;

/// Why a gossip node is not a candidate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkipCause {
    NoRpcPort,
    ShredVersion,
    DuplicateAddr,
    Timeout,
    Unreachable,
    NoSnapshot,
    HttpStatus,
    InvalidResponse,
    Filter(SkipReason),
    /// Agave would load the local snapshot instead (`docs/CLI.md`, Selection).
    LocalNewer,
}

impl SkipCause {
    /// Probe failure bucket (`docs/OUTPUT.md`).
    pub const fn from_probe_error(err: &PeerError) -> Self {
        match err {
            PeerError::Timeout => Self::Timeout,
            PeerError::NotFound => Self::NoSnapshot,
            PeerError::HttpStatus(_) => Self::HttpStatus,
            PeerError::InvalidLocation(_) | PeerError::NotAnArchive => Self::InvalidResponse,
            PeerError::Transport(_)
            | PeerError::Truncated { .. }
            | PeerError::NoContentLength
            | PeerError::TooSlow
            | PeerError::Io(_) => Self::Unreachable,
        }
    }
}

/// Nodes skipped, per reason.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize)]
pub struct Skipped {
    no_rpc_port: u64,
    shred_version: u64,
    duplicate_addr: u64,
    timeout: u64,
    unreachable: u64,
    no_snapshot: u64,
    http_status: u64,
    invalid_response: u64,
    excluded: u64,
    slot_mismatch: u64,
    too_far_behind: u64,
    probe_latency: u64,
    local_newer: u64,
}

impl Skipped {
    pub(crate) const fn record(&mut self, cause: SkipCause) {
        let count = match cause {
            SkipCause::NoRpcPort => &mut self.no_rpc_port,
            SkipCause::ShredVersion => &mut self.shred_version,
            SkipCause::DuplicateAddr => &mut self.duplicate_addr,
            SkipCause::Timeout => &mut self.timeout,
            SkipCause::Unreachable => &mut self.unreachable,
            SkipCause::NoSnapshot => &mut self.no_snapshot,
            SkipCause::HttpStatus => &mut self.http_status,
            SkipCause::InvalidResponse => &mut self.invalid_response,
            SkipCause::Filter(SkipReason::Excluded) => &mut self.excluded,
            SkipCause::Filter(SkipReason::SlotMismatch) => &mut self.slot_mismatch,
            SkipCause::Filter(SkipReason::TooFarBehind) => &mut self.too_far_behind,
            SkipCause::Filter(SkipReason::ProbeLatency) => &mut self.probe_latency,
            SkipCause::LocalNewer => &mut self.local_newer,
        };
        *count = count.saturating_add(1);
    }

    /// Count per reason, by JSON name, in report order.
    pub const fn counts(&self) -> [(&'static str, u64); 13] {
        [
            ("no_rpc_port", self.no_rpc_port),
            ("shred_version", self.shred_version),
            ("duplicate_addr", self.duplicate_addr),
            ("timeout", self.timeout),
            ("unreachable", self.unreachable),
            ("no_snapshot", self.no_snapshot),
            ("http_status", self.http_status),
            ("invalid_response", self.invalid_response),
            ("excluded", self.excluded),
            ("slot_mismatch", self.slot_mismatch),
            ("too_far_behind", self.too_far_behind),
            ("probe_latency", self.probe_latency),
            ("local_newer", self.local_newer),
        ]
    }
}

/// Node counts of the discover phase.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize)]
pub struct Discovery {
    nodes_in_gossip: u64,
    nodes_probed: u64,
    nodes_probed_private_rpc: u64,
    nodes_usable: u64,
    skipped: Skipped,
}

impl Discovery {
    pub(crate) fn new(nodes_in_gossip: u64) -> Self {
        Self {
            nodes_in_gossip,
            ..Self::default()
        }
    }

    pub(crate) const fn set_probed(&mut self, probed: u64, private_rpc: u64) {
        self.nodes_probed = probed;
        self.nodes_probed_private_rpc = private_rpc;
    }

    pub(crate) const fn set_usable(&mut self, usable: u64) {
        self.nodes_usable = usable;
    }

    pub(crate) const fn skip(&mut self, cause: SkipCause) {
        self.skipped.record(cause);
    }

    /// Nodes listed by `getClusterNodes`.
    pub const fn nodes_in_gossip(&self) -> u64 {
        self.nodes_in_gossip
    }

    /// Addresses probed.
    pub const fn nodes_probed(&self) -> u64 {
        self.nodes_probed
    }

    /// Addresses probed on `--private-rpc-port`.
    pub const fn nodes_probed_private_rpc(&self) -> u64 {
        self.nodes_probed_private_rpc
    }

    /// Candidates after filters.
    pub const fn nodes_usable(&self) -> u64 {
        self.nodes_usable
    }

    /// Skip counts per reason.
    pub const fn skipped(&self) -> &Skipped {
        &self.skipped
    }
}

/// `gossip=N probed=N usable=N`, then each non-zero skip count by its JSON name.
impl std::fmt::Display for Discovery {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "gossip={} probed={} usable={}",
            self.nodes_in_gossip, self.nodes_probed, self.nodes_usable
        )?;
        for (reason, count) in self.skipped.counts() {
            if count > 0 {
                write!(f, " {reason}={count}")?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_lists_non_zero_skips_in_report_order() {
        let mut discovery = Discovery::new(10);
        discovery.set_probed(8, 2);
        discovery.skip(SkipCause::Filter(SkipReason::Excluded));
        discovery.skip(SkipCause::NoSnapshot);
        discovery.skip(SkipCause::NoSnapshot);
        assert_eq!(
            discovery.to_string(),
            "gossip=10 probed=8 usable=0 no_snapshot=2 excluded=1"
        );
    }
}
