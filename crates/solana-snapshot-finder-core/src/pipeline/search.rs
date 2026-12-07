//! Search: local checks, then up to `attempts` passes of cluster query,
//! local snapshot check, shred version, discover, select, fetch
//! (`docs/CLI.md`).

use std::io;
use std::num::{NonZeroU32, NonZeroUsize};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use super::cluster_state::{query, unix_ms};
use super::discover::{DiscoverSettings, cluster_shred_version, discover};
use super::fetch::{FetchContext, fetch};
use super::select::{SpeedContext, SpeedSettings, filter, speed_test};
use crate::error::Error;
use crate::local::{LocalArchives, remove_partials, scan};
use crate::progress::Progress;
use crate::report::{
    CandidateEntry, ClusterSummary, Decision, Discovery, DownloadSummary, LocalSummary, Outcome,
    Report, ReportParts, TestedPeer, Timing,
};
use crate::selection::{Filters, SlotTime};
use crate::source::{ClusterSource, PeerClient};

/// Name of the file created and removed to check that a directory is writable.
const WRITE_CHECK_FILE: &str = ".snapshot-finder-write-check";

/// Settings of a search, from `Config`.
#[derive(Debug, Clone)]
pub struct SearchSettings {
    pub filters: Filters,
    /// `--expected-shred-version`.
    pub shred_version: Option<u16>,
    /// `--private-rpc-port`; `None` with `--no-private-rpc`.
    pub private_rpc_port: Option<u16>,
    pub concurrency: NonZeroUsize,
    pub speed: SpeedSettings,
    pub min_agreement: NonZeroUsize,
    pub full_dir: PathBuf,
    pub incremental_dir: PathBuf,
    pub attempts: NonZeroU32,
    pub retry_delay: Duration,
    pub dry_run: bool,
}

/// Runs the search. `clusters` are the `--rpc` URLs in failover order.
pub async fn search<C, P>(
    clusters: &[(String, C)],
    peers: &P,
    settings: &SearchSettings,
    progress: &impl Progress,
) -> Result<Report, Error>
where
    C: ClusterSource + Sync,
    P: PeerClient + Clone + Send + Sync + 'static,
{
    let start = Instant::now();
    let started_at_unix_ms = unix_ms();
    let (local_summary, local) = prepare_local(settings).await?;
    let mut attempt = 1;
    // Last `no_match` attempt; reported when every later attempt fails.
    let mut previous: Option<Attempt> = None;
    loop {
        let parts = match attempt_once(clusters, peers, settings, &local, progress).await {
            Ok(parts) => parts,
            // The first attempt has searched nothing yet: the error ends the run.
            Err(err) => match previous.take() {
                None => return Err(err),
                Some(last) if attempt < settings.attempts.get() => {
                    tracing::warn!(
                        attempt,
                        error = &err as &dyn std::error::Error,
                        "search attempt failed; retrying"
                    );
                    previous = Some(last);
                    attempt += 1;
                    tokio::time::sleep(settings.retry_delay).await;
                    continue;
                }
                Some(last) => {
                    tracing::warn!(
                        attempt,
                        error = &err as &dyn std::error::Error,
                        "search attempt failed"
                    );
                    last
                }
            },
        };
        if parts.outcome == Outcome::NoMatch && attempt < settings.attempts.get() {
            let tested: Vec<_> = parts
                .decision
                .tested()
                .iter()
                .map(TestedPeer::result)
                .collect();
            tracing::info!(attempt, discovery = %parts.discovery, ?tested, "no peer qualified; retrying");
            previous = Some(parts);
            attempt += 1;
            tokio::time::sleep(settings.retry_delay).await;
            continue;
        }
        let Attempt {
            outcome,
            cluster,
            discovery,
            candidates,
            decision,
            download,
            phases,
        } = parts;
        return Ok(Report::new(ReportParts {
            outcome,
            started_at_unix_ms,
            dry_run: settings.dry_run,
            cluster,
            local: local_summary,
            discovery,
            candidates,
            decision,
            download,
            timing: Timing::new(phases[0], phases[1], phases[2], start.elapsed()),
        }));
    }
}

struct Attempt {
    outcome: Outcome,
    cluster: ClusterSummary,
    discovery: Discovery,
    candidates: Vec<CandidateEntry>,
    decision: Decision,
    download: Option<DownloadSummary>,
    /// Discover, speed test, download.
    phases: [Duration; 3],
}

async fn attempt_once<C, P>(
    clusters: &[(String, C)],
    peers: &P,
    settings: &SearchSettings,
    local: &LocalArchives,
    progress: &impl Progress,
) -> Result<Attempt, Error>
where
    C: ClusterSource + Sync,
    P: PeerClient + Clone + Send + Sync + 'static,
{
    let state = query(clusters).await?;
    let shred_version = settings
        .shred_version
        .or_else(|| cluster_shred_version(&state.nodes, &state.identity));
    let cluster = ClusterSummary::new(
        state.url,
        state.tip,
        shred_version,
        state.tip_queried_at_unix_ms,
        state.slot_time.map(SlotTime::millis),
    );
    if let Some(slot) = local.snapshot_slot()
        && settings.filters.target().check(state.tip, slot).is_ok()
    {
        tracing::info!(%slot, tip = %state.tip, "local snapshot at --slot or within --max-behind; nothing searched");
        return Ok(Attempt {
            outcome: Outcome::LocalSnapshotFresh,
            cluster,
            discovery: Discovery::new(state.nodes.len() as u64),
            candidates: Vec::new(),
            decision: Decision::default(),
            download: None,
            phases: [Duration::ZERO; 3],
        });
    }
    let shred_version = shred_version.ok_or_else(|| Error::ShredVersionUnknown {
        identity: state.identity.clone(),
    })?;
    let discover_settings = DiscoverSettings {
        shred_version,
        private_rpc_port: settings.private_rpc_port,
        concurrency: settings.concurrency,
    };
    let phase = Instant::now();
    let (probed, mut discovery) = discover(peers, &state.nodes, discover_settings, progress).await;
    let usable = filter(probed, state.tip, &settings.filters, local, &mut discovery);
    let discover_time = phase.elapsed();

    let phase = Instant::now();
    let speed_context = SpeedContext {
        tip: state.tip,
        local,
        slot_time: state.slot_time,
        settings: settings.speed,
    };
    let (mut decision, order) = speed_test(peers, &usable, speed_context, progress).await;
    let speed_time = phase.elapsed();

    let phase = Instant::now();
    let fetch_context = FetchContext {
        candidates: &usable,
        local,
        filters: &settings.filters,
        tip: state.tip,
        min_agreement: settings.min_agreement,
        full_dir: &settings.full_dir,
        incremental_dir: &settings.incremental_dir,
        concurrency: settings.concurrency,
        dry_run: settings.dry_run,
    };
    let fetched = fetch(peers, fetch_context, &order, &mut decision, progress).await;
    let download_time = phase.elapsed();

    Ok(Attempt {
        outcome: fetched.outcome,
        cluster,
        discovery,
        candidates: usable
            .iter()
            .zip(1..)
            .map(|(candidate, rank)| CandidateEntry::new(rank, candidate, state.tip))
            .collect(),
        decision,
        download: fetched.download,
        phases: [discover_time, speed_time, download_time],
    })
}

/// Checks both directories, removes leftover `.partial` files, scans archives.
async fn prepare_local(settings: &SearchSettings) -> Result<(LocalSummary, LocalArchives), Error> {
    let full_dir = &settings.full_dir;
    let incremental_dir = &settings.incremental_dir;
    let dir_error = |path: &Path| {
        let path = path.to_path_buf();
        move |source| Error::SnapshotDir { path, source }
    };
    check_writable(full_dir)
        .await
        .map_err(dir_error(full_dir))?;
    check_writable(incremental_dir)
        .await
        .map_err(dir_error(incremental_dir))?;
    let mut removed = remove_partials(full_dir)
        .await
        .map_err(dir_error(full_dir))?;
    if incremental_dir != full_dir {
        removed.extend(
            remove_partials(incremental_dir)
                .await
                .map_err(dir_error(incremental_dir))?,
        );
    }
    let local = scan(full_dir, incremental_dir).await?;
    let summary = LocalSummary::new(
        full_dir.clone(),
        incremental_dir.clone(),
        local.full().cloned(),
        local.incremental().cloned(),
        local.files(),
        removed,
    );
    Ok((summary, local))
}

/// Creates and removes `WRITE_CHECK_FILE` in `dir`.
async fn check_writable(dir: &Path) -> io::Result<()> {
    let path = dir.join(WRITE_CHECK_FILE);
    tokio::fs::write(&path, b"").await?;
    tokio::fs::remove_file(&path).await
}

#[cfg(test)]
#[path = "search_tests.rs"]
mod tests;
