//! Exit codes of `docs/OUTPUT.md`.

use solana_snapshot_finder_core::{Error, Outcome};

/// Ctrl-C.
pub const INTERRUPTED: u8 = 130;
/// Internal error; also an `Outcome` this binary does not know.
pub const INTERNAL: u8 = 1;

pub const fn for_outcome(outcome: Outcome) -> u8 {
    match outcome {
        Outcome::Downloaded | Outcome::Found | Outcome::LocalSnapshotFresh => 0,
        Outcome::NoMatch => 3,
        Outcome::VerificationFailed => 5,
        Outcome::DownloadFailed => 6,
        _ => INTERNAL,
    }
}

pub fn for_error(err: &Error) -> u8 {
    match err.kind() {
        "rpc_unreachable" | "shred_version_unknown" => 4,
        "snapshot_dir" => 7,
        _ => INTERNAL,
    }
}
