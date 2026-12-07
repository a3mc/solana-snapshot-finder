//! `SlotTime`: measured slot duration.

use std::num::NonZeroU64;

/// Slot duration as total sample seconds over total slots, from
/// `getRecentPerformanceSamples` (`samplePeriodSecs`, `numSlots`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SlotTime {
    slots: NonZeroU64,
    secs: NonZeroU64,
}

impl SlotTime {
    /// Sums `(num_slots, sample_period_secs)` pairs. `None` when either total is 0.
    pub fn from_samples(samples: impl IntoIterator<Item = (u64, u64)>) -> Option<Self> {
        let (slots, secs) = samples.into_iter().fold((0u64, 0u64), |(s, t), (n, p)| {
            (s.saturating_add(n), t.saturating_add(p))
        });
        Some(Self {
            slots: NonZeroU64::new(slots)?,
            secs: NonZeroU64::new(secs)?,
        })
    }

    pub const fn slots(self) -> NonZeroU64 {
        self.slots
    }

    pub const fn secs(self) -> NonZeroU64 {
        self.secs
    }

    /// Milliseconds per slot, rounded down.
    pub const fn millis(self) -> u64 {
        self.secs.get().saturating_mul(1000) / self.slots.get()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sums_samples() {
        let time = SlotTime::from_samples([(150, 60), (148, 60)]).unwrap();
        assert_eq!(time.slots().get(), 298);
        assert_eq!(time.secs().get(), 120);
        assert_eq!(time.millis(), 402);
    }

    #[test]
    fn rejects_zero_totals() {
        assert_eq!(SlotTime::from_samples([]), None);
        assert_eq!(SlotTime::from_samples([(0, 60)]), None);
        assert_eq!(SlotTime::from_samples([(150, 0)]), None);
    }
}
