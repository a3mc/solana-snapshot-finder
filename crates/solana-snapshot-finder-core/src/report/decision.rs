//! `Decision`: speed-test results, the selected peer, and peer agreement.

/// Result of one speed-tested peer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum TestResult {
    /// Downloaded from this peer, or chosen under `--dry-run`.
    Selected,
    /// Scored, not used.
    Scored,
    /// Below `--min-speed` or over the serving limit.
    TooSlow,
    /// Speed test failed: timeout, connection, or HTTP status other than 404.
    Unreachable,
    /// The archive seen at probe time returned 404.
    SnapshotChanged,
    /// Download from this peer failed.
    DownloadFailed,
}

/// One speed-tested peer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub struct TestedPeer {
    rank: u64,
    throughput_bps: Option<u64>,
    bytes_to_download: Option<u64>,
    score_slots_behind_at_finish: Option<u64>,
    result: TestResult,
}

impl TestedPeer {
    pub(crate) const fn new(
        rank: u64,
        throughput_bps: Option<u64>,
        bytes_to_download: Option<u64>,
        score_slots_behind_at_finish: Option<u64>,
        result: TestResult,
    ) -> Self {
        Self {
            rank,
            throughput_bps,
            bytes_to_download,
            score_slots_behind_at_finish,
            result,
        }
    }

    /// `rank` of the candidate.
    pub const fn rank(&self) -> u64 {
        self.rank
    }

    /// Measured throughput; `None` when not measured.
    pub const fn throughput_bps(&self) -> Option<u64> {
        self.throughput_bps
    }

    /// Estimated slots behind the tip when the download finishes.
    pub const fn score_slots_behind_at_finish(&self) -> Option<u64> {
        self.score_slots_behind_at_finish
    }

    /// Result of the test, updated by the download.
    pub const fn result(&self) -> TestResult {
        self.result
    }
}

/// Peers serving the selected full archive.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub struct Agreement {
    peers_same_snapshot: u64,
    required: u64,
}

impl Agreement {
    pub(crate) const fn new(peers_same_snapshot: u64, required: u64) -> Self {
        Self {
            peers_same_snapshot,
            required,
        }
    }

    /// Candidates serving the selected full archive's slot and hash.
    pub const fn peers_same_snapshot(&self) -> u64 {
        self.peers_same_snapshot
    }

    /// `--min-agreement`.
    pub const fn required(&self) -> u64 {
        self.required
    }

    /// `peers_same_snapshot >= required`.
    pub const fn is_met(&self) -> bool {
        self.peers_same_snapshot >= self.required
    }
}

/// Speed-test results and the selection.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize)]
pub struct Decision {
    selected_rank: Option<u64>,
    tested: Vec<TestedPeer>,
    agreement: Option<Agreement>,
}

impl Decision {
    pub(crate) const fn new(tested: Vec<TestedPeer>) -> Self {
        Self {
            selected_rank: None,
            tested,
            agreement: None,
        }
    }

    /// Sets the result of the tested peer at `rank`.
    pub(crate) fn set_result(&mut self, rank: u64, result: TestResult) {
        if let Some(peer) = self.tested.iter_mut().find(|p| p.rank == rank) {
            peer.result = result;
        }
    }

    pub(crate) const fn select(&mut self, rank: u64, agreement: Agreement) {
        self.selected_rank = Some(rank);
        self.agreement = Some(agreement);
    }

    pub(crate) const fn set_agreement(&mut self, agreement: Agreement) {
        self.agreement = Some(agreement);
    }

    /// `rank` of the peer the archives came from.
    pub const fn selected_rank(&self) -> Option<u64> {
        self.selected_rank
    }

    /// Speed-tested peers in candidate order.
    pub fn tested(&self) -> &[TestedPeer] {
        &self.tested
    }

    /// Agreement of the selected peer, or of the last peer checked.
    pub const fn agreement(&self) -> Option<Agreement> {
        self.agreement
    }
}
