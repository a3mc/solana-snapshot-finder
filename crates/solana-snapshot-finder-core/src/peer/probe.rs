//! Snapshot redirect probe.
//!
//! Agave `rpc/src/rpc_service.rs`: `/snapshot.tar.bz2` and
//! `/incremental-snapshot.tar.bz2` answer 303 with `Location: /<file name>`
//! of the highest full archive, and of the highest incremental on that full
//! archive; 404 when there is none.

use std::net::SocketAddr;
use std::str::FromStr;
use std::time::{Duration, Instant};

use reqwest::StatusCode;
use reqwest::header::LOCATION;

use crate::snapshot::{FullSnapshotArchive, IncrementalSnapshotArchive};
use crate::source::{PeerError, Probe};

const FULL_PATH: &str = "/snapshot.tar.bz2";
const INCREMENTAL_PATH: &str = "/incremental-snapshot.tar.bz2";

/// A failed incremental probe yields a probe without an incremental archive.
pub async fn probe(
    http: &reqwest::Client,
    addr: SocketAddr,
    timeout: Duration,
) -> Result<Probe, PeerError> {
    let start = Instant::now();
    let full: FullSnapshotArchive = redirect(http, addr, FULL_PATH, timeout).await?;
    let latency = start.elapsed();
    let incremental: Option<IncrementalSnapshotArchive> =
        redirect(http, addr, INCREMENTAL_PATH, timeout).await.ok();
    Ok(Probe::new(full, incremental, latency))
}

async fn redirect<T: FromStr>(
    http: &reqwest::Client,
    addr: SocketAddr,
    path: &str,
    timeout: Duration,
) -> Result<T, PeerError> {
    let response = http
        .get(format!("http://{addr}{path}"))
        .timeout(timeout)
        .send()
        .await?;
    match response.status() {
        StatusCode::SEE_OTHER => {}
        StatusCode::NOT_FOUND => return Err(PeerError::NotFound),
        status => return Err(PeerError::HttpStatus(status.as_u16())),
    }
    let location = response
        .headers()
        .get(LOCATION)
        .map_or_else(String::new, |value| {
            String::from_utf8_lossy(value.as_bytes()).into_owned()
        });
    location
        .strip_prefix('/')
        .and_then(|name| name.parse().ok())
        .ok_or(PeerError::InvalidLocation(location))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_server::{self, Route};

    const FULL: &str = "snapshot-1000-11111111111111111111111111111111.tar.zst";
    const INCREMENTAL: &str =
        "incremental-snapshot-1000-1200-11111111111111111111111111111111.tar.zst";

    fn http() -> reqwest::Client {
        reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .unwrap()
    }

    fn see_other(path: &'static str, name: &str) -> Route {
        Route::new(path, "303 See Other", format!("/{name}")).header("Location", format!("/{name}"))
    }

    #[tokio::test(flavor = "current_thread")]
    async fn reads_both_redirects() {
        let (addr, _) = test_server::start(vec![
            see_other(FULL_PATH, FULL),
            see_other(INCREMENTAL_PATH, INCREMENTAL),
        ]);
        let probe = probe(&http(), addr, Duration::from_secs(5)).await.unwrap();
        assert_eq!(probe.full().to_string(), FULL);
        assert_eq!(probe.incremental().unwrap().to_string(), INCREMENTAL);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn incremental_not_found_keeps_full() {
        let (addr, _) = test_server::start(vec![see_other(FULL_PATH, FULL)]);
        let probe = probe(&http(), addr, Duration::from_secs(5)).await.unwrap();
        assert_eq!(probe.incremental(), None);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn full_not_found_is_an_error() {
        let (addr, _) = test_server::start(Vec::new());
        let err = probe(&http(), addr, Duration::from_secs(5))
            .await
            .unwrap_err();
        assert!(matches!(err, PeerError::NotFound));
    }

    #[tokio::test(flavor = "current_thread")]
    async fn rejects_location_that_is_not_an_archive_name() {
        let (addr, _) = test_server::start(vec![see_other(FULL_PATH, "genesis.tar.bz2")]);
        let err = probe(&http(), addr, Duration::from_secs(5))
            .await
            .unwrap_err();
        assert!(matches!(err, PeerError::InvalidLocation(ref l) if l == "/genesis.tar.bz2"));
    }
}
