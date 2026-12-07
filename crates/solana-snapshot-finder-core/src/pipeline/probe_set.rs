//! Concurrent snapshot redirect probes.

use std::num::NonZeroUsize;

use tokio::task::JoinSet;

use crate::selection::Node;
use crate::source::{PeerClient, PeerError, Probe};

/// Probes every node's RPC address, `concurrency` in flight; `on_result`
/// receives each result in completion order. Spawned probes end when the
/// returned future is dropped.
pub async fn probe_all<P>(
    client: &P,
    nodes: Vec<Node>,
    concurrency: NonZeroUsize,
    mut on_result: impl FnMut(Node, Result<Probe, PeerError>),
) where
    P: PeerClient + Clone + Send + Sync + 'static,
{
    let mut pending = nodes.into_iter();
    let mut in_flight = JoinSet::new();
    loop {
        while in_flight.len() < concurrency.get() {
            let Some(node) = pending.next() else { break };
            let client = client.clone();
            in_flight.spawn(async move {
                let result = client.probe(node.rpc_addr()).await;
                (node, result)
            });
        }
        let Some(joined) = in_flight.join_next().await else {
            break;
        };
        match joined {
            Ok((node, result)) => on_result(node, result),
            Err(err) => {
                if let Ok(panic) = err.try_into_panic() {
                    std::panic::resume_unwind(panic);
                }
            }
        }
    }
}
