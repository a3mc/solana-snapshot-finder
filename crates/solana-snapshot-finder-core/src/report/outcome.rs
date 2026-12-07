//! `Outcome`: how a run ended.

/// How a run ended (`docs/OUTPUT.md`, Outcome).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum Outcome {
    /// The archives are in the snapshot directories.
    Downloaded,
    /// A peer was selected under `--dry-run`.
    Found,
    /// The local snapshot is at `--slot`, or within `--max-behind` of the
    /// tip. Nothing is searched or downloaded.
    LocalSnapshotFresh,
    /// No peer passed the filters, the speed test, and the serving limit.
    NoMatch,
    /// No scored peer reached `--min-agreement`.
    VerificationFailed,
    /// The full archive download failed from every scored peer that reached
    /// `--min-agreement`, under `--slot` at an incremental slot that
    /// incremental was not obtained after the full archive, or a local I/O
    /// error stopped it.
    DownloadFailed,
}
