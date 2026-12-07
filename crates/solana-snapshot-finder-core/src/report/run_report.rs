//! `Report`: the result of `Finder::run` (`docs/OUTPUT.md`).

use super::{
    CandidateEntry, ClusterSummary, Decision, Discovery, DownloadSummary, LocalSummary, Outcome,
    Timing,
};

/// `schema_version` of `docs/OUTPUT.md`.
const SCHEMA_VERSION: u32 = 1;

/// Everything a run collected, whatever its outcome.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Report {
    schema_version: u32,
    tool_version: &'static str,
    outcome: Outcome,
    started_at_unix_ms: u64,
    dry_run: bool,
    cluster: ClusterSummary,
    local: LocalSummary,
    discovery: Discovery,
    candidates: Vec<CandidateEntry>,
    decision: Decision,
    download: Option<DownloadSummary>,
    timing_ms: Timing,
}

/// Parts of a `Report`, built by `pipeline`.
pub struct ReportParts {
    pub outcome: Outcome,
    pub started_at_unix_ms: u64,
    pub dry_run: bool,
    pub cluster: ClusterSummary,
    pub local: LocalSummary,
    pub discovery: Discovery,
    pub candidates: Vec<CandidateEntry>,
    pub decision: Decision,
    pub download: Option<DownloadSummary>,
    pub timing: Timing,
}

impl Report {
    pub(crate) fn new(parts: ReportParts) -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            tool_version: env!("CARGO_PKG_VERSION"),
            outcome: parts.outcome,
            started_at_unix_ms: parts.started_at_unix_ms,
            dry_run: parts.dry_run,
            cluster: parts.cluster,
            local: parts.local,
            discovery: parts.discovery,
            candidates: parts.candidates,
            decision: parts.decision,
            download: parts.download,
            timing_ms: parts.timing,
        }
    }

    /// JSON schema version (`docs/OUTPUT.md`).
    pub const fn schema_version(&self) -> u32 {
        self.schema_version
    }

    /// How the run ended.
    pub const fn outcome(&self) -> Outcome {
        self.outcome
    }

    /// Cluster RPC answers of the last attempt.
    pub const fn cluster(&self) -> &ClusterSummary {
        &self.cluster
    }

    /// Local archives at run start.
    pub const fn local(&self) -> &LocalSummary {
        &self.local
    }

    /// Node counts of the last attempt.
    pub const fn discovery(&self) -> &Discovery {
        &self.discovery
    }

    /// Usable peers in candidate order.
    pub fn candidates(&self) -> &[CandidateEntry] {
        &self.candidates
    }

    /// Speed test, selection, agreement.
    pub const fn decision(&self) -> &Decision {
        &self.decision
    }

    /// `None` under `--dry-run` and when no download was tried.
    pub const fn download(&self) -> Option<&DownloadSummary> {
        self.download.as_ref()
    }

    /// Phase durations.
    pub const fn timing_ms(&self) -> &Timing {
        &self.timing_ms
    }
}
