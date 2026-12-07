//! `Candidate`: a node that answered the snapshot redirect probe.

use std::time::Duration;

use super::node::Node;
use crate::snapshot::{FullSnapshotArchive, IncrementalSnapshotArchive, Slot};

/// A node serving a full snapshot archive, and optionally an incremental one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    node: Node,
    full: FullSnapshotArchive,
    incremental: Option<IncrementalSnapshotArchive>,
    probe_latency: Duration,
}

impl Candidate {
    pub const fn new(
        node: Node,
        full: FullSnapshotArchive,
        incremental: Option<IncrementalSnapshotArchive>,
        probe_latency: Duration,
    ) -> Self {
        Self {
            node,
            full,
            incremental,
            probe_latency,
        }
    }

    pub const fn node(&self) -> &Node {
        &self.node
    }

    pub const fn full(&self) -> &FullSnapshotArchive {
        &self.full
    }

    pub const fn incremental(&self) -> Option<&IncrementalSnapshotArchive> {
        self.incremental.as_ref()
    }

    pub const fn probe_latency(&self) -> Duration {
        self.probe_latency
    }

    /// Slot of the incremental archive if present, otherwise of the full one.
    pub fn snapshot_slot(&self) -> Slot {
        self.incremental
            .as_ref()
            .map_or_else(|| self.full.slot(), IncrementalSnapshotArchive::slot)
    }

    pub fn slots_behind(&self, tip: Slot) -> u64 {
        tip.slots_after(self.snapshot_slot())
    }

    pub fn without_incremental(self) -> Self {
        Self {
            incremental: None,
            ..self
        }
    }
}

#[cfg(test)]
pub mod fixture {
    //! Candidates for selection tests.
    use super::*;
    use crate::selection::node::RpcSource;
    use crate::snapshot::SnapshotHash;

    pub fn hash(byte: u8) -> String {
        SnapshotHash::new([byte; 32]).to_string()
    }

    pub fn full(slot: u64, hash: &str) -> String {
        format!("snapshot-{slot}-{hash}.tar.zst")
    }

    pub fn incremental(base: u64, slot: u64, hash: &str) -> String {
        format!("incremental-snapshot-{base}-{slot}-{hash}.tar.zst")
    }

    pub fn node(identity: &str) -> Node {
        Node::new(
            identity.to_owned(),
            "192.0.2.10:8899".parse().unwrap(),
            RpcSource::Gossip,
            Some("2.2.14".to_owned()),
        )
    }

    /// 20 ms probe latency.
    pub fn candidate(identity: &str, full: &str, incremental: Option<&str>) -> Candidate {
        Candidate::new(
            node(identity),
            full.parse().unwrap(),
            incremental.map(|name| name.parse().unwrap()),
            Duration::from_millis(20),
        )
    }

    pub fn at(identity: &str, addr: &str, full_name: &str, incr: Option<&str>) -> Candidate {
        Candidate::new(
            Node::new(
                identity.to_owned(),
                addr.parse().unwrap(),
                RpcSource::Gossip,
                None,
            ),
            full_name.parse().unwrap(),
            incr.map(|name| name.parse().unwrap()),
            Duration::from_millis(10),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::fixture::*;
    use super::*;

    #[test]
    fn snapshot_slot_prefers_incremental() {
        let with = candidate(
            "a",
            &full(1000, &hash(1)),
            Some(&incremental(1000, 1200, &hash(2))),
        );
        assert_eq!(with.snapshot_slot(), Slot::new(1200));
        assert_eq!(with.slots_behind(Slot::new(1500)), 300);
        let without = with.without_incremental();
        assert_eq!(without.snapshot_slot(), Slot::new(1000));
        assert_eq!(without.slots_behind(Slot::new(1500)), 500);
    }
}
