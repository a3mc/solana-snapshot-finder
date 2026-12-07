//! `FakeCluster`: `ClusterSource` with fixed answers, or failing from the
//! N-th `getSlot` call, for pipeline tests.

use std::future::{Future, ready};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::selection::SlotTime;
use crate::snapshot::Slot;
use crate::source::{ClusterNode, ClusterSource, ClusterSourceError};

#[derive(Debug, Clone)]
pub struct FakeCluster {
    pub fail: bool,
    /// `getSlot` call (1-based) from which every `getSlot` fails.
    pub fail_from_tip_call: Option<usize>,
    /// Only `getRecentPerformanceSamples` fails.
    pub fail_slot_time: bool,
    pub tip: u64,
    pub identity: String,
    pub nodes: Vec<ClusterNode>,
    /// `getSlot` calls.
    pub tip_calls: Arc<AtomicUsize>,
}

impl FakeCluster {
    pub fn new(tip: u64, identity: &str, nodes: Vec<ClusterNode>) -> Self {
        Self {
            fail: false,
            fail_from_tip_call: None,
            fail_slot_time: false,
            tip,
            identity: identity.to_owned(),
            nodes,
            tip_calls: Arc::default(),
        }
    }

    fn answer<T>(&self, value: T) -> impl Future<Output = Result<T, ClusterSourceError>> + Send
    where
        T: Send,
    {
        ready(if self.fail {
            Err(ClusterSourceError::HttpStatus(503))
        } else {
            Ok(value)
        })
    }
}

impl ClusterSource for FakeCluster {
    fn tip_slot(&self) -> impl Future<Output = Result<Slot, ClusterSourceError>> + Send {
        let call = self.tip_calls.fetch_add(1, Ordering::Relaxed) + 1;
        let failing = self.fail_from_tip_call.is_some_and(|from| call >= from);
        let answer = self.answer(Slot::new(self.tip));
        async move {
            if failing {
                Err(ClusterSourceError::HttpStatus(429))
            } else {
                answer.await
            }
        }
    }

    fn identity(&self) -> impl Future<Output = Result<String, ClusterSourceError>> + Send {
        self.answer(self.identity.clone())
    }

    fn cluster_nodes(
        &self,
    ) -> impl Future<Output = Result<Vec<ClusterNode>, ClusterSourceError>> + Send {
        self.answer(self.nodes.clone())
    }

    fn slot_time(
        &self,
    ) -> impl Future<Output = Result<Option<SlotTime>, ClusterSourceError>> + Send {
        let answer = self.answer(SlotTime::from_samples([(150, 60)]));
        let failing = self.fail_slot_time;
        async move {
            if failing {
                Err(ClusterSourceError::HttpStatus(500))
            } else {
                answer.await
            }
        }
    }
}
