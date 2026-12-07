//! `RpcClient`: one cluster RPC URL over HTTP POST.

use std::time::Duration;

use reqwest::StatusCode;
use reqwest::header::{CONTENT_TYPE, RETRY_AFTER};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use super::contact_info::RpcContactInfo;
use super::envelope::{parse_response, request_body};
use super::identity::RpcIdentity;
use super::perf_sample::RpcPerfSample;
use crate::selection::SlotTime;
use crate::snapshot::Slot;
use crate::source::{ClusterNode, ClusterSource, ClusterSourceError};

/// `getRecentPerformanceSamples` limit, as Agave `solana epoch-info`
/// (`cli/src/cluster_query.rs`). One sample covers 60 s
/// (`core/src/sample_performance_service.rs`, `SAMPLE_INTERVAL`).
const PERFORMANCE_SAMPLES: u64 = 60;

/// HTTP 429 handling as Agave `HttpSender::send` (`rpc-client/src/http_sender.rs`):
/// up to 5 retries, waiting `Retry-After` seconds when below 120, else 500 ms.
const RATE_LIMIT_RETRIES: u32 = 5;
const RATE_LIMIT_DELAY: Duration = Duration::from_millis(500);
const RETRY_AFTER_MAX_SECS: u64 = 120;

/// Largest response body read; a larger one is `InvalidResponse`. Mainnet
/// `getClusterNodes` was 1.3 MB on 2026-12-06.
const MAX_RESPONSE_BYTES: usize = 64 << 20;

#[derive(Debug, Clone)]
pub struct RpcClient {
    http: reqwest::Client,
    url: String,
    timeout: Duration,
}

impl RpcClient {
    pub const fn new(http: reqwest::Client, url: String, timeout: Duration) -> Self {
        Self { http, url, timeout }
    }

    async fn call<T: DeserializeOwned>(
        &self,
        method: &str,
        params: Value,
    ) -> Result<T, ClusterSourceError> {
        let body = request_body(method, params);
        let mut retries_left = RATE_LIMIT_RETRIES;
        loop {
            let response = self
                .http
                .post(&self.url)
                .timeout(self.timeout)
                .header(CONTENT_TYPE, "application/json")
                .body(body.clone())
                .send()
                .await
                .map_err(transport)?;
            if response.status() == StatusCode::TOO_MANY_REQUESTS && retries_left > 0 {
                retries_left -= 1;
                let delay = retry_after(&response).unwrap_or(RATE_LIMIT_DELAY);
                tracing::debug!(
                    url = self.url,
                    method,
                    retries_left,
                    ?delay,
                    "HTTP 429; retrying"
                );
                tokio::time::sleep(delay).await;
                continue;
            }
            let status = response.status().as_u16();
            let body = read_body(response).await?;
            return parse_response(status, &body);
        }
    }
}

// The URL is in `Error::RpcUnreachable`; reqwest's copy would repeat it.
fn transport(err: reqwest::Error) -> ClusterSourceError {
    ClusterSourceError::Transport(Box::new(err.without_url()))
}

/// Body of `response`, at most `MAX_RESPONSE_BYTES`.
async fn read_body(mut response: reqwest::Response) -> Result<Vec<u8>, ClusterSourceError> {
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(transport)? {
        if body.len() + chunk.len() > MAX_RESPONSE_BYTES {
            return Err(ClusterSourceError::InvalidResponse(
                "response body over 64 MiB".into(),
            ));
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

/// `Retry-After` in seconds, when below `RETRY_AFTER_MAX_SECS`.
fn retry_after(response: &reqwest::Response) -> Option<Duration> {
    let secs: u64 = response
        .headers()
        .get(RETRY_AFTER)?
        .to_str()
        .ok()?
        .parse()
        .ok()?;
    (secs < RETRY_AFTER_MAX_SECS).then(|| Duration::from_secs(secs))
}

impl ClusterSource for RpcClient {
    /// `getSlot` with commitment `finalized`, as Agave `validator/src/bootstrap.rs`.
    async fn tip_slot(&self) -> Result<Slot, ClusterSourceError> {
        self.call::<u64>("getSlot", json!([{ "commitment": "finalized" }]))
            .await
            .map(Slot::new)
    }

    /// `getIdentity`, params null, as Agave `rpc-client`.
    async fn identity(&self) -> Result<String, ClusterSourceError> {
        let identity: RpcIdentity = self.call("getIdentity", Value::Null).await?;
        Ok(identity.identity)
    }

    async fn cluster_nodes(&self) -> Result<Vec<ClusterNode>, ClusterSourceError> {
        let nodes: Vec<RpcContactInfo> = self.call("getClusterNodes", Value::Null).await?;
        Ok(nodes.into_iter().map(ClusterNode::from).collect())
    }

    async fn slot_time(&self) -> Result<Option<SlotTime>, ClusterSourceError> {
        let samples: Vec<RpcPerfSample> = self
            .call("getRecentPerformanceSamples", json!([PERFORMANCE_SAMPLES]))
            .await?;
        Ok(SlotTime::from_samples(
            samples.iter().map(RpcPerfSample::slots_and_secs),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_server::{self, Route};

    /// Serves one JSON-RPC response on `/`; returns the client and the request receiver.
    fn rpc(
        status: &'static str,
        body: &'static str,
    ) -> (RpcClient, std::sync::mpsc::Receiver<test_server::Request>) {
        let (addr, requests) = test_server::start(vec![
            Route::new("/", status, body).header("Content-Type", "application/json"),
        ]);
        (client(addr), requests)
    }

    fn request_json(requests: &std::sync::mpsc::Receiver<test_server::Request>) -> Value {
        serde_json::from_slice(&requests.recv().unwrap().body).unwrap()
    }

    #[tokio::test(flavor = "current_thread")]
    async fn tip_slot_requests_finalized() {
        let (client, requests) = rpc("200 OK", r#"{"jsonrpc":"2.0","result":318442917,"id":1}"#);
        assert_eq!(client.tip_slot().await.unwrap(), Slot::new(318_442_917));
        let request = request_json(&requests);
        assert_eq!(request["method"], "getSlot");
        assert_eq!(request["params"], json!([{ "commitment": "finalized" }]));
    }

    #[tokio::test(flavor = "current_thread")]
    async fn cluster_nodes_sends_null_params() {
        let (client, requests) = rpc(
            "200 OK",
            r#"{"jsonrpc":"2.0","result":[{"pubkey":"11111111111111111111111111111111","gossip":"192.0.2.10:8001","rpc":null,"version":"2.2.14","shredVersion":50093}],"id":1}"#,
        );
        let nodes = client.cluster_nodes().await.unwrap();
        assert_eq!(nodes.len(), 1);
        assert_eq!(nodes[0].rpc(), None);
        assert_eq!(nodes[0].shred_version(), Some(50093));
        let request = request_json(&requests);
        assert_eq!(request["method"], "getClusterNodes");
        assert_eq!(request["params"], Value::Null);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn slot_time_sums_samples() {
        let (client, requests) = rpc(
            "200 OK",
            r#"{"jsonrpc":"2.0","result":[{"slot":2,"numTransactions":1,"numSlots":150,"samplePeriodSecs":60},{"slot":1,"numTransactions":1,"numSlots":148,"samplePeriodSecs":60}],"id":1}"#,
        );
        let slot_time = client.slot_time().await.unwrap().unwrap();
        assert_eq!(slot_time.millis(), 402);
        let request = request_json(&requests);
        assert_eq!(request["method"], "getRecentPerformanceSamples");
        assert_eq!(request["params"], json!([60]));
    }

    #[tokio::test(flavor = "current_thread")]
    async fn identity_sends_null_params() {
        let (client, requests) = rpc(
            "200 OK",
            r#"{"jsonrpc":"2.0","result":{"identity":"11111111111111111111111111111111"},"id":1}"#,
        );
        assert_eq!(
            client.identity().await.unwrap(),
            "11111111111111111111111111111111"
        );
        let request = request_json(&requests);
        assert_eq!(request["method"], "getIdentity");
        assert_eq!(request["params"], Value::Null);
    }

    fn client(addr: std::net::SocketAddr) -> RpcClient {
        RpcClient::new(
            reqwest::Client::new(),
            format!("http://{addr}/"),
            Duration::from_secs(5),
        )
    }

    fn rate_limited() -> Route {
        Route::new("/", "429 Too Many Requests", "Too Many Requests").header("Retry-After", "0")
    }

    /// Requests received; each is reported after its response is written.
    fn count(requests: &std::sync::mpsc::Receiver<test_server::Request>) -> usize {
        std::iter::from_fn(|| requests.recv_timeout(Duration::from_millis(500)).ok()).count()
    }

    #[tokio::test(flavor = "current_thread")]
    async fn rate_limit_is_retried() {
        let (addr, requests) = test_server::start(vec![
            rate_limited().once(),
            Route::new("/", "200 OK", r#"{"jsonrpc":"2.0","result":7,"id":1}"#),
        ]);
        assert_eq!(client(addr).tip_slot().await.unwrap(), Slot::new(7));
        assert_eq!(count(&requests), 2);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn rate_limit_reports_status_after_five_retries() {
        let (addr, requests) = test_server::start(vec![rate_limited()]);
        let err = client(addr).tip_slot().await.unwrap_err();
        assert!(matches!(err, ClusterSourceError::HttpStatus(429)));
        assert_eq!(count(&requests), 6);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn oversized_response_is_invalid() {
        // Valid JSON padded past the limit: only the size check rejects it.
        let mut body = br#"{"jsonrpc":"2.0","result":[],"id":1}"#.to_vec();
        body.resize(MAX_RESPONSE_BYTES + 1, b' ');
        let (addr, _requests) = test_server::start(vec![Route::new("/", "200 OK", body)]);
        let err = client(addr).cluster_nodes().await.unwrap_err();
        assert!(matches!(err, ClusterSourceError::InvalidResponse(_)));
    }
}
