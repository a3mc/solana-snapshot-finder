//! Speed test: timed read of an archive body.

use std::net::SocketAddr;
use std::time::Duration;

use reqwest::StatusCode;
use tokio::time::{Instant, timeout};

use crate::source::{PeerError, SpeedTest};

/// Bytes received per second from the response headers until `duration`
/// has passed or the body ends.
///
/// The headers must arrive within `header_timeout`; a stall in the body ends
/// the measurement at `duration`.
pub async fn speed_test(
    http: &reqwest::Client,
    addr: SocketAddr,
    file_name: &str,
    duration: Duration,
    header_timeout: Duration,
) -> Result<SpeedTest, PeerError> {
    let request = http.get(format!("http://{addr}/{file_name}")).send();
    let mut response = timeout(header_timeout, request)
        .await
        .map_err(|_| PeerError::Timeout)??;
    if response.status() != StatusCode::OK {
        return Err(PeerError::HttpStatus(response.status().as_u16()));
    }
    // The download requires the length; a peer without it is not usable.
    let content_length = response
        .content_length()
        .ok_or(PeerError::NoContentLength)?;
    let start = Instant::now();
    let mut bytes: u64 = 0;
    // `timeout` saturates an overflowing deadline; `start + duration` would panic.
    while let Ok(chunk) = timeout(duration.saturating_sub(start.elapsed()), response.chunk()).await
    {
        let Some(chunk) = chunk? else {
            break;
        };
        bytes = bytes.saturating_add(chunk.len() as u64);
    }
    let micros = start.elapsed().as_micros().max(1);
    let throughput_bps = u64::try_from(u128::from(bytes) * 1_000_000 / micros).unwrap_or(u64::MAX);
    Ok(SpeedTest::new(throughput_bps, content_length))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_server::{self, Route};

    async fn measure(
        addr: SocketAddr,
        duration_ms: u64,
        header_ms: u64,
    ) -> Result<SpeedTest, PeerError> {
        speed_test(
            &reqwest::Client::new(),
            addr,
            "a.tar.zst",
            Duration::from_millis(duration_ms),
            Duration::from_millis(header_ms),
        )
        .await
    }

    #[tokio::test(flavor = "current_thread")]
    async fn reports_throughput_and_content_length() {
        let (addr, _) =
            test_server::start(vec![Route::new("/a.tar.zst", "200 OK", vec![7u8; 1 << 20])]);
        let test = measure(addr, 5000, 5000).await.unwrap();
        assert_eq!(test.content_length(), 1 << 20);
        assert!(test.throughput_bps() > 0);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn stall_ends_the_measurement() {
        // 15000 bytes, then nothing until after the 1 s window.
        let (addr, _) = test_server::start(vec![
            Route::new("/a.tar.zst", "200 OK", vec![7u8; 30_000])
                .paced(15_000, Duration::from_secs(3)),
        ]);
        let test = measure(addr, 1000, 200).await.unwrap();
        assert!((10_000..=15_000).contains(&test.throughput_bps()));
    }

    #[tokio::test(flavor = "current_thread")]
    async fn missing_content_length_is_an_error() {
        let (addr, _) = test_server::start(vec![
            Route::new("/a.tar.zst", "200 OK", vec![7u8; 1000]).without_content_length(),
        ]);
        let err = measure(addr, 1000, 5000).await.unwrap_err();
        assert!(matches!(err, PeerError::NoContentLength));
    }

    #[tokio::test(flavor = "current_thread")]
    async fn missing_archive_is_an_error() {
        let (addr, _) = test_server::start(Vec::new());
        let err = measure(addr, 1000, 5000).await.unwrap_err();
        assert!(matches!(err, PeerError::HttpStatus(404)));
    }
}
