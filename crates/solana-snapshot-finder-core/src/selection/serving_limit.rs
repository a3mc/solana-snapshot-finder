//! Agave snapshot serving limit.
//!
//! Agave `rpc/src/rpc_service.rs` stops a snapshot transfer after
//! max(snapshot interval x slot time, fallback). The serving node's interval
//! is not published, so the fallback is the known limit.

/// `FALLBACK_FULL_SNAPSHOT_TIMEOUT_SECS`.
const FULL_LIMIT_SECS: u64 = 12_000;
/// `FALLBACK_INCREMENTAL_SNAPSHOT_TIMEOUT_SECS`.
const INCREMENTAL_LIMIT_SECS: u64 = 250;

use std::time::Duration;

/// Kind of the archive a peer would transfer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArchiveKind {
    Full,
    Incremental,
}

/// Transfer time after which Agave stops serving an archive of `kind`.
pub const fn serving_limit(kind: ArchiveKind) -> Duration {
    Duration::from_secs(match kind {
        ArchiveKind::Full => FULL_LIMIT_SECS,
        ArchiveKind::Incremental => INCREMENTAL_LIMIT_SECS,
    })
}

/// Whether `bytes` at `throughput_bps` finish within the limit for `kind`.
pub fn within_serving_limit(kind: ArchiveKind, bytes: u64, throughput_bps: u64) -> bool {
    let limit = serving_limit(kind).as_secs();
    u128::from(bytes) <= u128::from(throughput_bps) * u128::from(limit)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_limit_is_12000_secs() {
        assert!(within_serving_limit(ArchiveKind::Full, 12_000, 1));
        assert!(!within_serving_limit(ArchiveKind::Full, 12_001, 1));
    }

    #[test]
    fn incremental_limit_is_250_secs() {
        assert!(within_serving_limit(ArchiveKind::Incremental, 250, 1));
        assert!(!within_serving_limit(ArchiveKind::Incremental, 251, 1));
    }
}
