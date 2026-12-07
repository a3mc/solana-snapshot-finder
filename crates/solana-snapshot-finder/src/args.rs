//! Command-line arguments and environment variables (`docs/CLI.md`), and
//! their conversion to `Config`.

use std::num::{NonZeroU32, NonZeroU64, NonZeroUsize};
use std::path::PathBuf;
use std::time::Duration;

use clap::builder::{StringValueParser, TypedValueParser};
use clap::{Parser, ValueEnum};
use solana_snapshot_finder_core::{Cluster, Config, PeerExclusion, Slot, SnapshotExclusion};

/// `--cluster`.
#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum ClusterArg {
    Mainnet,
    Testnet,
    Devnet,
}

/// `--color`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum ColorArg {
    Auto,
    Always,
    Never,
}

/// Finds and downloads Solana full and incremental snapshots from cluster
/// gossip peers.
#[derive(Debug, Parser)]
#[command(version)]
pub struct Args {
    /// Cluster RPC URL; the next one is used when one fails.
    #[arg(long, env = "SNAPSHOT_FINDER_RPC", value_delimiter = ',')]
    rpc: Vec<String>,
    /// Selects the default --rpc.
    #[arg(
        long,
        env = "SNAPSHOT_FINDER_CLUSTER",
        value_enum,
        default_value = "mainnet"
    )]
    cluster: ClusterArg,
    /// Validator full snapshot archive directory: --full-snapshot-archive-path,
    /// else --snapshots, else --ledger.
    #[arg(
        long,
        env = "SNAPSHOT_FINDER_SNAPSHOT_DIR",
        value_parser = utf8_path()
    )]
    snapshot_dir: PathBuf,
    /// Validator incremental snapshot archive directory:
    /// --incremental-snapshot-archive-path, else --snapshots, else --ledger
    /// [default: --snapshot-dir].
    #[arg(
        long,
        env = "SNAPSHOT_FINDER_INCREMENTAL_SNAPSHOT_DIR",
        value_parser = utf8_path()
    )]
    incremental_snapshot_dir: Option<PathBuf>,
    /// Accept only a snapshot at exactly this slot.
    #[arg(long, env = "SNAPSHOT_FINDER_SLOT")]
    slot: Option<u64>,
    /// Port probed on nodes that publish no RPC address.
    #[arg(long, env = "SNAPSHOT_FINDER_PRIVATE_RPC_PORT", default_value_t = 8899)]
    private_rpc_port: u16,
    /// Probe only RPC addresses published in gossip.
    #[arg(long, env = "SNAPSHOT_FINDER_NO_PRIVATE_RPC")]
    no_private_rpc: bool,
    /// Reject snapshots further than this many slots from the tip; a local
    /// snapshot within it ends the run.
    #[arg(
        long,
        env = "SNAPSHOT_FINDER_MAX_BEHIND",
        value_name = "SLOTS",
        default_value_t = 1300
    )]
    max_behind: u64,
    /// Reject peers whose probe takes longer, in milliseconds.
    #[arg(long, env = "SNAPSHOT_FINDER_MAX_LATENCY", value_name = "MS")]
    max_latency: Option<u64>,
    /// Reject peers slower than this, in bytes per second.
    #[arg(
        long,
        env = "SNAPSHOT_FINDER_MIN_SPEED",
        value_name = "B/S",
        default_value_t = 10_485_760
    )]
    min_speed: u64,
    /// Probe only nodes with this shred version [default: the --rpc node's].
    #[arg(long, env = "SNAPSHOT_FINDER_EXPECTED_SHRED_VERSION")]
    expected_shred_version: Option<u16>,
    /// Skip a peer by IP, IP:PORT, or identity pubkey.
    #[arg(long, env = "SNAPSHOT_FINDER_EXCLUDE_PEER", value_delimiter = ',')]
    exclude_peer: Vec<PeerExclusion>,
    /// Skip an archive by SLOT or HASH.
    #[arg(long, env = "SNAPSHOT_FINDER_EXCLUDE_SNAPSHOT", value_delimiter = ',')]
    exclude_snapshot: Vec<SnapshotExclusion>,
    /// Maximum number of peers speed-tested.
    #[arg(long, env = "SNAPSHOT_FINDER_SPEED_TEST_PEERS", default_value = "15")]
    speed_test_peers: NonZeroUsize,
    /// Measurement time per peer, in seconds.
    #[arg(
        long,
        env = "SNAPSHOT_FINDER_SPEED_TEST_SECS",
        value_name = "S",
        default_value_t = 7
    )]
    speed_test_secs: u64,
    /// Candidates that must serve the selected full archive.
    #[arg(long, env = "SNAPSHOT_FINDER_MIN_AGREEMENT", default_value = "1")]
    min_agreement: NonZeroUsize,
    /// Download rate limit, in bytes per second.
    #[arg(long, env = "SNAPSHOT_FINDER_MAX_RATE", value_name = "B/S")]
    max_rate: Option<NonZeroU64>,
    /// Probes in flight at once.
    #[arg(long, env = "SNAPSHOT_FINDER_CONCURRENCY", default_value = "500")]
    concurrency: NonZeroUsize,
    /// Timeout per probe request, in milliseconds.
    #[arg(
        long,
        env = "SNAPSHOT_FINDER_PROBE_TIMEOUT",
        value_name = "MS",
        default_value_t = 2000
    )]
    probe_timeout: u64,
    /// Timeout per cluster RPC call, in seconds.
    #[arg(
        long,
        env = "SNAPSHOT_FINDER_RPC_TIMEOUT",
        value_name = "S",
        default_value_t = 30
    )]
    rpc_timeout: u64,
    /// Search attempts; the next starts when no peer qualifies or a later
    /// attempt fails.
    #[arg(long, env = "SNAPSHOT_FINDER_ATTEMPTS", default_value = "5")]
    attempts: NonZeroU32,
    /// Wait between attempts, in seconds.
    #[arg(
        long,
        env = "SNAPSHOT_FINDER_RETRY_DELAY",
        value_name = "S",
        default_value_t = 7
    )]
    retry_delay: u64,
    /// Discovery, ranking, speed test, and verification; no download.
    #[arg(long, env = "SNAPSHOT_FINDER_DRY_RUN")]
    dry_run: bool,
    /// Report as one JSON document on stdout.
    #[arg(long, env = "SNAPSHOT_FINDER_JSON")]
    pub json: bool,
    /// Console colors; with auto, a non-empty NO_COLOR turns them off.
    #[arg(
        long,
        env = "SNAPSHOT_FINDER_COLOR",
        value_enum,
        default_value = "auto"
    )]
    pub color: ColorArg,
    /// Print only the final result line.
    #[arg(short, long, env = "SNAPSHOT_FINDER_QUIET")]
    pub quiet: bool,
    /// Logs to stderr: -v info, -vv debug (every skipped peer and why). A
    /// non-empty RUST_LOG overrides.
    #[arg(
        short,
        long,
        env = "SNAPSHOT_FINDER_VERBOSE",
        action = clap::ArgAction::Count
    )]
    pub verbose: u8,
}

/// Paths are UTF-8: the `--json` report holds them as JSON strings.
fn utf8_path() -> impl TypedValueParser<Value = PathBuf> {
    StringValueParser::new().map(PathBuf::from)
}

impl Args {
    pub fn config(&self) -> Config {
        let cluster = match self.cluster {
            ClusterArg::Mainnet => Cluster::Mainnet,
            ClusterArg::Testnet => Cluster::Testnet,
            ClusterArg::Devnet => Cluster::Devnet,
        };
        Config::new(self.snapshot_dir.clone())
            .rpc_urls(self.rpc.clone())
            .cluster(cluster)
            .incremental_snapshot_dir(self.incremental_snapshot_dir.clone())
            .slot(self.slot.map(Slot::new))
            .private_rpc_port((!self.no_private_rpc).then_some(self.private_rpc_port))
            .max_behind(self.max_behind)
            .max_latency(self.max_latency.map(Duration::from_millis))
            .min_speed_bps(self.min_speed)
            .expected_shred_version(self.expected_shred_version)
            .excluded_peers(self.exclude_peer.clone())
            .excluded_snapshots(self.exclude_snapshot.clone())
            .speed_test_peers(self.speed_test_peers)
            .speed_test_duration(Duration::from_secs(self.speed_test_secs))
            .min_agreement(self.min_agreement)
            .max_rate_bps(self.max_rate)
            .concurrency(self.concurrency)
            .probe_timeout(Duration::from_millis(self.probe_timeout))
            .rpc_timeout(Duration::from_secs(self.rpc_timeout))
            .attempts(self.attempts)
            .retry_delay(Duration::from_secs(self.retry_delay))
            .dry_run(self.dry_run)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_repeatable_flags_and_disables_private_rpc() {
        let args = Args::try_parse_from([
            "solana-snapshot-finder",
            "--snapshot-dir",
            "/mnt/ledger",
            "--rpc",
            "http://a,http://b",
            "--exclude-peer",
            "192.0.2.1",
            "--no-private-rpc",
        ])
        .unwrap();
        assert_eq!(args.rpc, ["http://a", "http://b"]);
        assert_eq!(args.exclude_peer.len(), 1);
        assert!(args.no_private_rpc);
    }

    #[test]
    fn version_flag_prints_the_program_version() {
        for flag in ["--version", "-V"] {
            let err = Args::try_parse_from(["solana-snapshot-finder", flag]).unwrap_err();
            assert_eq!(err.kind(), clap::error::ErrorKind::DisplayVersion);
            assert!(err.to_string().contains(env!("CARGO_PKG_VERSION")));
        }
    }

    #[test]
    fn rejects_zero_counts() {
        let result = Args::try_parse_from([
            "solana-snapshot-finder",
            "--snapshot-dir",
            "/mnt/ledger",
            "--concurrency",
            "0",
        ]);
        assert!(result.is_err());
    }

    #[test]
    fn defaults_match_config_new() {
        let args =
            Args::try_parse_from(["solana-snapshot-finder", "--snapshot-dir", "/mnt/ledger"])
                .unwrap();
        assert_eq!(args.config(), Config::new("/mnt/ledger"));
    }

    #[test]
    fn rejects_non_utf8_directories() {
        use std::os::unix::ffi::OsStringExt;
        for flag in ["--snapshot-dir", "--incremental-snapshot-dir"] {
            let dir = std::ffi::OsString::from_vec(b"/tmp/\xff".to_vec());
            let mut argv = vec!["solana-snapshot-finder".into(), flag.into(), dir];
            if flag != "--snapshot-dir" {
                argv.extend(["--snapshot-dir".into(), "/mnt/ledger".into()]);
            }
            let err = Args::try_parse_from(argv).unwrap_err();
            assert_eq!(err.kind(), clap::error::ErrorKind::InvalidUtf8);
        }
    }
}
