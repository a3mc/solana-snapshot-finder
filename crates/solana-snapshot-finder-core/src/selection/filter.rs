//! `Filters`: candidate rejection and incremental pruning.

use std::time::Duration;

use super::candidate::Candidate;
use super::exclusion::{PeerExclusion, SnapshotExclusion};
use crate::snapshot::{FullSnapshotArchive, IncrementalSnapshotArchive, Slot, SnapshotHash};

/// Accepted snapshot slots.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlotTarget {
    /// `--max-behind`: at most this many slots behind the tip.
    MaxBehind(u64),
    /// `--slot`: exactly this slot.
    Exact(Slot),
}

impl SlotTarget {
    /// Whether a snapshot at `slot` meets the target, with `tip` the cluster tip.
    pub fn check(self, tip: Slot, slot: Slot) -> Result<(), SkipReason> {
        match self {
            Self::Exact(target) if slot != target => Err(SkipReason::SlotMismatch),
            Self::MaxBehind(max) if tip.slots_after(slot) > max => Err(SkipReason::TooFarBehind),
            Self::Exact(_) | Self::MaxBehind(_) => Ok(()),
        }
    }
}

/// First rule that rejected a candidate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkipReason {
    Excluded,
    SlotMismatch,
    TooFarBehind,
    ProbeLatency,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Filters {
    target: SlotTarget,
    max_latency: Option<Duration>,
    excluded_peers: Vec<PeerExclusion>,
    excluded_snapshots: Vec<SnapshotExclusion>,
}

impl Filters {
    pub const fn new(
        target: SlotTarget,
        max_latency: Option<Duration>,
        excluded_peers: Vec<PeerExclusion>,
        excluded_snapshots: Vec<SnapshotExclusion>,
    ) -> Self {
        Self {
            target,
            max_latency,
            excluded_peers,
            excluded_snapshots,
        }
    }

    /// Rules in order: peer and full archive exclusions, incremental pruning,
    /// slot target, probe latency.
    pub fn apply(&self, tip: Slot, candidate: Candidate) -> Result<Candidate, SkipReason> {
        let full = candidate.full();
        let excluded_full = self.is_excluded_snapshot(full.slot(), full.hash());
        if excluded_full
            || self
                .excluded_peers
                .iter()
                .any(|e| e.matches(candidate.node()))
        {
            return Err(SkipReason::Excluded);
        }
        let candidate = self.prune_incremental(candidate);
        self.target.check(tip, candidate.snapshot_slot())?;
        if self
            .max_latency
            .is_some_and(|max| candidate.probe_latency() > max)
        {
            return Err(SkipReason::ProbeLatency);
        }
        Ok(candidate)
    }

    fn is_excluded_snapshot(&self, slot: Slot, hash: SnapshotHash) -> bool {
        self.excluded_snapshots
            .iter()
            .any(|e| e.matches(slot, hash))
    }

    /// Drops the incremental archive when `accepts_incremental` rejects it.
    fn prune_incremental(&self, candidate: Candidate) -> Candidate {
        match candidate.incremental() {
            Some(incremental) if !self.accepts_incremental(candidate.full(), incremental) => {
                candidate.without_incremental()
            }
            _ => candidate,
        }
    }

    /// False when excluded, when not at the `--slot` target, or when its
    /// base slot is not the full archive's slot (Agave
    /// `runtime/src/snapshot_utils.rs`, `check_are_snapshots_compatible`).
    pub fn accepts_incremental(
        &self,
        full: &FullSnapshotArchive,
        incremental: &IncrementalSnapshotArchive,
    ) -> bool {
        let off_target =
            matches!(self.target, SlotTarget::Exact(slot) if incremental.slot() != slot);
        !(off_target
            || incremental.base_slot() != full.slot()
            || self.is_excluded_snapshot(incremental.slot(), incremental.hash()))
    }

    /// `--slot`, else `--max-behind`.
    pub const fn target(&self) -> SlotTarget {
        self.target
    }

    /// `--slot`.
    pub const fn exact_slot(&self) -> Option<Slot> {
        match self.target {
            SlotTarget::Exact(slot) => Some(slot),
            SlotTarget::MaxBehind(_) => None,
        }
    }

    /// False when `--slot` is the full archive's slot.
    pub fn wants_incremental(&self, full: &FullSnapshotArchive) -> bool {
        self.target != SlotTarget::Exact(full.slot())
    }
}

#[cfg(test)]
mod tests {
    use super::super::candidate::fixture::*;
    use super::*;

    const TIP: Slot = Slot::new(10_000);

    fn filters() -> Filters {
        Filters::new(
            SlotTarget::MaxBehind(1300),
            Some(Duration::from_millis(100)),
            Vec::new(),
            Vec::new(),
        )
    }

    fn with_incremental() -> Candidate {
        candidate(
            "a",
            &full(8000, &hash(1)),
            Some(&incremental(8000, 9500, &hash(2))),
        )
    }

    #[test]
    fn keeps_matching_incremental() {
        let kept = filters().apply(TIP, with_incremental()).unwrap();
        assert_eq!(kept, with_incremental());
    }

    #[test]
    fn drops_incremental_on_base_slot_mismatch() {
        let mismatched = candidate(
            "a",
            &full(8000, &hash(1)),
            Some(&incremental(7000, 9500, &hash(2))),
        );
        assert_eq!(
            filters().apply(TIP, mismatched),
            Err(SkipReason::TooFarBehind)
        );
    }

    #[test]
    fn excluded_incremental_is_dropped_full_kept() {
        let filters = Filters {
            target: SlotTarget::MaxBehind(5000),
            excluded_snapshots: vec![SnapshotExclusion::Slot(Slot::new(9500))],
            ..filters()
        };
        let kept = filters.apply(TIP, with_incremental()).unwrap();
        assert!(kept.incremental().is_none());
    }

    #[test]
    fn excluded_full_rejects_candidate() {
        let filters = Filters {
            excluded_snapshots: vec![SnapshotExclusion::Hash(SnapshotHash::new([1; 32]))],
            ..filters()
        };
        assert_eq!(
            filters.apply(TIP, with_incremental()),
            Err(SkipReason::Excluded)
        );
    }

    #[test]
    fn excluded_peer_rejects_candidate() {
        let filters = Filters {
            excluded_peers: vec![PeerExclusion::Identity("a".to_owned())],
            ..filters()
        };
        assert_eq!(
            filters.apply(TIP, with_incremental()),
            Err(SkipReason::Excluded)
        );
    }

    #[test]
    fn exact_slot_accepts_full_or_incremental_at_target() {
        let at_incremental = Filters {
            target: SlotTarget::Exact(Slot::new(9500)),
            ..filters()
        };
        let kept = at_incremental.apply(TIP, with_incremental()).unwrap();
        assert!(kept.incremental().is_some());

        let at_full = Filters {
            target: SlotTarget::Exact(Slot::new(8000)),
            ..filters()
        };
        let kept = at_full.apply(TIP, with_incremental()).unwrap();
        assert!(kept.incremental().is_none());

        let elsewhere = Filters {
            target: SlotTarget::Exact(Slot::new(9000)),
            ..filters()
        };
        assert_eq!(
            elsewhere.apply(TIP, with_incremental()),
            Err(SkipReason::SlotMismatch)
        );
    }

    #[test]
    fn max_behind_is_inclusive() {
        let at_limit = candidate("a", &full(8700, &hash(1)), None);
        assert!(filters().apply(TIP, at_limit).is_ok());
        let past_limit = candidate("a", &full(8699, &hash(1)), None);
        assert_eq!(
            filters().apply(TIP, past_limit),
            Err(SkipReason::TooFarBehind)
        );
    }

    #[test]
    fn slot_target_check() {
        // A snapshot above the tip is 0 slots behind.
        let max = SlotTarget::MaxBehind(1300);
        assert_eq!(max.check(TIP, Slot::new(10_100)), Ok(()));
        let exact = SlotTarget::Exact(Slot::new(9000));
        assert_eq!(exact.check(TIP, Slot::new(9000)), Ok(()));
        assert_eq!(
            exact.check(TIP, Slot::new(9001)),
            Err(SkipReason::SlotMismatch)
        );
    }

    #[test]
    fn rejects_slow_probe() {
        let filters = Filters {
            max_latency: Some(Duration::from_millis(19)),
            ..filters()
        };
        assert_eq!(
            filters.apply(TIP, with_incremental()),
            Err(SkipReason::ProbeLatency)
        );
    }
}
