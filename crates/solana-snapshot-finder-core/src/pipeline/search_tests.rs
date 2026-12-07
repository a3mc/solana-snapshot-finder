//! Tests of `search`.

use std::num::{NonZeroU32, NonZeroUsize};
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::time::Duration;

use super::super::fake_cluster::FakeCluster;
use super::super::fake_peer::{Fail, FakePeers, Peer};
use super::*;
use crate::selection::SlotTarget;
use crate::selection::fixture::{full, hash, incremental};
use crate::snapshot::Slot;
use crate::source::{ClusterNode, SpeedTest};

const MIB: u64 = 1 << 20;

fn node(identity: &str, rpc: &str, shred: u16) -> ClusterNode {
    ClusterNode::new(
        identity.to_owned(),
        Some("192.0.2.200:8001".parse().unwrap()),
        Some(rpc.parse().unwrap()),
        Some("2.2.14".to_owned()),
        Some(shred),
    )
}

fn temp_dir(test: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ssf-search-{test}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn settings(dir: &std::path::Path, attempts: u32) -> SearchSettings {
    SearchSettings {
        filters: Filters::new(
            SlotTarget::MaxBehind(u64::MAX),
            None,
            Vec::new(),
            Vec::new(),
        ),
        shred_version: None,
        private_rpc_port: None,
        concurrency: NonZeroUsize::new(4).unwrap(),
        speed: SpeedSettings {
            peers: NonZeroUsize::new(15).unwrap(),
            duration: Duration::from_secs(1),
            min_speed_bps: 10 * MIB,
            max_rate_bps: None,
        },
        min_agreement: NonZeroUsize::MIN,
        full_dir: dir.to_path_buf(),
        incremental_dir: dir.to_path_buf(),
        attempts: NonZeroU32::new(attempts).unwrap(),
        retry_delay: Duration::ZERO,
        dry_run: false,
    }
}

fn serving_peer(full_name: &str, incr: Option<&str>) -> Peer {
    Peer {
        speed: Ok(SpeedTest::new(100 * MIB, MIB)),
        download: Ok(()),
        ..Peer::serving(full_name, incr, 5)
    }
}

#[tokio::test(flavor = "current_thread")]
async fn downloads_from_a_node_with_the_rpc_node_shred_version() {
    let dir = temp_dir("download");
    let full_a = full(900, &hash(1));
    let full_b = full(950, &hash(2));
    let cluster = FakeCluster::new(
        1000,
        "rpc",
        vec![
            node("rpc", "192.0.2.9:8899", 7),
            node("a", "192.0.2.1:8899", 7),
            // Fresher, other shred version.
            node("b", "192.0.2.2:8899", 8),
        ],
    );
    let peers = FakePeers::new([
        ("192.0.2.1:8899", serving_peer(&full_a, None)),
        ("192.0.2.2:8899", serving_peer(&full_b, None)),
    ]);
    let clusters = [("http://rpc".to_owned(), cluster)];
    let report = search(&clusters, &peers, &settings(&dir, 1), &())
        .await
        .unwrap();
    assert_eq!(report.outcome(), Outcome::Downloaded);
    assert_eq!(report.cluster().shred_version(), Some(7));
    assert!(
        report
            .discovery()
            .skipped()
            .counts()
            .contains(&("shred_version", 1))
    );
    assert_eq!(peers.downloads.lock().unwrap()[0].1, full_a);
    let json = serde_json::to_value(&report).unwrap();
    assert_eq!(json["schema_version"], 1);
    assert_eq!(json["candidates"][0]["identity"], "a");
}

#[tokio::test(flavor = "current_thread")]
async fn retries_no_match_up_to_attempts() {
    let dir = temp_dir("retry");
    let cluster = FakeCluster::new(1000, "rpc", vec![node("rpc", "192.0.2.9:8899", 7)]);
    let calls = std::sync::Arc::clone(&cluster.tip_calls);
    let clusters = [("http://rpc".to_owned(), cluster)];
    let report = search(&clusters, &FakePeers::new([]), &settings(&dir, 3), &())
        .await
        .unwrap();
    assert_eq!(report.outcome(), Outcome::NoMatch);
    assert_eq!(calls.load(Ordering::Relaxed), 3);
}

#[tokio::test(flavor = "current_thread")]
async fn rpc_failure_after_the_first_attempt_is_retried() {
    let dir = temp_dir("retry-rpc");
    let mut cluster = FakeCluster::new(1000, "rpc", vec![node("rpc", "192.0.2.9:8899", 7)]);
    cluster.fail_from_tip_call = Some(2);
    let calls = std::sync::Arc::clone(&cluster.tip_calls);
    let clusters = [("http://rpc".to_owned(), cluster)];
    let report = search(&clusters, &FakePeers::new([]), &settings(&dir, 3), &())
        .await
        .unwrap();
    assert_eq!(report.outcome(), Outcome::NoMatch);
    assert_eq!(report.cluster().rpc_url(), "http://rpc");
    assert_eq!(calls.load(Ordering::Relaxed), 3);
}

#[tokio::test(flavor = "current_thread")]
async fn fails_over_to_the_next_rpc_url() {
    let dir = temp_dir("failover");
    let mut down = FakeCluster::new(1000, "rpc", Vec::new());
    down.fail = true;
    let up = FakeCluster::new(1000, "rpc", vec![node("rpc", "192.0.2.9:8899", 7)]);
    let clusters = [
        ("http://down".to_owned(), down),
        ("http://up".to_owned(), up),
    ];
    let report = search(&clusters, &FakePeers::new([]), &settings(&dir, 1), &())
        .await
        .unwrap();
    assert_eq!(report.cluster().rpc_url(), "http://up");
}

#[tokio::test(flavor = "current_thread")]
async fn errors_prevent_the_search() {
    let dir = temp_dir("errors");
    let peers = FakePeers::new([]);

    let mut down = FakeCluster::new(1000, "rpc", Vec::new());
    down.fail = true;
    let err = search(
        &[("http://down".to_owned(), down)],
        &peers,
        &settings(&dir, 1),
        &(),
    )
    .await
    .unwrap_err();
    assert_eq!(err.kind(), "rpc_unreachable");

    let absent = FakeCluster::new(1000, "rpc", vec![node("a", "192.0.2.1:8899", 7)]);
    let err = search(
        &[("http://rpc".to_owned(), absent)],
        &peers,
        &settings(&dir, 1),
        &(),
    )
    .await
    .unwrap_err();
    assert_eq!(err.kind(), "shred_version_unknown");

    let cluster = FakeCluster::new(1000, "rpc", Vec::new());
    let missing = settings(&dir.join("absent"), 1);
    let err = search(&[("http://rpc".to_owned(), cluster)], &peers, &missing, &())
        .await
        .unwrap_err();
    assert_eq!(err.kind(), "snapshot_dir");
}

#[tokio::test(flavor = "current_thread")]
async fn unreadable_remote_dir_is_named_in_the_error() {
    use std::os::unix::fs::PermissionsExt;
    let dir = temp_dir("remote-denied");
    let full_dir = dir.join("full");
    let incremental_dir = dir.join("incremental");
    let remote = incremental_dir.join("remote");
    std::fs::create_dir_all(&full_dir).unwrap();
    std::fs::create_dir_all(&remote).unwrap();
    std::fs::set_permissions(&remote, std::fs::Permissions::from_mode(0o000)).unwrap();
    let settings = SearchSettings {
        full_dir: full_dir.clone(),
        incremental_dir,
        ..settings(&full_dir, 1)
    };
    let cluster = FakeCluster::new(1000, "rpc", vec![node("rpc", "192.0.2.9:8899", 7)]);
    let result = search(
        &[("http://rpc".to_owned(), cluster)],
        &FakePeers::new([]),
        &settings,
        &(),
    )
    .await;
    std::fs::set_permissions(&remote, std::fs::Permissions::from_mode(0o755)).unwrap();
    let Err(Error::SnapshotDir { path, source }) = result else {
        panic!("expected a snapshot_dir error");
    };
    assert_eq!(path, remote);
    assert_eq!(source.kind(), std::io::ErrorKind::PermissionDenied);
}

fn with_target(dir: &std::path::Path, target: SlotTarget) -> SearchSettings {
    let filters = Filters::new(target, None, Vec::new(), Vec::new());
    SearchSettings {
        filters,
        ..settings(dir, 1)
    }
}

fn touch(dir: &std::path::Path, name: &str) -> PathBuf {
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join(name), b"").unwrap();
    dir.join(name)
}

fn one_peer_cluster(tip: u64) -> [(String, FakeCluster); 1] {
    let cluster = FakeCluster::new(
        tip,
        "rpc",
        vec![
            node("rpc", "192.0.2.9:8899", 7),
            node("a", "192.0.2.1:8899", 7),
        ],
    );
    [("http://rpc".to_owned(), cluster)]
}

#[tokio::test(flavor = "current_thread")]
async fn local_snapshot_at_the_slot_target_ends_the_run_without_probing() {
    let dir = temp_dir("fresh-slot");
    let full_a = full(100, &hash(1));
    let at_target = incremental(100, 150, &hash(2));
    let full_path = touch(&dir.join("remote"), &full_a);
    let incremental_path = touch(&dir, &at_target);
    // Serves the same pair; the incremental re-probe fails.
    let mut served = Peer::serving(&full_a, Some(&at_target), 5);
    served.probes.push(Err(Fail::Status(500)));
    let peers = FakePeers::new([("192.0.2.1:8899", served)]);
    let settings = with_target(&dir, SlotTarget::Exact(Slot::new(150)));
    let report = search(&one_peer_cluster(1000), &peers, &settings, &())
        .await
        .unwrap();
    let json = serde_json::to_value(&report).unwrap();
    assert_eq!(json["outcome"], "local_snapshot_fresh");
    assert_eq!(
        json["local"]["files"],
        serde_json::json!([full_path, incremental_path])
    );
    assert_eq!(json["download"], serde_json::Value::Null);
    assert_eq!(peers.probe_calls("192.0.2.1:8899"), 0);
    assert!(peers.downloads.lock().unwrap().is_empty());
}

/// The `--rpc` node is not in its own `getClusterNodes`; the shred version
/// is not needed when nothing is searched.
#[tokio::test(flavor = "current_thread")]
async fn fresh_local_snapshot_does_not_need_the_shred_version() {
    let dir = temp_dir("fresh-no-shred");
    touch(&dir, &full(900, &hash(1)));
    let cluster = FakeCluster::new(1000, "rpc", vec![node("a", "192.0.2.1:8899", 7)]);
    let settings = with_target(&dir, SlotTarget::MaxBehind(100));
    let report = search(
        &[("http://rpc".to_owned(), cluster)],
        &FakePeers::new([]),
        &settings,
        &(),
    )
    .await
    .unwrap();
    let json = serde_json::to_value(&report).unwrap();
    assert_eq!(json["outcome"], "local_snapshot_fresh");
    assert_eq!(
        json["cluster"].get("shred_version"),
        Some(&serde_json::Value::Null)
    );
}

#[tokio::test(flavor = "current_thread")]
async fn local_newer_candidates_do_not_use_the_speed_test_budget() {
    let dir = temp_dir("local-newer-budget");
    touch(&dir, &full(200, &hash(9)));
    let a_full = full(100, &hash(1));
    let a_incremental = incremental(100, 990, &hash(2));
    let b_full = full(200, &hash(9));
    let b_incremental = incremental(200, 980, &hash(3));
    let cluster = FakeCluster::new(
        1000,
        "rpc",
        vec![
            node("rpc", "192.0.2.9:8899", 7),
            node("a", "192.0.2.1:8899", 7),
            node("b", "192.0.2.2:8899", 7),
        ],
    );
    let peers = FakePeers::new([
        (
            "192.0.2.1:8899",
            serving_peer(&a_full, Some(&a_incremental)),
        ),
        (
            "192.0.2.2:8899",
            serving_peer(&b_full, Some(&b_incremental)),
        ),
    ]);
    let mut settings = with_target(&dir, SlotTarget::MaxBehind(100));
    settings.speed.peers = NonZeroUsize::MIN;
    let clusters = [("http://rpc".to_owned(), cluster)];
    let report = search(&clusters, &peers, &settings, &()).await.unwrap();
    let json = serde_json::to_value(&report).unwrap();
    assert_eq!(json["outcome"], "downloaded");
    assert_eq!(json["discovery"]["skipped"]["local_newer"], 1);
    let downloads = peers.downloads.lock().unwrap().clone();
    assert_eq!(downloads.len(), 1);
    assert_eq!(downloads[0].1, b_incremental);
}

#[tokio::test(flavor = "current_thread")]
async fn local_incremental_above_the_slot_target_rejects_the_candidate() {
    let dir = temp_dir("above-target");
    touch(&dir, &incremental(100, 180, &hash(3)));
    let full_a = full(100, &hash(1));
    let at_target = incremental(100, 150, &hash(2));
    let peers = FakePeers::new([("192.0.2.1:8899", serving_peer(&full_a, Some(&at_target)))]);
    let settings = with_target(&dir, SlotTarget::Exact(Slot::new(150)));
    let report = search(&one_peer_cluster(1000), &peers, &settings, &())
        .await
        .unwrap();
    let json = serde_json::to_value(&report).unwrap();
    assert_eq!(json["outcome"], "no_match");
    assert_eq!(json["discovery"]["skipped"]["local_newer"], 1);
    assert!(peers.downloads.lock().unwrap().is_empty());
}
