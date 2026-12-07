//! `Timing`: phase durations of the last search attempt, and the run total.

use std::time::Duration;

/// Milliseconds per phase.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize)]
pub struct Timing {
    discover: u64,
    speed_test: u64,
    download: u64,
    total: u64,
}

fn millis(duration: Duration) -> u64 {
    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
}

impl Timing {
    pub(crate) fn new(
        discover: Duration,
        speed_test: Duration,
        download: Duration,
        total: Duration,
    ) -> Self {
        Self {
            discover: millis(discover),
            speed_test: millis(speed_test),
            download: millis(download),
            total: millis(total),
        }
    }

    /// Probing and filters.
    pub const fn discover(&self) -> u64 {
        self.discover
    }

    /// Speed tests of the last attempt.
    pub const fn speed_test(&self) -> u64 {
        self.speed_test
    }

    /// Whole run, all attempts.
    pub const fn total(&self) -> u64 {
        self.total
    }
}
