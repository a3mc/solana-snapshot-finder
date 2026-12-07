//! `--exclude-peer` and `--exclude-snapshot` matchers.

use std::net::{IpAddr, SocketAddr};
use std::str::FromStr;

use super::node::Node;
use crate::snapshot::{Slot, SnapshotHash};

/// Text that is not an exclusion.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("invalid exclusion `{0}`")]
pub struct InvalidExclusion(String);

/// `--exclude-peer <IP[:PORT]|PUBKEY>`.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum PeerExclusion {
    /// Any port on this address.
    Ip(IpAddr),
    /// This address and port.
    Addr(SocketAddr),
    /// Node identity pubkey, base58.
    Identity(String),
}

impl PeerExclusion {
    /// Matches against the probed RPC address or the identity.
    pub(crate) fn matches(&self, node: &Node) -> bool {
        match self {
            Self::Ip(ip) => node.rpc_addr().ip() == *ip,
            Self::Addr(addr) => node.rpc_addr() == *addr,
            Self::Identity(identity) => node.identity() == identity,
        }
    }
}

/// `IP:PORT`, then `IP`, then a base58 32-byte pubkey.
impl FromStr for PeerExclusion {
    type Err = InvalidExclusion;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        if let Ok(addr) = text.parse() {
            return Ok(Self::Addr(addr));
        }
        if let Ok(ip) = text.parse() {
            return Ok(Self::Ip(ip));
        }
        // A pubkey has the base58 32-byte form of a snapshot hash.
        text.parse::<SnapshotHash>()
            .map(|_| Self::Identity(text.to_owned()))
            .map_err(|_| InvalidExclusion(text.to_owned()))
    }
}

/// `--exclude-snapshot <SLOT|HASH>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum SnapshotExclusion {
    /// Archives at this slot.
    Slot(Slot),
    /// Archives with this hash.
    Hash(SnapshotHash),
}

impl SnapshotExclusion {
    pub(crate) fn matches(self, slot: Slot, hash: SnapshotHash) -> bool {
        match self {
            Self::Slot(excluded) => excluded == slot,
            Self::Hash(excluded) => excluded == hash,
        }
    }
}

/// Decimal digits that fit a `u64`, as Agave archive name slots, then a
/// base58 hash.
impl FromStr for SnapshotExclusion {
    type Err = InvalidExclusion;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        if text.bytes().all(|b| b.is_ascii_digit())
            && let Ok(slot) = text.parse()
        {
            return Ok(Self::Slot(Slot::new(slot)));
        }
        text.parse()
            .map(Self::Hash)
            .map_err(|_| InvalidExclusion(text.to_owned()))
    }
}

#[cfg(test)]
mod tests {
    use super::super::candidate::fixture::node;
    use super::*;

    #[test]
    fn peer_matches_ip_addr_or_identity() {
        let peer = node("node-a");
        let ip: IpAddr = "192.0.2.10".parse().unwrap();
        assert!(PeerExclusion::Ip(ip).matches(&peer));
        assert!(PeerExclusion::Addr("192.0.2.10:8899".parse().unwrap()).matches(&peer));
        assert!(!PeerExclusion::Addr("192.0.2.10:8900".parse().unwrap()).matches(&peer));
        assert!(PeerExclusion::Identity("node-a".to_owned()).matches(&peer));
        assert!(!PeerExclusion::Identity("node-b".to_owned()).matches(&peer));
    }

    #[test]
    fn snapshot_matches_slot_or_hash() {
        let hash_1 = SnapshotHash::new([1; 32]);
        assert!(SnapshotExclusion::Slot(Slot::new(5)).matches(Slot::new(5), hash_1));
        assert!(SnapshotExclusion::Hash(hash_1).matches(Slot::new(6), hash_1));
        assert!(!SnapshotExclusion::Hash(SnapshotHash::new([2; 32])).matches(Slot::new(5), hash_1));
    }

    #[test]
    fn parses_flag_text() {
        let pubkey = SnapshotHash::new([3; 32]).to_string();
        assert_eq!(
            "192.0.2.1:8899".parse(),
            Ok(PeerExclusion::Addr("192.0.2.1:8899".parse().unwrap()))
        );
        assert_eq!(
            "192.0.2.1".parse(),
            Ok(PeerExclusion::Ip("192.0.2.1".parse().unwrap()))
        );
        assert_eq!(pubkey.parse(), Ok(PeerExclusion::Identity(pubkey.clone())));
        assert!("not-a-key".parse::<PeerExclusion>().is_err());

        assert_eq!("123".parse(), Ok(SnapshotExclusion::Slot(Slot::new(123))));
        assert_eq!(
            pubkey.parse(),
            Ok(SnapshotExclusion::Hash(SnapshotHash::new([3; 32])))
        );
        assert!("-1".parse::<SnapshotExclusion>().is_err());
    }

    #[test]
    fn all_digit_text_over_u64_is_a_hash() {
        assert_eq!(
            "1".repeat(32).parse(),
            Ok(SnapshotExclusion::Hash(SnapshotHash::new([0; 32])))
        );
        assert!("18446744073709551616".parse::<SnapshotExclusion>().is_err());
    }
}
