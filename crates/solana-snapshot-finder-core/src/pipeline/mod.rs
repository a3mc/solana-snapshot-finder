//! Run stages: discover, select, verify, fetch (`docs/CLI.md`).
//!
//! Reaches the network only through the `source` traits, as generics; reads
//! local archives through `local`. Does not import `rpc` or `peer`.

mod cluster_state;
mod discover;
#[cfg(test)]
mod fake_cluster;
#[cfg(test)]
mod fake_peer;
mod fetch;
mod incremental;
mod probe_set;
mod search;
mod select;

pub use search::{SearchSettings, search};
pub use select::SpeedSettings;
