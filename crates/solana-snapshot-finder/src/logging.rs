//! `-v` / `RUST_LOG` logs to stderr.

use tracing_subscriber::EnvFilter;

/// `-v` / `-vv`: this tool's events at info / debug, dependencies at warn.
const OWN_INFO: &str = "warn,solana_snapshot_finder=info,solana_snapshot_finder_core=info";
const OWN_DEBUG: &str = "warn,solana_snapshot_finder=debug,solana_snapshot_finder_core=debug";

/// Installs the subscriber when `RUST_LOG` is set and not empty, or
/// `verbose` is non-zero. An empty `RUST_LOG` counts as unset.
pub fn init(verbose: u8, ansi: bool) {
    let rust_log = std::env::var_os("RUST_LOG").is_some_and(|value| !value.is_empty());
    let filter = match EnvFilter::try_from_default_env() {
        Ok(filter) if rust_log => filter,
        _ if verbose == 0 => return,
        _ if verbose == 1 => EnvFilter::new(OWN_INFO),
        _ => EnvFilter::new(OWN_DEBUG),
    };
    // A failed write to stderr is dropped: reporting it would panic in
    // `eprintln!` when stderr is closed.
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .with_ansi(ansi)
        .log_internal_errors(false)
        .init();
}
