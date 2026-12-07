//! Cluster state from the first `--rpc` URL that answers.

use std::time::{SystemTime, UNIX_EPOCH};

use crate::error::Error;
use crate::selection::SlotTime;
use crate::snapshot::Slot;
use crate::source::{ClusterNode, ClusterSource, ClusterSourceError};

pub struct ClusterState {
    pub url: String,
    pub tip: Slot,
    pub tip_queried_at_unix_ms: u64,
    pub identity: String,
    pub nodes: Vec<ClusterNode>,
    pub slot_time: Option<SlotTime>,
}

/// Tries each source in order; a failure of tip, identity, or nodes moves
/// to the next source. Slot time comes from the source that answered, else
/// from the first later source whose `getRecentPerformanceSamples` succeeds;
/// `None` when every one fails.
pub async fn query<C: ClusterSource + Sync>(
    sources: &[(String, C)],
) -> Result<ClusterState, Error> {
    let mut last = None;
    for (index, (url, source)) in sources.iter().enumerate() {
        match query_one(url, source).await {
            Ok(mut state) => {
                state.slot_time = slot_time(&sources[index..]).await;
                return Ok(state);
            }
            Err(err) => {
                tracing::warn!(
                    url,
                    error = &err as &dyn std::error::Error,
                    "cluster RPC failed"
                );
                last = Some((url.clone(), err));
            }
        }
    }
    let (url, err) = last.unwrap_or_else(|| {
        (
            String::new(),
            ClusterSourceError::InvalidResponse("no RPC URL".into()),
        )
    });
    Err(Error::RpcUnreachable {
        url,
        source: Box::new(err),
    })
}

async fn query_one<C: ClusterSource + Sync>(
    url: &str,
    source: &C,
) -> Result<ClusterState, ClusterSourceError> {
    let tip = source.tip_slot().await?;
    let tip_queried_at_unix_ms = unix_ms();
    let identity = source.identity().await?;
    let nodes = source.cluster_nodes().await?;
    Ok(ClusterState {
        url: url.to_owned(),
        tip,
        tip_queried_at_unix_ms,
        identity,
        nodes,
        slot_time: None,
    })
}

/// First successful `getRecentPerformanceSamples` of `sources`, in order.
async fn slot_time<C: ClusterSource + Sync>(sources: &[(String, C)]) -> Option<SlotTime> {
    for (url, source) in sources {
        match source.slot_time().await {
            Ok(Some(slot_time)) => return Some(slot_time),
            Ok(None) => {
                tracing::warn!(
                    url,
                    "performance samples hold no slots or no time; peers ordered by slots behind"
                );
                return None;
            }
            Err(err) => tracing::warn!(
                url,
                error = &err as &dyn std::error::Error,
                "getRecentPerformanceSamples failed"
            ),
        }
    }
    tracing::warn!("no performance samples; peers ordered by slots behind");
    None
}

pub fn unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

#[cfg(test)]
mod tests {
    use super::super::fake_cluster::FakeCluster;
    use super::*;

    #[tokio::test(flavor = "current_thread")]
    async fn slot_time_fails_over_to_the_next_url() {
        let first = FakeCluster {
            fail_slot_time: true,
            ..FakeCluster::new(1000, "rpc", Vec::new())
        };
        let second = FakeCluster::new(2000, "other", Vec::new());
        let sources = [
            ("http://a".to_owned(), first),
            ("http://b".to_owned(), second),
        ];
        let state = query(&sources).await.unwrap();
        assert_eq!(state.url, "http://a");
        assert_eq!(state.tip, Slot::new(1000));
        assert_eq!(state.slot_time.map(SlotTime::millis), Some(400));
    }
}
