//! Tests of `download`.

use std::sync::atomic::{AtomicU64, Ordering};

use super::*;
use crate::selection::{ArchiveKind, serving_limit};
use crate::test_server::{self, Route};

const NAME: &str = "snapshot-1000-11111111111111111111111111111111.tar.zst";
const PATH: &str = "/snapshot-1000-11111111111111111111111111111111.tar.zst";
const BOUNDS: RateBounds = RateBounds {
    max_bps: None,
    limit: serving_limit(ArchiveKind::Full),
    floor_start: Duration::from_mins(1),
};

fn temp_dir(test: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ssf-{test}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn files(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

/// `len` bytes starting with the zstd magic number of `NAME`.
fn archive(len: usize) -> Vec<u8> {
    let mut body = ArchiveFormat::TarZstd.magic().to_vec();
    body.resize(len, 3);
    body
}

async fn get(addr: SocketAddr, dir: &Path, bounds: RateBounds) -> Result<PathBuf, PeerError> {
    download(&reqwest::Client::new(), addr, NAME, dir, bounds, &|_, _| {}).await
}

#[tokio::test(flavor = "current_thread")]
async fn writes_archive_and_reports_progress() {
    let dir = temp_dir("complete");
    let body = archive(300_000);
    let (addr, _) = test_server::start(vec![Route::new(PATH, "200 OK", body.clone())]);
    let last = AtomicU64::new(0);
    let path = download(
        &reqwest::Client::new(),
        addr,
        NAME,
        &dir,
        BOUNDS,
        &|n, _| {
            last.store(n, Ordering::Relaxed);
        },
    )
    .await
    .unwrap();
    assert_eq!(path, dir.join(NAME));
    assert_eq!(std::fs::read(&path).unwrap(), body);
    assert_eq!(last.load(Ordering::Relaxed), 300_000);
    assert_eq!(files(&dir), [NAME]);
}

#[tokio::test(flavor = "current_thread")]
async fn truncated_body_leaves_no_file() {
    let dir = temp_dir("truncated");
    let (addr, _) = test_server::start(vec![
        Route::new(PATH, "200 OK", archive(1000)).header("Content-Length", "5000"),
    ]);
    let err = get(addr, &dir, BOUNDS).await.unwrap_err();
    // hyper reports the early close as a body error, before the length check.
    assert!(
        matches!(err, PeerError::Truncated { .. } | PeerError::Transport(_)),
        "{err:?}"
    );
    assert!(std::fs::read_dir(&dir).unwrap().next().is_none());
}

#[tokio::test(flavor = "current_thread")]
async fn missing_content_length_leaves_no_file() {
    let dir = temp_dir("no-length");
    let (addr, _) = test_server::start(vec![
        Route::new(PATH, "200 OK", archive(1000)).without_content_length(),
    ]);
    let err = get(addr, &dir, BOUNDS).await.unwrap_err();
    assert!(matches!(err, PeerError::NoContentLength));
    assert!(std::fs::read_dir(&dir).unwrap().next().is_none());
}

#[tokio::test(flavor = "current_thread")]
async fn trickle_below_the_floor_leaves_no_file() {
    let dir = temp_dir("trickle");
    // 100 bytes at 50 B/s of a declared 1 GB: about 2e7 s to finish.
    let (addr, _) = test_server::start(vec![
        Route::new(PATH, "200 OK", archive(100))
            .header("Content-Length", "1000000000")
            .paced(1, Duration::from_millis(20)),
    ]);
    let bounds = RateBounds {
        max_bps: None,
        limit: Duration::from_secs(10),
        floor_start: Duration::from_millis(300),
    };
    let err = get(addr, &dir, bounds).await.unwrap_err();
    assert!(matches!(err, PeerError::TooSlow), "{err:?}");
    assert!(std::fs::read_dir(&dir).unwrap().next().is_none());
}

/// 1 MB at 5 MB/s, a 1 s pause, 2 MB at 5 MB/s. At the first piece after the
/// pause the average projects about 3.6 s to finish; the rate over the last
/// 100 ms (10 KB in 1 s) projects about 200 s.
#[tokio::test(flavor = "current_thread")]
async fn pause_after_a_fast_start_completes() {
    let dir = temp_dir("pause");
    let (addr, _) = test_server::start(vec![
        Route::new(PATH, "200 OK", archive(3_000_000))
            .paced(10_000, Duration::from_millis(2))
            .paused_at(1_000_000, Duration::from_secs(1)),
    ]);
    let bounds = RateBounds {
        max_bps: None,
        limit: Duration::from_secs(10),
        floor_start: Duration::from_millis(100),
    };
    let result = get(addr, &dir, bounds).await;
    assert!(result.is_ok(), "{result:?}");
}

#[tokio::test(flavor = "current_thread")]
async fn body_without_the_magic_number_leaves_no_file() {
    let html = b"<html>snapshot unavailable</html>".to_vec();
    for (test, body) in [("empty", Vec::new()), ("html", html), ("short", archive(3))] {
        let dir = temp_dir(test);
        let (addr, _) = test_server::start(vec![Route::new(PATH, "200 OK", body)]);
        let err = get(addr, &dir, BOUNDS).await.unwrap_err();
        assert!(matches!(err, PeerError::NotAnArchive), "{test}: {err:?}");
        assert!(std::fs::read_dir(&dir).unwrap().next().is_none(), "{test}");
    }
}

#[tokio::test(flavor = "current_thread")]
async fn http_error_leaves_no_file() {
    let dir = temp_dir("not-found");
    let (addr, _) = test_server::start(Vec::new());
    let err = get(addr, &dir, BOUNDS).await.unwrap_err();
    assert!(matches!(err, PeerError::HttpStatus(404)));
    assert!(std::fs::read_dir(&dir).unwrap().next().is_none());
}

#[tokio::test(flavor = "current_thread")]
async fn failed_final_write_is_an_error() {
    let dir = temp_dir("final-write");
    let path = dir.join(NAME);
    std::fs::write(&path, b"").unwrap();
    // A read-only descriptor makes the deferred write fail, as ENOSPC or EIO would.
    let mut file = File::open(&path).await.unwrap();
    file.write_all(&[7u8; 4096]).await.unwrap();
    let err = finish(&mut file, 4096).await.unwrap_err();
    assert!(matches!(err, PeerError::Io(_)));
}

#[tokio::test(flavor = "current_thread")]
async fn short_file_on_disk_is_an_error() {
    let dir = temp_dir("short-file");
    let mut file = File::create(dir.join(NAME)).await.unwrap();
    file.write_all(&[7u8; 10]).await.unwrap();
    let err = finish(&mut file, 20).await.unwrap_err();
    assert!(matches!(err, PeerError::Io(_)));
}

#[test]
fn can_finish_within_the_limit() {
    let secs = Duration::from_secs;
    // 100 bytes in 10 s, 100 bytes left at 10 B/s: 20 s.
    assert!(can_finish(secs(10), 100, 100, secs(20)));
    assert!(!can_finish(secs(10), 100, 100, secs(19)));
    assert!(!can_finish(secs(10), 100, 0, secs(20_000)));
    assert!(can_finish(secs(10), 0, 0, secs(20)));
}

#[test]
fn throttle_waits_for_the_rate() {
    let rate = NonZeroU64::new(1_000_000).unwrap();
    assert_eq!(
        throttle_delay(500_000, rate, Duration::from_millis(100)),
        Duration::from_millis(400)
    );
    assert_eq!(
        throttle_delay(500_000, rate, Duration::from_millis(600)),
        Duration::ZERO
    );
}
