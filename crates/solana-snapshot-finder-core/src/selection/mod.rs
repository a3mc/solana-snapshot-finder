//! Candidate selection: filters, speed-test order, score, agreement count.
//!
//! Pure functions over probe results; performs no I/O. Depends on `snapshot`.

mod agreement;
mod candidate;
mod exclusion;
mod filter;
mod node;
mod order;
mod score;
mod serving_limit;
mod slot_time;

pub use agreement::peers_serving;
pub use candidate::Candidate;
#[cfg(test)]
pub use candidate::fixture;
pub use exclusion::{InvalidExclusion, PeerExclusion, SnapshotExclusion};
pub use filter::{Filters, SkipReason, SlotTarget};
pub use node::{Node, RpcSource};
pub use order::sort_for_speed_test;
pub use score::{SelectionKey, score};
pub use serving_limit::{ArchiveKind, serving_limit, within_serving_limit};
pub use slot_time::SlotTime;
