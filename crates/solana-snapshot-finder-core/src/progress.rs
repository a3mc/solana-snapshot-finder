//! `Progress`: events emitted by `Finder::run` while it works.
//!
//! Depends on no other module.

/// A step of the run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Phase {
    /// Probing every node for its snapshot redirects.
    Discover,
    /// Speed test of the candidates, one at a time.
    SpeedTest,
    /// Download of the full archive.
    DownloadFull,
    /// Download of the incremental archive.
    DownloadIncremental,
}

/// A progress event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Event {
    /// The phase began.
    PhaseStarted(Phase),
    /// `done` of `total` items of the current phase are finished.
    ItemsDone {
        /// Finished items.
        done: u64,
        /// All items of the phase.
        total: u64,
    },
    /// `done` bytes of the current download are received.
    BytesDone {
        /// Received bytes.
        done: u64,
        /// `Content-Length`.
        total: u64,
    },
    /// The phase ended.
    PhaseFinished(Phase),
}

/// Receives progress events. Called from the task running `Finder::run`.
pub trait Progress: Send + Sync {
    /// Handles one event.
    fn event(&self, event: Event);
}

/// Ignores every event.
impl Progress for () {
    fn event(&self, _event: Event) {}
}
