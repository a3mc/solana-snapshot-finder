//! Tests of `fetch` under `--slot`.

use super::super::fake_peer::{Fail, FakePeers};
use super::tests::{downloads, filters_at, peer, run_with_local};
use super::*;
use crate::selection::SlotTarget;
use crate::selection::fixture::{at, full, hash, incremental};
use crate::snapshot::Slot;

#[tokio::test(flavor = "current_thread")]
async fn slot_target_without_its_incremental_ends_at_once() {
    let full_a = full(100, &hash(1));
    let full_b = full(120, &hash(4));
    let at_b = incremental(120, 150, &hash(5));
    let peers = FakePeers::new([
        (
            "192.0.2.1:8899",
            peer(&full_a, Some(&incremental(100, 200, &hash(3))), Ok(())),
        ),
        ("192.0.2.2:8899", peer(&full_b, Some(&at_b), Ok(()))),
    ]);
    let candidates = [
        at(
            "a",
            "192.0.2.1:8899",
            &full_a,
            Some(&incremental(100, 150, &hash(2))),
        ),
        at("b", "192.0.2.2:8899", &full_b, Some(&at_b)),
    ];
    let target = filters_at(SlotTarget::Exact(Slot::new(150)));
    let local = LocalArchives::default();
    let run = run_with_local(&peers, &candidates, &[0, 1], local, &target).await;
    assert_eq!(run.outcome, Outcome::DownloadFailed);
    assert_eq!(run.decision.selected_rank(), None);
    assert_eq!(
        run.decision.tested()[0].result(),
        TestResult::DownloadFailed
    );
    let download = run.download.unwrap();
    assert_eq!(download.full().status(), DownloadStatus::Downloaded);
    assert_eq!(download.incremental().status(), DownloadStatus::Unavailable);
    assert_eq!(downloads(&peers), [("192.0.2.1:8899".to_owned(), full_a)]);
}

#[tokio::test(flavor = "current_thread")]
async fn slot_target_stops_on_incremental_disk_error() {
    let full_a = full(100, &hash(1));
    let at_a = incremental(100, 150, &hash(2));
    let full_b = full(120, &hash(4));
    let at_b = incremental(120, 150, &hash(5));
    let peers = FakePeers::new([
        (
            "192.0.2.1:8899",
            peer(&full_a, Some(&at_a), Err(Fail::Disk)),
        ),
        ("192.0.2.2:8899", peer(&full_b, Some(&at_b), Ok(()))),
    ]);
    let candidates = [
        at("a", "192.0.2.1:8899", &full_a, Some(&at_a)),
        at("b", "192.0.2.2:8899", &full_b, Some(&at_b)),
    ];
    let target = filters_at(SlotTarget::Exact(Slot::new(150)));
    let local = LocalArchives::new(Some(full_a.parse().unwrap()), None);
    let run = run_with_local(&peers, &candidates, &[0, 1], local, &target).await;
    assert_eq!(run.outcome, Outcome::DownloadFailed);
    assert_eq!(downloads(&peers), [("192.0.2.1:8899".to_owned(), at_a)]);
}

#[tokio::test(flavor = "current_thread")]
async fn slot_target_counts_a_kept_local_incremental_only_at_the_target() {
    let full_a = full(100, &hash(1));
    let at_target = incremental(100, 150, &hash(2));
    // The peer now serves another incremental; no other source.
    let peers = FakePeers::new([(
        "192.0.2.1:8899",
        peer(&full_a, Some(&incremental(100, 200, &hash(3))), Ok(())),
    )]);
    let candidates = [at("a", "192.0.2.1:8899", &full_a, Some(&at_target))];
    let target = filters_at(SlotTarget::Exact(Slot::new(150)));
    let on_disk = |name: &str| LocalArchives::new(None, Some(name.parse().unwrap()));

    let run = run_with_local(&peers, &candidates, &[0], on_disk(&at_target), &target).await;
    assert_eq!(run.outcome, Outcome::Downloaded);
    let incremental_file = run
        .download
        .unwrap()
        .incremental()
        .file()
        .map(Path::to_path_buf);
    assert_eq!(incremental_file, Some(at_target.into()));

    let below = incremental(100, 120, &hash(4));
    let run = run_with_local(&peers, &candidates, &[0], on_disk(&below), &target).await;
    assert_eq!(run.outcome, Outcome::DownloadFailed);
}
