//! Selection score and the order of speed-tested peers.

use std::cmp::Ordering;
use std::time::Duration;

use super::slot_time::SlotTime;

/// Slots behind the tip when the download finishes:
/// `slots_behind + ceil(bytes / throughput_bps / slot_secs)`.
///
/// `None` when `throughput_bps` is 0.
pub fn score(
    slots_behind: u64,
    bytes: u64,
    throughput_bps: u64,
    slot_time: SlotTime,
) -> Option<u64> {
    let numerator = u128::from(bytes) * u128::from(slot_time.slots().get());
    let denominator = u128::from(throughput_bps) * u128::from(slot_time.secs().get());
    if denominator == 0 {
        return None;
    }
    let download_slots = u64::try_from(numerator.div_ceil(denominator)).unwrap_or(u64::MAX);
    Some(slots_behind.saturating_add(download_slots))
}

/// Order of speed-tested peers: scored by score, then unscored by slots
/// behind; ties by probe latency.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SelectionKey {
    score: Option<u64>,
    slots_behind: u64,
    probe_latency: Duration,
}

impl SelectionKey {
    pub const fn new(score: Option<u64>, slots_behind: u64, probe_latency: Duration) -> Self {
        Self {
            score,
            slots_behind,
            probe_latency,
        }
    }

    fn rank(self) -> (bool, u64, Duration) {
        (
            self.score.is_none(),
            self.score.unwrap_or(self.slots_behind),
            self.probe_latency,
        )
    }
}

impl Ord for SelectionKey {
    fn cmp(&self, other: &Self) -> Ordering {
        self.rank().cmp(&other.rank())
    }
}

impl PartialOrd for SelectionKey {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GIB: u64 = 1 << 30;

    fn slot_time_400ms() -> SlotTime {
        SlotTime::from_samples([(150, 60)]).unwrap()
    }

    #[test]
    fn adds_download_slots_rounded_up() {
        // 2 GiB at 412 MB/s: 5.21 s, 13.03 slots of 400 ms, rounded up to 14.
        let score = score(817, 2 * GIB, 412_000_000, slot_time_400ms());
        assert_eq!(score, Some(831));
    }

    #[test]
    fn rounds_up_only_partial_slots() {
        // 60 MB at 60 MB/s: 2.5 slots of 400 ms, rounded to 3. 120 MB: 5 slots.
        assert_eq!(score(0, 60_000_000, 60_000_000, slot_time_400ms()), Some(3));
        assert_eq!(
            score(0, 120_000_000, 60_000_000, slot_time_400ms()),
            Some(5)
        );
    }

    #[test]
    fn zero_throughput_has_no_score() {
        assert_eq!(score(10, GIB, 0, slot_time_400ms()), None);
    }

    #[test]
    fn saturates_instead_of_overflowing() {
        assert_eq!(
            score(u64::MAX, u64::MAX, 1, slot_time_400ms()),
            Some(u64::MAX)
        );
    }

    #[test]
    fn orders_scored_before_unscored() {
        let ms = Duration::from_millis;
        let mut keys = [
            SelectionKey::new(None, 5, ms(10)),
            SelectionKey::new(Some(900), 800, ms(30)),
            SelectionKey::new(Some(900), 850, ms(20)),
            SelectionKey::new(None, 3, ms(40)),
            SelectionKey::new(Some(850), 840, ms(50)),
        ];
        keys.sort();
        let order: Vec<_> = keys.iter().map(|k| (k.score, k.probe_latency)).collect();
        assert_eq!(
            order,
            [
                (Some(850), ms(50)),
                (Some(900), ms(20)),
                (Some(900), ms(30)),
                (None, ms(40)),
                (None, ms(10)),
            ]
        );
    }
}
