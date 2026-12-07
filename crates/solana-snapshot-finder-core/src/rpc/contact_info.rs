//! `getClusterNodes` element: the fields of Agave `RpcContactInfo`
//! (`rpc-client-types/src/response.rs`) that discovery uses.

use std::net::SocketAddr;

use serde::Deserialize;

use crate::source::ClusterNode;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RpcContactInfo {
    pubkey: String,
    gossip: Option<SocketAddr>,
    rpc: Option<SocketAddr>,
    version: Option<String>,
    shred_version: Option<u16>,
}

impl From<RpcContactInfo> for ClusterNode {
    fn from(info: RpcContactInfo) -> Self {
        Self::new(
            info.pubkey,
            info.gossip,
            info.rpc,
            info.version,
            info.shred_version,
        )
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// Element from Agave `rpc/src/rpc.rs`, `test_rpc_get_cluster_nodes`.
    #[test]
    fn parses_agave_cluster_node() {
        let value = json!({
            "pubkey": "11111111111111111111111111111111",
            "gossip": "127.0.0.1:8000",
            "shredVersion": 0u16,
            "tvu": "127.0.0.1:8001",
            "tpu": null,
            "tpuQuic": "127.0.0.1:8009",
            "tpuForwards": null,
            "tpuForwardsQuic": "127.0.0.1:8010",
            "serveRepair": "127.0.0.1:8008",
            "rpc": "127.0.0.1:8899",
            "pubsub": "127.0.0.1:8900",
            "version": "2.2.14",
            "featureSet": 1u32,
            "clientId": "Agave",
        });
        let node = ClusterNode::from(serde_json::from_value::<RpcContactInfo>(value).unwrap());
        assert_eq!(
            node,
            ClusterNode::new(
                "11111111111111111111111111111111".to_owned(),
                Some("127.0.0.1:8000".parse().unwrap()),
                Some("127.0.0.1:8899".parse().unwrap()),
                Some("2.2.14".to_owned()),
                Some(0),
            )
        );
    }

    #[test]
    fn optional_fields_may_be_null() {
        let value = json!({
            "pubkey": "11111111111111111111111111111111",
            "gossip": null,
            "rpc": null,
            "version": null,
            "shredVersion": null,
        });
        let node = ClusterNode::from(serde_json::from_value::<RpcContactInfo>(value).unwrap());
        assert_eq!(node.rpc(), None);
        assert_eq!(node.shred_version(), None);
    }
}
