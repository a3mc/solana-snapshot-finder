//! Select: filters, candidate order, speed test one peer at a time, score
//! (`docs/CLI.md`, Selection).

use std::num::{NonZeroU64, NonZeroUsize};
use std::time::Duration;

use crate::local::LocalArchives;
use crate::progress::{Event, Phase, Progress};
use crate::report::{Decision, Discovery, SkipCause, TestResult, TestedPeer};
use crate::selection::{
    ArchiveKind, Candidate, Filters, SelectionKey, SlotTime, score, sort_for_speed_test,
    within_serving_limit,
};
use crate::snapshot::Slot;
use crate::source::{PeerClient, PeerError};

/// Speed-test settings from `Config`.
#[derive(Debug, Clone, Copy)]
pub struct SpeedSettings {
    /// `--speed-test-peers`.
    pub peers: NonZeroUsize,
    /// `--speed-test-secs`.
    pub duration: Duration,
    /// `--min-speed`.
    pub min_speed_bps: u64,
    /// `--max-rate`: caps the throughput used by the serving limit and the score.
    pub max_rate_bps: Option<NonZeroU64>,
}

/// Inputs of the speed test shared by every peer.
#[derive(Debug, Clone, Copy)]
pub struct SpeedContext<'a> {
    pub tip: Slot,
    pub local: &'a LocalArchives,
    /// `None` when the cluster returned no performance samples: no peer gets
    /// a score; every peer is ordered by slots behind.
    pub slot_time: Option<SlotTime>,
    pub settings: SpeedSettings,
}

/// Usable candidates in candidate order; records skips and the usable count.
pub fn filter(
    candidates: Vec<Candidate>,
    tip: Slot,
    filters: &Filters,
    local: &LocalArchives,
    discovery: &mut Discovery,
) -> Vec<Candidate> {
    let mut usable: Vec<Candidate> = candidates
        .into_iter()
        .filter_map(|c| {
            let (node, slot) = (c.node().clone(), c.snapshot_slot());
            let cause = match filters.apply(tip, c) {
                Err(reason) => SkipCause::Filter(reason),
                Ok(c) if local.is_newer(c.full(), filters.exact_slot()) => SkipCause::LocalNewer,
                Ok(c) => return Some(c),
            };
            tracing::debug!(identity = node.identity(), addr = %node.rpc_addr(), %slot, behind = tip.slots_after(slot), ?cause, "candidate skipped");
            discovery.skip(cause);
            None
        })
        .collect();
    sort_for_speed_test(tip, &mut usable);
    discovery.set_usable(usable.len() as u64);
    usable
}

/// Archive a candidate would transfer: the incremental when the highest
/// local full archive is the candidate's, else the full archive. Candidates
/// with nothing to transfer were removed by `filter`.
pub fn transfer(candidate: &Candidate, local: &LocalArchives) -> (ArchiveKind, String) {
    let full = candidate.full();
    match candidate.incremental() {
        Some(incremental) if local.same_full(full).is_some() => {
            (ArchiveKind::Incremental, incremental.to_string())
        }
        _ => (ArchiveKind::Full, full.to_string()),
    }
}

/// Tests the first `settings.peers` candidates. Returns the decision with
/// every tested peer `Scored` or failed, and the indices of scored
/// candidates, best first.
pub async fn speed_test<P: PeerClient + Sync>(
    client: &P,
    candidates: &[Candidate],
    context: SpeedContext<'_>,
    progress: &impl Progress,
) -> (Decision, Vec<usize>) {
    let tested_count = candidates.len().min(context.settings.peers.get());
    progress.event(Event::PhaseStarted(Phase::SpeedTest));
    let mut tested = Vec::with_capacity(tested_count);
    let mut scored = Vec::new();
    for (index, candidate) in candidates.iter().take(tested_count).enumerate() {
        let rank = index as u64 + 1;
        let (peer, key) = test_one(client, candidate, rank, context).await;
        tested.push(peer);
        if let Some(key) = key {
            scored.push((key, index));
        }
        progress.event(Event::ItemsDone {
            done: rank,
            total: tested_count as u64,
        });
    }
    progress.event(Event::PhaseFinished(Phase::SpeedTest));
    scored.sort_by_key(|&(key, _)| key);
    (
        Decision::new(tested),
        scored.into_iter().map(|(_, index)| index).collect(),
    )
}

async fn test_one<P: PeerClient + Sync>(
    client: &P,
    candidate: &Candidate,
    rank: u64,
    context: SpeedContext<'_>,
) -> (TestedPeer, Option<SelectionKey>) {
    let SpeedContext {
        tip,
        local,
        slot_time,
        settings,
    } = context;
    let slots_behind = candidate.slots_behind(tip);
    let (kind, name) = transfer(candidate, local);
    let test = match client
        .speed_test(candidate.node().rpc_addr(), &name, settings.duration)
        .await
    {
        Ok(test) => test,
        Err(err) => {
            tracing::debug!(identity = candidate.node().identity(), addr = %candidate.node().rpc_addr(), archive = name, error = &err as &dyn std::error::Error, "speed test failed");
            let result = match err {
                PeerError::NotFound | PeerError::HttpStatus(404) => TestResult::SnapshotChanged,
                _ => TestResult::Unreachable,
            };
            return (TestedPeer::new(rank, None, None, None, result), None);
        }
    };
    let throughput = test.throughput_bps();
    let bytes = test.content_length();
    let download_bps = settings
        .max_rate_bps
        .map_or(throughput, |cap| throughput.min(cap.get()));
    if throughput < settings.min_speed_bps || !within_serving_limit(kind, bytes, download_bps) {
        tracing::debug!(identity = candidate.node().identity(), addr = %candidate.node().rpc_addr(), archive = name, throughput, "too slow");
        let peer = TestedPeer::new(
            rank,
            Some(throughput),
            Some(bytes),
            None,
            TestResult::TooSlow,
        );
        return (peer, None);
    }
    let score = slot_time.and_then(|t| score(slots_behind, bytes, download_bps, t));
    let peer = TestedPeer::new(
        rank,
        Some(throughput),
        Some(bytes),
        score,
        TestResult::Scored,
    );
    let key = SelectionKey::new(score, slots_behind, candidate.probe_latency());
    (peer, Some(key))
}

#[cfg(test)]
mod tests {
    use super::super::fake_peer::{Fail, FakePeers, Peer};
    use super::*;
    use crate::selection::SlotTarget;
    use crate::selection::fixture::{self, candidate, full, hash, incremental};
    use crate::source::SpeedTest;

    const TIP: Slot = Slot::new(10_000);
    const MIB: u64 = 1 << 20;

    fn settings(peers: usize) -> SpeedSettings {
        SpeedSettings {
            peers: NonZeroUsize::new(peers).unwrap(),
            duration: Duration::from_secs(1),
            min_speed_bps: 10 * MIB,
            max_rate_bps: None,
        }
    }

    fn slot_time_400ms() -> Option<SlotTime> {
        SlotTime::from_samples([(150, 60)])
    }

    fn at_slot(identity: &str, addr: &str, slot: u64) -> Candidate {
        fixture::at(identity, addr, &full(slot, &hash(1)), None)
    }

    fn speed(bps: u64, bytes: u64) -> Peer {
        Peer {
            speed: Ok(SpeedTest::new(bps, bytes)),
            ..Peer::failing(Fail::Refused)
        }
    }

    #[test]
    fn filter_counts_skips_and_orders() {
        let filters = Filters::new(SlotTarget::MaxBehind(1000), None, Vec::new(), Vec::new());
        let mut discovery = Discovery::new(3);
        let usable = filter(
            vec![
                at_slot("old", "192.0.2.1:8899", 8000),
                at_slot("b", "192.0.2.2:8899", 9500),
                at_slot("a", "192.0.2.3:8899", 9800),
            ],
            TIP,
            &filters,
            &LocalArchives::default(),
            &mut discovery,
        );
        let identities: Vec<_> = usable.iter().map(|c| c.node().identity()).collect();
        assert_eq!(identities, ["a", "b"]);
        let json = serde_json::to_value(&discovery).unwrap();
        assert_eq!(json["nodes_usable"], 2);
        assert_eq!(json["skipped"]["too_far_behind"], 1);
    }

    #[test]
    fn transfer_depends_on_local_archives() {
        let served = candidate(
            "a",
            &full(100, &hash(1)),
            Some(&incremental(100, 150, &hash(2))),
        );
        let none = LocalArchives::default();
        assert_eq!(
            transfer(&served, &none),
            (ArchiveKind::Full, full(100, &hash(1)))
        );
        let same_full = LocalArchives::new(Some(full(100, &hash(1)).parse().unwrap()), None);
        assert_eq!(
            transfer(&served, &same_full),
            (ArchiveKind::Incremental, incremental(100, 150, &hash(2)))
        );
    }

    #[tokio::test(flavor = "current_thread")]
    async fn scores_passing_peers_and_records_failures() {
        let peers = FakePeers::new([
            // 100 slots behind, 1 GiB at 100 MiB/s: 10.24 s, 26 slots.
            ("192.0.2.1:8899", speed(100 * MIB, 1024 * MIB)),
            // 50 slots behind, 1 GiB at 20 MiB/s: 51.2 s, 128 slots.
            ("192.0.2.2:8899", speed(20 * MIB, 1024 * MIB)),
            ("192.0.2.3:8899", speed(5 * MIB, 1024 * MIB)),
            ("192.0.2.4:8899", Peer::failing(Fail::Status(404))),
            ("192.0.2.5:8899", Peer::failing(Fail::Timeout)),
            // Over the 12000 s full archive limit.
            ("192.0.2.6:8899", speed(10 * MIB, 120_010 * MIB)),
            ("192.0.2.7:8899", speed(100 * MIB, MIB)),
        ]);
        let candidates = [
            at_slot("a", "192.0.2.2:8899", 9950),
            at_slot("b", "192.0.2.1:8899", 9900),
            at_slot("c", "192.0.2.3:8899", 9900),
            at_slot("d", "192.0.2.4:8899", 9900),
            at_slot("e", "192.0.2.5:8899", 9900),
            at_slot("f", "192.0.2.6:8899", 9900),
            at_slot("g", "192.0.2.7:8899", 9000),
        ];
        let local = LocalArchives::default();
        let context = SpeedContext {
            tip: TIP,
            local: &local,
            slot_time: slot_time_400ms(),
            settings: settings(6),
        };
        let (decision, order) = speed_test(&peers, &candidates, context, &()).await;

        let results: Vec<_> = decision.tested().iter().map(TestedPeer::result).collect();
        assert_eq!(
            results,
            [
                TestResult::Scored,
                TestResult::Scored,
                TestResult::TooSlow,
                TestResult::SnapshotChanged,
                TestResult::Unreachable,
                TestResult::TooSlow,
            ]
        );
        assert_eq!(
            decision.tested()[0].score_slots_behind_at_finish(),
            Some(178)
        );
        assert_eq!(
            decision.tested()[1].score_slots_behind_at_finish(),
            Some(126)
        );
        assert_eq!(order, [1, 0]);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn without_slot_time_peers_are_ordered_by_slots_behind() {
        let peers = FakePeers::new([
            ("192.0.2.1:8899", speed(500 * MIB, MIB)),
            ("192.0.2.2:8899", speed(100 * MIB, MIB)),
        ]);
        let candidates = [
            at_slot("a", "192.0.2.1:8899", 150),
            at_slot("b", "192.0.2.2:8899", 9990),
        ];
        let local = LocalArchives::default();
        let context = SpeedContext {
            tip: TIP,
            local: &local,
            slot_time: None,
            settings: settings(15),
        };
        let (_, order) = speed_test(&peers, &candidates, context, &()).await;
        assert_eq!(order, [1, 0]);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn max_rate_caps_score_and_serving_limit() {
        // 1 GiB at 100 MiB/s measured, capped to 20 MiB/s: 51.2 s, 128 slots.
        let peers = FakePeers::new([
            ("192.0.2.1:8899", speed(100 * MIB, 1024 * MIB)),
            // 3 GiB at a 256 KiB/s cap: over 12000 s.
            ("192.0.2.2:8899", speed(100 * MIB, 3072 * MIB)),
        ]);
        let candidates = [
            at_slot("a", "192.0.2.1:8899", 9900),
            at_slot("b", "192.0.2.2:8899", 9900),
        ];
        let local = LocalArchives::default();
        let mut capped = settings(15);
        capped.max_rate_bps = NonZeroU64::new(20 * MIB);
        let context = SpeedContext {
            tip: TIP,
            local: &local,
            slot_time: slot_time_400ms(),
            settings: capped,
        };
        let (decision, _) = speed_test(&peers, &candidates[..1], context, &()).await;
        assert_eq!(
            decision.tested()[0].score_slots_behind_at_finish(),
            Some(228)
        );
        capped.max_rate_bps = NonZeroU64::new(256 * 1024);
        let context = SpeedContext {
            settings: capped,
            ..context
        };
        let (decision, _) = speed_test(&peers, &candidates[1..], context, &()).await;
        assert_eq!(decision.tested()[0].result(), TestResult::TooSlow);
        assert_eq!(decision.tested()[0].throughput_bps(), Some(100 * MIB));
    }
}
