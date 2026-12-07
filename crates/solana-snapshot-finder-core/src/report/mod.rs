//! `Report` and its parts (`docs/OUTPUT.md`), serialized with serde.
//!
//! Filled by `pipeline`; does not format for display. Depends on `selection`,
//! `snapshot`, `source`.

mod candidate_entry;
mod cluster_summary;
mod decision;
mod discovery;
mod download_summary;
mod local_summary;
mod outcome;
mod run_report;
mod timing;

pub use candidate_entry::CandidateEntry;
pub use cluster_summary::ClusterSummary;
pub use decision::{Agreement, Decision, TestResult, TestedPeer};
pub use discovery::{Discovery, SkipCause, Skipped};
pub use download_summary::{ArchiveDownload, DownloadStatus, DownloadSummary};
pub use local_summary::LocalSummary;
pub use outcome::Outcome;
pub use run_report::Report;
pub use run_report::ReportParts;
pub use timing::Timing;
