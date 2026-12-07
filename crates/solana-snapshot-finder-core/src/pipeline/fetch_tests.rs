//! Tests of `fetch` and `incremental`.

use super::super::fake_peer::{Fail, FakePeers, Peer};
use super::*;
use crate::selection::SlotTarget;
use crate::selection::fixture::{at, full, hash, incremental};

pub(super) fn peer(full_name: &str, incr: Option<&str>, download: Result<(), Fail>) -> Peer {
    Peer {
        download,
        ..Peer::serving(full_name, incr, 10)
    }
}

fn filters() -> Filters {
    filters_at(SlotTarget::MaxBehind(u64::MAX))
}

pub(super) fn filters_at(target: SlotTarget) -> Filters {
    Filters::new(target, None, Vec::new(), Vec::new())
}

pub(super) struct Run {
    pub outcome: Outcome,
    pub download: Option<DownloadSummary>,
    pub decision: Decision,
}

async fn run(
    peers: &FakePeers,
    candidates: &[Candidate],
    order: &[usize],
    min_agreement: usize,
    dry_run: bool,
) -> Run {
    let local = LocalArchives::default();
    let filters = filters();
    let context = FetchContext {
        min_agreement: NonZeroUsize::new(min_agreement).unwrap(),
        dry_run,
        ..context(candidates, &local, &filters)
    };
    execute(peers, order, context).await
}

pub(super) async fn run_with_local(
    peers: &FakePeers,
    candidates: &[Candidate],
    order: &[usize],
    local: LocalArchives,
    filters: &Filters,
) -> Run {
    execute(peers, order, context(candidates, &local, filters)).await
}

fn context<'a>(
    candidates: &'a [Candidate],
    local: &'a LocalArchives,
    filters: &'a Filters,
) -> FetchContext<'a> {
    FetchContext {
        candidates,
        local,
        filters,
        tip: Slot::new(200),
        min_agreement: NonZeroUsize::MIN,
        full_dir: Path::new("/snapshots"),
        incremental_dir: Path::new("/snapshots"),
        concurrency: NonZeroUsize::new(4).unwrap(),
        dry_run: false,
    }
}

async fn execute(peers: &FakePeers, order: &[usize], context: FetchContext<'_>) -> Run {
    let tested = (1..=context.candidates.len() as u64)
        .map(|rank| crate::report::TestedPeer::new(rank, None, None, None, TestResult::Scored))
        .collect();
    let mut decision = Decision::new(tested);
    let fetched = fetch(peers, context, order, &mut decision, &()).await;
    Run {
        outcome: fetched.outcome,
        download: fetched.download,
        decision,
    }
}

pub(super) fn downloads(peers: &FakePeers) -> Vec<(String, String)> {
    peers
        .downloads
        .lock()
        .unwrap()
        .iter()
        .map(|(addr, name)| (addr.to_string(), name.clone()))
        .collect()
}

#[tokio::test(flavor = "current_thread")]
async fn dry_run_selects_without_download() {
    let full_a = full(100, &hash(1));
    let peers = FakePeers::new([("192.0.2.1:8899", peer(&full_a, None, Ok(())))]);
    let candidates = [at("a", "192.0.2.1:8899", &full_a, None)];
    let run = run(&peers, &candidates, &[0], 1, true).await;
    assert_eq!(run.outcome, Outcome::Found);
    assert_eq!(run.decision.selected_rank(), Some(1));
    assert_eq!(downloads(&peers), []);
}

#[tokio::test(flavor = "current_thread")]
async fn skips_peers_below_agreement() {
    let lone = full(200, &hash(9));
    let shared = full(100, &hash(1));
    let peers = FakePeers::new([
        ("192.0.2.1:8899", peer(&lone, None, Ok(()))),
        ("192.0.2.2:8899", peer(&shared, None, Ok(()))),
        ("192.0.2.3:8899", peer(&shared, None, Ok(()))),
    ]);
    let candidates = [
        at("a", "192.0.2.1:8899", &lone, None),
        at("b", "192.0.2.2:8899", &shared, None),
        at("c", "192.0.2.3:8899", &shared, None),
    ];
    let run = run(&peers, &candidates, &[0, 1, 2], 2, false).await;
    assert_eq!(run.outcome, Outcome::Downloaded);
    assert_eq!(run.decision.selected_rank(), Some(2));
    assert_eq!(run.decision.agreement().unwrap().peers_same_snapshot(), 2);
    assert_eq!(downloads(&peers), [("192.0.2.2:8899".to_owned(), shared)]);
}

#[tokio::test(flavor = "current_thread")]
async fn failed_full_download_moves_to_next_peer() {
    let full_a = full(100, &hash(1));
    let peers = FakePeers::new([
        ("192.0.2.1:8899", peer(&full_a, None, Err(Fail::Refused))),
        ("192.0.2.2:8899", peer(&full_a, None, Ok(()))),
    ]);
    let candidates = [
        at("a", "192.0.2.1:8899", &full_a, None),
        at("b", "192.0.2.2:8899", &full_a, None),
    ];
    let run = run(&peers, &candidates, &[0, 1], 1, false).await;
    assert_eq!(run.outcome, Outcome::Downloaded);
    assert_eq!(
        run.decision.tested()[0].result(),
        TestResult::DownloadFailed
    );
    assert_eq!(run.decision.tested()[1].result(), TestResult::Selected);
    let download = run.download.unwrap();
    assert_eq!(download.full().status(), DownloadStatus::Downloaded);
    assert_eq!(download.incremental().status(), DownloadStatus::Unavailable);
}

#[tokio::test(flavor = "current_thread")]
async fn every_download_failing_ends_download_failed() {
    let full_a = full(100, &hash(1));
    let peers = FakePeers::new([("192.0.2.1:8899", peer(&full_a, None, Err(Fail::Timeout)))]);
    let candidates = [at("a", "192.0.2.1:8899", &full_a, None)];
    let run = run(&peers, &candidates, &[0], 1, false).await;
    assert_eq!(run.outcome, Outcome::DownloadFailed);
    assert_eq!(
        run.download.unwrap().full().status(),
        DownloadStatus::Failed
    );
}

#[tokio::test(flavor = "current_thread")]
async fn incremental_comes_from_the_current_probe() {
    let full_a = full(100, &hash(1));
    let seen = incremental(100, 150, &hash(2));
    let current = incremental(100, 180, &hash(3));
    // The peer now serves `current`; the candidate holds `seen` from discovery.
    let selected = peer(&full_a, Some(&current), Ok(()));
    let peers = FakePeers::new([("192.0.2.1:8899", selected)]);
    let candidates = [at("a", "192.0.2.1:8899", &full_a, Some(&seen))];
    let run = run(&peers, &candidates, &[0], 1, false).await;
    assert_eq!(run.outcome, Outcome::Downloaded);
    assert_eq!(downloads(&peers)[1].1, current);
}

#[tokio::test(flavor = "current_thread")]
async fn incremental_falls_back_to_freshest_peer_with_same_full() {
    let full_a = full(100, &hash(1));
    let older = incremental(100, 140, &hash(2));
    let newer = incremental(100, 160, &hash(3));
    let peers = FakePeers::new([
        ("192.0.2.1:8899", peer(&full_a, None, Ok(()))),
        ("192.0.2.2:8899", peer(&full_a, Some(&older), Ok(()))),
        ("192.0.2.3:8899", peer(&full_a, Some(&newer), Ok(()))),
        (
            "192.0.2.4:8899",
            peer(&full(90, &hash(4)), Some(&newer), Ok(())),
        ),
    ]);
    let candidates = [
        at("a", "192.0.2.1:8899", &full_a, None),
        at("b", "192.0.2.2:8899", &full_a, Some(&older)),
        at("c", "192.0.2.3:8899", &full_a, Some(&newer)),
        at("d", "192.0.2.4:8899", &full(90, &hash(4)), None),
    ];
    let run = run(&peers, &candidates, &[0], 1, false).await;
    assert_eq!(run.outcome, Outcome::Downloaded);
    assert_eq!(downloads(&peers)[1], ("192.0.2.3:8899".to_owned(), newer));
    assert_eq!(peers.probe_calls("192.0.2.4:8899"), 0);
}

#[tokio::test(flavor = "current_thread")]
async fn no_scored_peer_is_no_match_and_no_agreement_is_verification_failed() {
    let full_a = full(100, &hash(1));
    let peers = FakePeers::new([]);
    let candidates = [at("a", "192.0.2.1:8899", &full_a, None)];
    assert_eq!(
        run(&peers, &candidates, &[], 1, false).await.outcome,
        Outcome::NoMatch
    );
    assert_eq!(
        run(&peers, &candidates, &[0], 2, false).await.outcome,
        Outcome::VerificationFailed
    );
}

#[tokio::test(flavor = "current_thread")]
async fn disk_error_stops_without_next_peer() {
    let full_a = full(100, &hash(1));
    let peers = FakePeers::new([
        ("192.0.2.1:8899", peer(&full_a, None, Err(Fail::Disk))),
        ("192.0.2.2:8899", peer(&full_a, None, Ok(()))),
    ]);
    let candidates = [
        at("a", "192.0.2.1:8899", &full_a, None),
        at("b", "192.0.2.2:8899", &full_a, None),
    ];
    let run = run(&peers, &candidates, &[0, 1], 1, false).await;
    assert_eq!(run.outcome, Outcome::DownloadFailed);
    assert_eq!(downloads(&peers).len(), 1);
}

#[tokio::test(flavor = "current_thread")]
async fn incremental_disk_error_ends_download_failed() {
    let full_a = full(100, &hash(1));
    let served = incremental(100, 150, &hash(2));
    let peers = FakePeers::new([
        (
            "192.0.2.1:8899",
            peer(&full_a, Some(&served), Err(Fail::Disk)),
        ),
        ("192.0.2.2:8899", peer(&full_a, Some(&served), Ok(()))),
    ]);
    let candidates = [
        at("a", "192.0.2.1:8899", &full_a, Some(&served)),
        at("b", "192.0.2.2:8899", &full_a, Some(&served)),
    ];
    let local = LocalArchives::new(Some(full_a.parse().unwrap()), None);
    let run = run_with_local(&peers, &candidates, &[0, 1], local, &filters()).await;
    assert_eq!(run.outcome, Outcome::DownloadFailed);
    assert_eq!(
        run.decision.tested()[0].result(),
        TestResult::DownloadFailed
    );
    let download = run.download.unwrap();
    assert_eq!(download.full().status(), DownloadStatus::SkippedLocalMatch);
    assert_eq!(download.incremental().status(), DownloadStatus::Failed);
    assert_eq!(downloads(&peers), [("192.0.2.1:8899".to_owned(), served)]);
}

#[tokio::test(flavor = "current_thread")]
async fn local_incremental_on_the_downloaded_full_is_kept() {
    let full_b = full(200, &hash(1));
    let served = incremental(200, 300, &hash(2));
    let peers = FakePeers::new([("192.0.2.1:8899", peer(&full_b, Some(&served), Ok(())))]);
    let candidates = [at("a", "192.0.2.1:8899", &full_b, Some(&served))];
    // Incremental on base 200 left on disk; the highest local full is 100.
    let local = LocalArchives::new(
        Some(full(100, &hash(3)).parse().unwrap()),
        Some(incremental(200, 500, &hash(4)).parse().unwrap()),
    );
    let run = run_with_local(&peers, &candidates, &[0], local, &filters()).await;
    let download = run.download.unwrap();
    assert_eq!(download.full().status(), DownloadStatus::Downloaded);
    assert_eq!(
        download.incremental().status(),
        DownloadStatus::SkippedLocalMatch
    );
    let kept = incremental(200, 500, &hash(4));
    assert_eq!(download.incremental().file(), Some(Path::new(&kept)));
    assert_eq!(downloads(&peers), [("192.0.2.1:8899".to_owned(), full_b)]);
}

#[tokio::test(flavor = "current_thread")]
async fn kept_local_snapshot_is_download_failed() {
    let full_a = full(100, &hash(1));
    let seen = incremental(100, 160, &hash(2));
    let mut selected = peer(&full_a, Some(&seen), Ok(()));
    selected.probes = vec![Err(Fail::Timeout)];
    let peers = FakePeers::new([("192.0.2.1:8899", selected)]);
    let candidates = [at("a", "192.0.2.1:8899", &full_a, Some(&seen))];
    let kept = incremental(100, 150, &hash(3));
    let local = LocalArchives::new(Some(full_a.parse().unwrap()), Some(kept.parse().unwrap()));
    let run = run_with_local(&peers, &candidates, &[0], local, &filters()).await;
    assert_eq!(run.outcome, Outcome::DownloadFailed);
    assert_eq!(
        run.decision.tested()[0].result(),
        TestResult::DownloadFailed
    );
    let download = run.download.unwrap();
    assert_eq!(
        download.incremental().status(),
        DownloadStatus::SkippedLocalMatch
    );
    assert_eq!(download.incremental().file(), Some(Path::new(&kept)));
}

/// The selected peer no longer serves an incremental: Agave would load the
/// local full archive, the snapshot it already had.
#[tokio::test(flavor = "current_thread")]
async fn kept_local_full_without_incremental_is_download_failed() {
    let full_a = full(100, &hash(1));
    let seen = incremental(100, 160, &hash(2));
    let peers = FakePeers::new([("192.0.2.1:8899", peer(&full_a, None, Ok(())))]);
    let candidates = [at("a", "192.0.2.1:8899", &full_a, Some(&seen))];
    let local = LocalArchives::new(Some(full_a.parse().unwrap()), None);
    let run = run_with_local(&peers, &candidates, &[0], local, &filters()).await;
    assert_eq!(run.outcome, Outcome::DownloadFailed);
    assert_eq!(run.decision.selected_rank(), None);
    let download = run.download.unwrap();
    assert_eq!(download.full().status(), DownloadStatus::SkippedLocalMatch);
    assert_eq!(download.incremental().status(), DownloadStatus::Unavailable);
    assert_eq!(downloads(&peers), []);
}

#[tokio::test(flavor = "current_thread")]
async fn kept_local_snapshot_moves_to_next_peer() {
    let full_a = full(100, &hash(1));
    let full_b = full(200, &hash(4));
    let seen = incremental(100, 160, &hash(2));
    let mut first = peer(&full_a, Some(&seen), Ok(()));
    first.probes = vec![Err(Fail::Timeout)];
    let peers = FakePeers::new([
        ("192.0.2.1:8899", first),
        ("192.0.2.2:8899", peer(&full_b, None, Ok(()))),
    ]);
    let candidates = [
        at("a", "192.0.2.1:8899", &full_a, Some(&seen)),
        at("b", "192.0.2.2:8899", &full_b, None),
    ];
    let local = LocalArchives::new(
        Some(full_a.parse().unwrap()),
        Some(incremental(100, 150, &hash(3)).parse().unwrap()),
    );
    let run = run_with_local(&peers, &candidates, &[0, 1], local, &filters()).await;
    assert_eq!(run.outcome, Outcome::Downloaded);
    assert_eq!(
        run.decision.tested()[0].result(),
        TestResult::DownloadFailed
    );
    assert_eq!(run.decision.selected_rank(), Some(2));
    assert_eq!(
        run.download.unwrap().full().status(),
        DownloadStatus::Downloaded
    );
    assert_eq!(downloads(&peers), [("192.0.2.2:8899".to_owned(), full_b)]);
}

/// The downloaded full 150 is now the highest local full; a later peer on
/// full 100 would be loaded by Agave without its incremental.
#[tokio::test(flavor = "current_thread")]
async fn downloaded_full_not_above_local_ends_at_once() {
    let full_a = full(100, &hash(1));
    let full_b = full(150, &hash(4));
    let seen = incremental(150, 200, &hash(5));
    let served = incremental(100, 300, &hash(6));
    let peers = FakePeers::new([
        ("192.0.2.1:8899", peer(&full_b, None, Ok(()))),
        ("192.0.2.2:8899", peer(&full_a, Some(&served), Ok(()))),
    ]);
    let candidates = [
        at("a", "192.0.2.1:8899", &full_b, Some(&seen)),
        at("b", "192.0.2.2:8899", &full_a, Some(&served)),
    ];
    let local = LocalArchives::new(
        Some(full_a.parse().unwrap()),
        Some(incremental(100, 180, &hash(3)).parse().unwrap()),
    );
    let run = run_with_local(&peers, &candidates, &[0, 1], local, &filters()).await;
    assert_eq!(run.outcome, Outcome::DownloadFailed);
    assert_eq!(run.decision.selected_rank(), None);
    assert_eq!(
        run.decision.tested()[0].result(),
        TestResult::DownloadFailed
    );
    assert_eq!(run.decision.tested()[1].result(), TestResult::Scored);
    assert_eq!(peers.probe_calls("192.0.2.2:8899"), 0);
    let download = run.download.unwrap();
    assert_eq!(download.full().status(), DownloadStatus::Downloaded);
    let downloaded = Path::new("/snapshots").join(&full_b);
    assert_eq!(download.full().file(), Some(downloaded.as_path()));
    assert_eq!(downloads(&peers), [("192.0.2.1:8899".to_owned(), full_b)]);
}

#[tokio::test(flavor = "current_thread")]
async fn snapshot_obtained_beyond_max_behind_is_download_failed() {
    let full_a = full(100, &hash(1));
    let incr = incremental(100, 180, &hash(2));
    // Tip 200, --max-behind 50: the incremental is 20 behind, the full alone 100.
    for (served, outcome) in [
        (Some(incr.as_str()), Outcome::Downloaded),
        (None, Outcome::DownloadFailed),
    ] {
        let peers = FakePeers::new([("192.0.2.1:8899", peer(&full_a, served, Ok(())))]);
        let candidates = [at("a", "192.0.2.1:8899", &full_a, Some(&incr))];
        let target = filters_at(SlotTarget::MaxBehind(50));
        let run =
            run_with_local(&peers, &candidates, &[0], LocalArchives::default(), &target).await;
        assert_eq!(run.outcome, outcome, "incremental served: {served:?}");
        let download = run.download.unwrap();
        assert_eq!(download.full().status(), DownloadStatus::Downloaded);
    }
}
