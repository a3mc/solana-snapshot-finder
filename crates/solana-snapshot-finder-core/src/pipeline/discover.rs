//! Discover: probe the RPC address of every gossip node for its snapshot
//! redirects.

use std::collections::HashSet;
use std::net::SocketAddr;
use std::num::NonZeroUsize;

use super::probe_set::probe_all;
use crate::progress::{Event, Phase, Progress};
use crate::report::{Discovery, SkipCause};
use crate::selection::{Candidate, Node, RpcSource};
use crate::source::{ClusterNode, PeerClient};

/// Probe settings from `Config`.
#[derive(Debug, Clone, Copy)]
pub struct DiscoverSettings {
    /// `--expected-shred-version`, else `cluster_shred_version`.
    pub shred_version: u16,
    /// `--private-rpc-port`; `None` with `--no-private-rpc`.
    pub private_rpc_port: Option<u16>,
    /// `--concurrency`.
    pub concurrency: NonZeroUsize,
}

/// Candidates in probe completion order, and the discovery counts.
pub async fn discover<P>(
    client: &P,
    nodes: &[ClusterNode],
    settings: DiscoverSettings,
    progress: &impl Progress,
) -> (Vec<Candidate>, Discovery)
where
    P: PeerClient + Clone + Send + Sync + 'static,
{
    let mut discovery = Discovery::new(nodes.len() as u64);
    let targets = targets(nodes, settings, &mut discovery);
    let private = targets
        .iter()
        .filter(|n| n.rpc_source() == RpcSource::PrivateRpc)
        .count();
    discovery.set_probed(targets.len() as u64, private as u64);

    progress.event(Event::PhaseStarted(Phase::Discover));
    let total = targets.len() as u64;
    let mut done: u64 = 0;
    let mut candidates = Vec::new();
    probe_all(client, targets, settings.concurrency, |node, result| {
        match result {
            Ok(probe) => candidates.push(Candidate::new(
                node,
                probe.full().clone(),
                probe.incremental().cloned(),
                probe.latency(),
            )),
            Err(err) => {
                tracing::debug!(identity = node.identity(), addr = %node.rpc_addr(), error = &err as &dyn std::error::Error, "probe failed");
                discovery.skip(SkipCause::from_probe_error(&err));
            }
        }
        done += 1;
        progress.event(Event::ItemsDone { done, total });
    })
    .await;
    progress.event(Event::PhaseFinished(Phase::Discover));
    (candidates, discovery)
}

/// Shred version of the RPC node `identity` in `nodes`. Agave without
/// `--expected-shred-version` uses the entrypoint's shred version
/// (`validator/src/commands/run/execute.rs`, `get_cluster_shred_version`);
/// the RPC node takes that role here.
pub fn cluster_shred_version(nodes: &[ClusterNode], identity: &str) -> Option<u16> {
    nodes
        .iter()
        .find(|node| node.identity() == identity)
        .and_then(ClusterNode::shred_version)
}

/// Published RPC addresses first, then gossip IP with the private RPC port.
/// Each address is probed once.
fn targets(
    nodes: &[ClusterNode],
    settings: DiscoverSettings,
    discovery: &mut Discovery,
) -> Vec<Node> {
    let mut seen = HashSet::new();
    let mut targets = Vec::new();
    let mut without_rpc = Vec::new();
    for node in nodes {
        if node.shred_version() != Some(settings.shred_version) {
            tracing::debug!(identity = node.identity(), shred_version = ?node.shred_version(), expected = settings.shred_version, "node skipped: shred version");
            discovery.skip(SkipCause::ShredVersion);
        } else if let Some(rpc) = node.rpc() {
            push_unique(
                &mut seen,
                &mut targets,
                node,
                rpc,
                RpcSource::Gossip,
                discovery,
            );
        } else {
            without_rpc.push(node);
        }
    }
    for node in without_rpc {
        let private = settings
            .private_rpc_port
            .zip(node.gossip())
            .map(|(port, gossip)| SocketAddr::new(gossip.ip(), port));
        if let Some(addr) = private {
            push_unique(
                &mut seen,
                &mut targets,
                node,
                addr,
                RpcSource::PrivateRpc,
                discovery,
            );
        } else {
            tracing::debug!(identity = node.identity(), "node skipped: no RPC address");
            discovery.skip(SkipCause::NoRpcPort);
        }
    }
    targets
}

fn push_unique(
    seen: &mut HashSet<SocketAddr>,
    targets: &mut Vec<Node>,
    node: &ClusterNode,
    addr: SocketAddr,
    source: RpcSource,
    discovery: &mut Discovery,
) {
    if seen.insert(addr) {
        targets.push(Node::new(
            node.identity().to_owned(),
            addr,
            source,
            node.version().map(str::to_owned),
        ));
    } else {
        tracing::debug!(identity = node.identity(), %addr, "node skipped: address already probed");
        discovery.skip(SkipCause::DuplicateAddr);
    }
}

#[cfg(test)]
mod tests {
    use super::super::fake_peer::{Fail, FakePeers, Peer};
    use super::*;
    use crate::selection::fixture::{full, hash, incremental};

    fn node(identity: &str, gossip: &str, rpc: Option<&str>, shred: u16) -> ClusterNode {
        ClusterNode::new(
            identity.to_owned(),
            Some(gossip.parse().unwrap()),
            rpc.map(|r| r.parse().unwrap()),
            Some("2.2.14".to_owned()),
            Some(shred),
        )
    }

    fn settings(private_rpc_port: Option<u16>) -> DiscoverSettings {
        DiscoverSettings {
            shred_version: 1,
            private_rpc_port,
            concurrency: NonZeroUsize::new(2).unwrap(),
        }
    }

    fn counts(discovery: &Discovery) -> serde_json::Value {
        serde_json::to_value(discovery).unwrap()
    }

    #[tokio::test(flavor = "current_thread")]
    async fn probes_published_and_private_addresses_once() {
        let full = full(100, &hash(1));
        let incremental = incremental(100, 150, &hash(2));
        let peers = FakePeers::new([
            (
                "192.0.2.1:8899",
                Peer::serving(&full, Some(&incremental), 5),
            ),
            ("192.0.2.2:8899", Peer::serving(&full, None, 7)),
            ("192.0.2.3:8899", Peer::failing(Fail::Refused)),
            ("192.0.2.4:8899", Peer::failing(Fail::NotFound)),
            ("192.0.2.5:8899", Peer::failing(Fail::Status(500))),
            ("192.0.2.6:8899", Peer::failing(Fail::BadLocation)),
        ]);
        let nodes = [
            node("a", "192.0.2.1:8001", Some("192.0.2.1:8899"), 1),
            // Private RPC on the same address as `a`'s published one.
            node("b", "192.0.2.1:8002", None, 1),
            node("c", "192.0.2.2:8001", None, 1),
            node("d", "192.0.2.3:8001", Some("192.0.2.3:8899"), 1),
            node("e", "192.0.2.4:8001", Some("192.0.2.4:8899"), 1),
            node("f", "192.0.2.5:8001", Some("192.0.2.5:8899"), 1),
            node("g", "192.0.2.6:8001", Some("192.0.2.6:8899"), 1),
            node("h", "192.0.2.7:8001", Some("192.0.2.7:8899"), 1),
            node("i", "192.0.2.8:8001", Some("192.0.2.8:8899"), 2),
        ];
        let (mut candidates, discovery) = discover(&peers, &nodes, settings(Some(8899)), &()).await;

        candidates.sort_by(|a, b| a.node().identity().cmp(b.node().identity()));
        let identities: Vec<_> = candidates.iter().map(|c| c.node().identity()).collect();
        assert_eq!(identities, ["a", "c"]);
        assert_eq!(candidates[0].node().rpc_source(), RpcSource::Gossip);
        assert!(candidates[0].incremental().is_some());
        assert_eq!(candidates[1].node().rpc_source(), RpcSource::PrivateRpc);
        assert_eq!(peers.probe_calls("192.0.2.1:8899"), 1);
        assert_eq!(peers.probe_calls("192.0.2.8:8899"), 0);

        let json = counts(&discovery);
        assert_eq!(json["nodes_in_gossip"], 9);
        assert_eq!(json["nodes_probed"], 7);
        assert_eq!(json["nodes_probed_private_rpc"], 1);
        let skipped = &json["skipped"];
        assert_eq!(skipped["shred_version"], 1);
        assert_eq!(skipped["duplicate_addr"], 1);
        assert_eq!(skipped["unreachable"], 1);
        assert_eq!(skipped["no_snapshot"], 1);
        assert_eq!(skipped["http_status"], 1);
        assert_eq!(skipped["invalid_response"], 1);
        assert_eq!(skipped["timeout"], 1);
        assert_eq!(skipped["no_rpc_port"], 0);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn no_private_rpc_counts_nodes_without_rpc() {
        let peers = FakePeers::new([]);
        let nodes = [node("a", "192.0.2.1:8001", None, 1)];
        let (candidates, discovery) = discover(&peers, &nodes, settings(None), &()).await;
        assert_eq!(candidates, []);
        assert_eq!(counts(&discovery)["skipped"]["no_rpc_port"], 1);
        assert_eq!(counts(&discovery)["nodes_probed"], 0);
    }

    #[test]
    fn cluster_shred_version_is_the_rpc_node_s() {
        let nodes = [
            node("a", "192.0.2.1:8001", None, 7),
            node("rpc", "192.0.2.2:8001", None, 9),
        ];
        assert_eq!(cluster_shred_version(&nodes, "rpc"), Some(9));
        assert_eq!(cluster_shred_version(&nodes, "absent"), None);
    }
}
