//! Candidate order for speed testing.

use super::candidate::Candidate;
use crate::snapshot::Slot;

/// Fewest slots behind `tip`, then lowest probe latency, then identity.
pub fn sort_for_speed_test(tip: Slot, candidates: &mut [Candidate]) {
    candidates.sort_by(|a, b| {
        a.slots_behind(tip)
            .cmp(&b.slots_behind(tip))
            .then(a.probe_latency().cmp(&b.probe_latency()))
            .then_with(|| a.node().identity().cmp(b.node().identity()))
    });
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::super::candidate::fixture::*;
    use super::*;

    fn with_latency(identity: &str, slot: u64, latency_ms: u64) -> Candidate {
        let c = candidate(identity, &full(slot, &hash(1)), None);
        Candidate::new(
            c.node().clone(),
            c.full().clone(),
            None,
            Duration::from_millis(latency_ms),
        )
    }

    #[test]
    fn orders_by_slots_behind_then_latency_then_identity() {
        let mut candidates = [
            with_latency("d", 900, 5),
            with_latency("c", 1000, 30),
            with_latency("b", 1000, 10),
            with_latency("a", 1000, 10),
        ];
        sort_for_speed_test(Slot::new(1000), &mut candidates);
        let order: Vec<_> = candidates.iter().map(|c| c.node().identity()).collect();
        assert_eq!(order, ["a", "b", "c", "d"]);
    }
}
