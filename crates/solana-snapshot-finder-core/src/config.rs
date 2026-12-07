//! `Config`: every setting of a run, with the defaults of `docs/CLI.md`.
//!
//! Converts into the settings of each pipeline stage. Performs no I/O.

use std::num::{NonZeroU32, NonZeroU64, NonZeroUsize};
use std::path::PathBuf;
use std::time::Duration;

use crate::pipeline::{SearchSettings, SpeedSettings};
use crate::selection::{Filters, PeerExclusion, SlotTarget, SnapshotExclusion};
use crate::snapshot::Slot;

/// Conventional JSON-RPC port: `solana-test-validator --rpc-port` default
/// (Agave `validator/src/cli.rs`, `DefaultTestArgs`); `agave-validator
/// --rpc-port` has no default.
const DEFAULT_PRIVATE_RPC_PORT: u16 = 8899;
/// Default of the previous Python tool.
const DEFAULT_MAX_BEHIND_SLOTS: u64 = 1300;
/// Agave validator `--minimal-snapshot-download-speed` default; Agave aborts
/// a running download below it, this tool rejects a peer in the speed test.
const DEFAULT_MIN_SPEED_BPS: u64 = 10_485_760;
const DEFAULT_SPEED_TEST_PEERS: usize = 15;
const DEFAULT_SPEED_TEST_SECS: u64 = 7;
/// Below the systemd default soft limit of 1024 open files.
const DEFAULT_CONCURRENCY: usize = 500;
/// Agave bootstrap `PING_TIMEOUT`, a TCP connect timeout there; here the
/// timeout of each probe request.
const DEFAULT_PROBE_TIMEOUT_MS: u64 = 2000;
/// Agave CLI `DEFAULT_RPC_TIMEOUT_SECONDS`.
const DEFAULT_RPC_TIMEOUT_SECS: u64 = 30;
const DEFAULT_ATTEMPTS: u32 = 5;
const DEFAULT_RETRY_DELAY_SECS: u64 = 7;

/// Cluster whose public RPC is the default `--rpc`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum Cluster {
    /// `https://api.mainnet.solana.com`
    #[default]
    Mainnet,
    /// `https://api.testnet.solana.com`
    Testnet,
    /// `https://api.devnet.solana.com`
    Devnet,
}

impl Cluster {
    /// Public RPC URL, as Agave `normalize_to_url_if_moniker`
    /// (`cli-config/src/config_input.rs`).
    pub const fn rpc_url(self) -> &'static str {
        match self {
            Self::Mainnet => "https://api.mainnet.solana.com",
            Self::Testnet => "https://api.testnet.solana.com",
            Self::Devnet => "https://api.devnet.solana.com",
        }
    }
}

/// Settings of one run. `Config::new` sets every default of `docs/CLI.md`;
/// each setter replaces one value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    rpc_urls: Vec<String>,
    cluster: Cluster,
    snapshot_dir: PathBuf,
    incremental_snapshot_dir: Option<PathBuf>,
    slot: Option<Slot>,
    private_rpc_port: Option<u16>,
    max_behind: u64,
    max_latency: Option<Duration>,
    min_speed_bps: u64,
    expected_shred_version: Option<u16>,
    excluded_peers: Vec<PeerExclusion>,
    excluded_snapshots: Vec<SnapshotExclusion>,
    speed_test_peers: NonZeroUsize,
    speed_test_duration: Duration,
    min_agreement: NonZeroUsize,
    max_rate_bps: Option<NonZeroU64>,
    concurrency: NonZeroUsize,
    probe_timeout: Duration,
    rpc_timeout: Duration,
    attempts: NonZeroU32,
    retry_delay: Duration,
    dry_run: bool,
}

impl Config {
    /// Defaults, with `snapshot_dir` as `--snapshot-dir`: the validator's
    /// full snapshot archive directory (Agave
    /// `validator/src/commands/run/args/snapshot_config.rs`:
    /// `--full-snapshot-archive-path`, else `--snapshots`, else `--ledger`).
    pub fn new(snapshot_dir: impl Into<PathBuf>) -> Self {
        Self {
            rpc_urls: Vec::new(),
            cluster: Cluster::default(),
            snapshot_dir: snapshot_dir.into(),
            incremental_snapshot_dir: None,
            slot: None,
            private_rpc_port: Some(DEFAULT_PRIVATE_RPC_PORT),
            max_behind: DEFAULT_MAX_BEHIND_SLOTS,
            max_latency: None,
            min_speed_bps: DEFAULT_MIN_SPEED_BPS,
            expected_shred_version: None,
            excluded_peers: Vec::new(),
            excluded_snapshots: Vec::new(),
            speed_test_peers: NonZeroUsize::new(DEFAULT_SPEED_TEST_PEERS)
                .unwrap_or(NonZeroUsize::MIN),
            speed_test_duration: Duration::from_secs(DEFAULT_SPEED_TEST_SECS),
            min_agreement: NonZeroUsize::MIN,
            max_rate_bps: None,
            concurrency: NonZeroUsize::new(DEFAULT_CONCURRENCY).unwrap_or(NonZeroUsize::MIN),
            probe_timeout: Duration::from_millis(DEFAULT_PROBE_TIMEOUT_MS),
            rpc_timeout: Duration::from_secs(DEFAULT_RPC_TIMEOUT_SECS),
            attempts: NonZeroU32::new(DEFAULT_ATTEMPTS).unwrap_or(NonZeroU32::MIN),
            retry_delay: Duration::from_secs(DEFAULT_RETRY_DELAY_SECS),
            dry_run: false,
        }
    }

    /// `--rpc`, in failover order. Empty: the `--cluster` public RPC.
    #[must_use]
    pub fn rpc_urls(mut self, urls: Vec<String>) -> Self {
        self.rpc_urls = urls;
        self
    }

    /// `--cluster`.
    #[must_use]
    pub const fn cluster(mut self, cluster: Cluster) -> Self {
        self.cluster = cluster;
        self
    }

    /// `--incremental-snapshot-dir`: the validator's incremental snapshot
    /// archive directory (`--incremental-snapshot-archive-path`, else
    /// `--snapshots`, else `--ledger`). `None`: `--snapshot-dir`.
    #[must_use]
    pub fn incremental_snapshot_dir(mut self, dir: Option<PathBuf>) -> Self {
        self.incremental_snapshot_dir = dir;
        self
    }

    /// `--slot`. Disables `max_behind`.
    #[must_use]
    pub const fn slot(mut self, slot: Option<Slot>) -> Self {
        self.slot = slot;
        self
    }

    /// `--private-rpc-port`; `None`: `--no-private-rpc`.
    #[must_use]
    pub const fn private_rpc_port(mut self, port: Option<u16>) -> Self {
        self.private_rpc_port = port;
        self
    }

    /// `--max-behind`: for peers and for the local snapshot.
    #[must_use]
    pub const fn max_behind(mut self, slots: u64) -> Self {
        self.max_behind = slots;
        self
    }

    /// `--max-latency`.
    #[must_use]
    pub const fn max_latency(mut self, latency: Option<Duration>) -> Self {
        self.max_latency = latency;
        self
    }

    /// `--min-speed`.
    #[must_use]
    pub const fn min_speed_bps(mut self, bps: u64) -> Self {
        self.min_speed_bps = bps;
        self
    }

    /// `--expected-shred-version`. `None`: the `--rpc` node's.
    #[must_use]
    pub const fn expected_shred_version(mut self, version: Option<u16>) -> Self {
        self.expected_shred_version = version;
        self
    }

    /// `--exclude-peer`.
    #[must_use]
    pub fn excluded_peers(mut self, peers: Vec<PeerExclusion>) -> Self {
        self.excluded_peers = peers;
        self
    }

    /// `--exclude-snapshot`.
    #[must_use]
    pub fn excluded_snapshots(mut self, snapshots: Vec<SnapshotExclusion>) -> Self {
        self.excluded_snapshots = snapshots;
        self
    }

    /// `--speed-test-peers`.
    #[must_use]
    pub const fn speed_test_peers(mut self, peers: NonZeroUsize) -> Self {
        self.speed_test_peers = peers;
        self
    }

    /// `--speed-test-secs`.
    #[must_use]
    pub const fn speed_test_duration(mut self, duration: Duration) -> Self {
        self.speed_test_duration = duration;
        self
    }

    /// `--min-agreement`.
    #[must_use]
    pub const fn min_agreement(mut self, peers: NonZeroUsize) -> Self {
        self.min_agreement = peers;
        self
    }

    /// `--max-rate`.
    #[must_use]
    pub const fn max_rate_bps(mut self, bps: Option<NonZeroU64>) -> Self {
        self.max_rate_bps = bps;
        self
    }

    /// `--concurrency`.
    #[must_use]
    pub const fn concurrency(mut self, probes: NonZeroUsize) -> Self {
        self.concurrency = probes;
        self
    }

    /// `--probe-timeout`.
    #[must_use]
    pub const fn probe_timeout(mut self, timeout: Duration) -> Self {
        self.probe_timeout = timeout;
        self
    }

    /// `--rpc-timeout`.
    #[must_use]
    pub const fn rpc_timeout(mut self, timeout: Duration) -> Self {
        self.rpc_timeout = timeout;
        self
    }

    /// `--attempts`.
    #[must_use]
    pub const fn attempts(mut self, attempts: NonZeroU32) -> Self {
        self.attempts = attempts;
        self
    }

    /// `--retry-delay`.
    #[must_use]
    pub const fn retry_delay(mut self, delay: Duration) -> Self {
        self.retry_delay = delay;
        self
    }

    /// `--dry-run`.
    #[must_use]
    pub const fn dry_run(mut self, dry_run: bool) -> Self {
        self.dry_run = dry_run;
        self
    }

    pub(crate) fn rpc_url_list(&self) -> Vec<String> {
        if self.rpc_urls.is_empty() {
            vec![self.cluster.rpc_url().to_owned()]
        } else {
            self.rpc_urls.clone()
        }
    }

    pub(crate) fn search_settings(&self) -> SearchSettings {
        let target = self
            .slot
            .map_or(SlotTarget::MaxBehind(self.max_behind), SlotTarget::Exact);
        SearchSettings {
            filters: Filters::new(
                target,
                self.max_latency,
                self.excluded_peers.clone(),
                self.excluded_snapshots.clone(),
            ),
            shred_version: self.expected_shred_version,
            private_rpc_port: self.private_rpc_port,
            concurrency: self.concurrency,
            speed: SpeedSettings {
                peers: self.speed_test_peers,
                duration: self.speed_test_duration,
                min_speed_bps: self.min_speed_bps,
                max_rate_bps: self.max_rate_bps,
            },
            min_agreement: self.min_agreement,
            full_dir: self.snapshot_dir.clone(),
            incremental_dir: self
                .incremental_snapshot_dir
                .clone()
                .unwrap_or_else(|| self.snapshot_dir.clone()),
            attempts: self.attempts,
            retry_delay: self.retry_delay,
            dry_run: self.dry_run,
        }
    }

    pub(crate) const fn rpc_timeout_duration(&self) -> Duration {
        self.rpc_timeout
    }

    pub(crate) const fn probe_timeout_duration(&self) -> Duration {
        self.probe_timeout
    }

    pub(crate) const fn max_rate(&self) -> Option<NonZeroU64> {
        self.max_rate_bps
    }
}
