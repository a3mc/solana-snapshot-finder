//! Incremental archive after the full download: the selected peer's current
//! incremental, else the freshest one served by candidates with the same
//! full archive, if above the local incremental on that full archive
//! (`docs/CLI.md`, Download order).

use std::cmp::Reverse;

use super::fetch::{FetchContext, download, log_failure};
use super::probe_set::probe_all;
use crate::progress::Progress;
use crate::report::{ArchiveDownload, DownloadStatus};
use crate::selection::{ArchiveKind, Candidate, Node};
use crate::snapshot::IncrementalSnapshotArchive;
use crate::source::{PeerClient, PeerError};

/// `Err` only on a local I/O error; other failures move to the next source.
/// Without a download, the local incremental on the full archive is kept.
pub async fn fetch_incremental<P>(
    client: &P,
    selected: &Candidate,
    context: FetchContext<'_>,
    progress: &impl Progress,
) -> Result<ArchiveDownload, PeerError>
where
    P: PeerClient + Clone + Send + Sync + 'static,
{
    let full = selected.full();
    if !context.filters.wants_incremental(full) {
        return Ok(ArchiveDownload::without_transfer(DownloadStatus::NotNeeded));
    }
    let mut tried = false;
    if let Ok(probe) = client.probe(selected.node().rpc_addr()).await
        && let Some(incremental) = probe.incremental()
        && probe.full() == full
        && wanted(context, selected, incremental)
    {
        tried = true;
        match fetch_from(client, selected, incremental, context, progress).await {
            Ok(done) => return Ok(done),
            Err(err @ PeerError::Io(_)) => return Err(err),
            Err(_) => {}
        }
    }
    for (candidate, incremental) in other_sources(client, selected, context).await {
        tried = true;
        match fetch_from(client, &candidate, &incremental, context, progress).await {
            Ok(done) => return Ok(done),
            Err(err @ PeerError::Io(_)) => return Err(err),
            Err(_) => {}
        }
    }
    if let Some((_, path)) = context.local.incremental_on(full.slot()) {
        return Ok(ArchiveDownload::kept(path.to_path_buf()));
    }
    let status = if tried {
        DownloadStatus::Failed
    } else {
        DownloadStatus::Unavailable
    };
    Ok(ArchiveDownload::without_transfer(status))
}

/// Passes the incremental filters and is above the local incremental on
/// the full archive, which Agave would load instead.
fn wanted(
    context: FetchContext<'_>,
    selected: &Candidate,
    incremental: &IncrementalSnapshotArchive,
) -> bool {
    let full = selected.full();
    context.filters.accepts_incremental(full, incremental)
        && context
            .local
            .incremental_on(full.slot())
            .is_none_or(|(have, _)| incremental.slot() > have.slot())
}

async fn fetch_from<P: PeerClient + Sync>(
    client: &P,
    candidate: &Candidate,
    incremental: &IncrementalSnapshotArchive,
    context: FetchContext<'_>,
    progress: &impl Progress,
) -> Result<ArchiveDownload, PeerError> {
    let name = incremental.to_string();
    download(
        client,
        candidate,
        &name,
        ArchiveKind::Incremental,
        context.incremental_dir,
        progress,
    )
    .await
    .inspect_err(|err| log_failure(candidate, &name, err))
}

/// Candidates serving the selected full archive (slot and hash), re-probed;
/// freshest accepted incremental first, then lowest probe latency.
async fn other_sources<P>(
    client: &P,
    selected: &Candidate,
    context: FetchContext<'_>,
) -> Vec<(Candidate, IncrementalSnapshotArchive)>
where
    P: PeerClient + Clone + Send + Sync + 'static,
{
    let full = selected.full();
    let nodes: Vec<Node> = context
        .candidates
        .iter()
        .filter(|c| {
            c.node() != selected.node()
                && c.full().slot() == full.slot()
                && c.full().hash() == full.hash()
        })
        .map(|c| c.node().clone())
        .collect();
    let mut sources = Vec::new();
    probe_all(client, nodes, context.concurrency, |node, result| {
        if let Ok(probe) = result
            && let Some(incremental) = probe.incremental()
            && probe.full().slot() == full.slot()
            && probe.full().hash() == full.hash()
            && wanted(context, selected, incremental)
        {
            let candidate = Candidate::new(
                node,
                probe.full().clone(),
                Some(incremental.clone()),
                probe.latency(),
            );
            sources.push((candidate, incremental.clone()));
        }
    })
    .await;
    sources.sort_by_key(|(c, i)| (Reverse(i.slot()), c.probe_latency()));
    sources
}
