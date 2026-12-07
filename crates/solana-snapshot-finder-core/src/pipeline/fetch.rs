//! Fetch: agreement check and downloads in score order (`docs/CLI.md`,
//! Download order). A failed full download, or a snapshot obtained not
//! above the local snapshot with the local full kept, moves to the next
//! scored peer. A snapshot obtained outside the slot target ends the run.

use std::num::NonZeroUsize;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

use super::incremental::fetch_incremental;
use crate::local::LocalArchives;
use crate::progress::{Event, Phase, Progress};
use crate::report::{
    Agreement, ArchiveDownload, Decision, DownloadStatus, DownloadSummary, Outcome, TestResult,
};
use crate::selection::{ArchiveKind, Candidate, Filters, SlotTarget, peers_serving};
use crate::snapshot::{IncrementalSnapshotArchive, Slot};
use crate::source::{PeerClient, PeerError};

/// Inputs of the fetch stage.
#[derive(Debug, Clone, Copy)]
pub struct FetchContext<'a> {
    /// Usable candidates in candidate order; rank is index + 1.
    pub candidates: &'a [Candidate],
    pub local: &'a LocalArchives,
    pub filters: &'a Filters,
    /// Tip the candidates were filtered against.
    pub tip: Slot,
    /// `--min-agreement`.
    pub min_agreement: NonZeroUsize,
    /// `--snapshot-dir`.
    pub full_dir: &'a Path,
    /// `--incremental-snapshot-dir`.
    pub incremental_dir: &'a Path,
    /// `--concurrency`, for incremental re-probes.
    pub concurrency: NonZeroUsize,
    /// `--dry-run`.
    pub dry_run: bool,
}

/// How the fetch ended; `download` is `None` without a download attempt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fetched {
    pub outcome: Outcome,
    pub download: Option<DownloadSummary>,
}

/// Tries the scored candidates at `order` (indices, best first). Ends after
/// the first snapshot obtained above the local snapshot, at the first local
/// I/O error (the next peer would write to the same disk), at a snapshot
/// outside the slot target, and at a snapshot not above the local one after
/// a full download.
pub async fn fetch<P>(
    client: &P,
    context: FetchContext<'_>,
    order: &[usize],
    decision: &mut Decision,
    progress: &impl Progress,
) -> Fetched
where
    P: PeerClient + Clone + Send + Sync + 'static,
{
    let candidates = context.candidates;
    let mut full_failed = false;
    // Last peer whose snapshot was not above the local snapshot.
    let mut rejected: Option<DownloadSummary> = None;
    for &index in order {
        let candidate = &candidates[index];
        let rank = index as u64 + 1;
        let agreement = Agreement::new(
            peers_serving(candidates, candidate.full()) as u64,
            context.min_agreement.get() as u64,
        );
        decision.set_agreement(agreement);
        if !agreement.is_met() {
            continue;
        }
        if context.dry_run {
            decision.select(rank, agreement);
            decision.set_result(rank, TestResult::Selected);
            return Fetched {
                outcome: Outcome::Found,
                download: None,
            };
        }
        let full = match fetch_full(client, candidate, context, progress).await {
            Ok(full) => full,
            Err(err) => {
                log_failure(candidate, &candidate.full().to_string(), &err);
                decision.set_result(rank, TestResult::DownloadFailed);
                full_failed = true;
                if matches!(err, PeerError::Io(_)) {
                    break;
                }
                continue;
            }
        };
        let incremental = fetch_incremental(client, candidate, context, progress).await;
        let disk_error = incremental.is_err();
        let incremental = incremental
            .unwrap_or_else(|_| ArchiveDownload::without_transfer(DownloadStatus::Failed));
        let missed = misses_slot_target(context, candidate, &incremental);
        let below_local = !disk_error && not_above_local(context, candidate, &incremental);
        if below_local {
            tracing::warn!(full = %candidate.full(), "snapshot obtained not above the local snapshot");
        }
        // A downloaded full is now the highest local full; `context.local` no
        // longer describes the disk, so only a kept full moves to the next peer.
        if below_local && full.status() == DownloadStatus::SkippedLocalMatch {
            decision.set_result(rank, TestResult::DownloadFailed);
            full_failed = true;
            rejected = Some(DownloadSummary::new(full, incremental));
            continue;
        }
        let outcome = if disk_error || missed || below_local {
            decision.set_result(rank, TestResult::DownloadFailed);
            if missed {
                tracing::warn!(full = %candidate.full(), tip = %context.tip, "snapshot obtained outside --slot or --max-behind");
            }
            Outcome::DownloadFailed
        } else {
            decision.select(rank, agreement);
            decision.set_result(rank, TestResult::Selected);
            Outcome::Downloaded
        };
        return Fetched {
            outcome,
            download: Some(DownloadSummary::new(full, incremental)),
        };
    }
    let outcome = if full_failed {
        Outcome::DownloadFailed
    } else if order.is_empty() {
        Outcome::NoMatch
    } else {
        Outcome::VerificationFailed
    };
    let failed = || {
        DownloadSummary::new(
            ArchiveDownload::without_transfer(DownloadStatus::Failed),
            ArchiveDownload::without_transfer(DownloadStatus::NotNeeded),
        )
    };
    Fetched {
        outcome,
        download: full_failed.then(|| rejected.unwrap_or_else(failed)),
    }
}

/// The snapshot Agave loads from what was obtained misses the slot target:
/// `--slot` is an incremental slot and the incremental (`incremental.file`)
/// is not at it; or, without `--slot`, the incremental obtained, else the
/// full archive, is further than `--max-behind` from the selection tip.
fn misses_slot_target(
    context: FetchContext<'_>,
    candidate: &Candidate,
    incremental: &ArchiveDownload,
) -> bool {
    let full = candidate.full().slot();
    match context.filters.target() {
        SlotTarget::Exact(target) if target == full => false,
        SlotTarget::Exact(target) => incremental_slot(incremental) != Some(target),
        target @ SlotTarget::MaxBehind(_) => {
            let obtained = incremental_slot(incremental).unwrap_or(full);
            target.check(context.tip, obtained).is_err()
        }
    }
}

/// Without `--slot`: the snapshot Agave loads from what was obtained (the
/// incremental at `incremental.file()`, else the full archive) is not above
/// the local snapshot slot.
fn not_above_local(
    context: FetchContext<'_>,
    candidate: &Candidate,
    incremental: &ArchiveDownload,
) -> bool {
    if context.filters.exact_slot().is_some() {
        return false;
    }
    let obtained = incremental_slot(incremental).unwrap_or_else(|| candidate.full().slot());
    context
        .local
        .snapshot_slot()
        .is_some_and(|have| obtained <= have)
}

fn incremental_slot(incremental: &ArchiveDownload) -> Option<Slot> {
    incremental
        .file()
        .and_then(|path| path.file_name()?.to_str()?.parse().ok())
        .map(|archive: IncrementalSnapshotArchive| archive.slot())
}

async fn fetch_full<P: PeerClient + Sync>(
    client: &P,
    candidate: &Candidate,
    context: FetchContext<'_>,
    progress: &impl Progress,
) -> Result<ArchiveDownload, PeerError> {
    let full = candidate.full();
    if let Some(path) = context.local.same_full(full) {
        return Ok(ArchiveDownload::kept(path.to_path_buf()));
    }
    download(
        client,
        candidate,
        &full.to_string(),
        ArchiveKind::Full,
        context.full_dir,
        progress,
    )
    .await
}

pub fn log_failure(candidate: &Candidate, archive: &str, err: &PeerError) {
    tracing::warn!(
        identity = candidate.node().identity(),
        addr = %candidate.node().rpc_addr(),
        archive,
        error = err as &dyn std::error::Error,
        "download failed"
    );
}

/// Downloads `file_name` from `candidate` into `dir`, with progress events.
pub async fn download<P: PeerClient + Sync>(
    client: &P,
    candidate: &Candidate,
    file_name: &str,
    kind: ArchiveKind,
    dir: &Path,
    progress: &impl Progress,
) -> Result<ArchiveDownload, PeerError> {
    let phase = match kind {
        ArchiveKind::Full => Phase::DownloadFull,
        ArchiveKind::Incremental => Phase::DownloadIncremental,
    };
    progress.event(Event::PhaseStarted(phase));
    let received = AtomicU64::new(0);
    let on_bytes = |done, total| {
        received.store(done, Ordering::Relaxed);
        progress.event(Event::BytesDone { done, total });
    };
    let start = Instant::now();
    let result = client
        .download(candidate.node().rpc_addr(), file_name, kind, dir, &on_bytes)
        .await;
    progress.event(Event::PhaseFinished(phase));
    result.map(|path| {
        ArchiveDownload::downloaded(path, received.load(Ordering::Relaxed), start.elapsed())
    })
}

#[cfg(test)]
#[path = "fetch_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "fetch_slot_tests.rs"]
mod slot_tests;
