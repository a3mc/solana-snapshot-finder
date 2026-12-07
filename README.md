<p align="center">
  <img src="https://raw.githubusercontent.com/a3mc/solana-snapshot-finder/main/assets/repo_header.png" alt="spike-sh">
</p>

Locates and downloads the most recent full and incremental snapshot archives served by any node in cluster gossip. Intended for validator recovery when no known snapshot source is available.

## Operation

1. Queries the RPC endpoint: `getSlot` (finalized), `getIdentity`, `getClusterNodes`, `getRecentPerformanceSamples`. The shred version is taken from the RPC node's gossip entry unless `--expected-shred-version` is set.
2. Exits without downloading when the local snapshot is within `--max-behind` slots of the tip.
3. Probes every node with a matching shred version: `GET /snapshot.tar.bz2` and `/incremental-snapshot.tar.bz2`, read from the `303` redirect. Nodes without an advertised RPC address are probed on `--private-rpc-port`.
4. Filters candidates by slot, measures throughput of up to `--speed-test-peers` candidates sequentially, and selects the one with the lowest projected lag behind the tip at download completion.
5. Downloads the full archive, unless the same one is present locally. Then downloads the current incremental archive on that full archive's slot and above the local incremental archive, from the selected peer, else from another candidate serving the same full archive.

## Install

Release binary: x86_64 Linux, glibc 2.35 or newer (Ubuntu 22.04, Debian 12), on the GitHub releases page, with a `.sha256` file.

## Build

Toolchain: `rust-toolchain.toml`.

```bash
cargo build --release
```

```bash
cargo install --locked --path crates/solana-snapshot-finder
```

## Usage

```bash
solana-snapshot-finder --cluster testnet             \
                       --snapshot-dir /mnt/snapshots \
                       --max-rate 78643200           \
                       --max-behind 1000             \
                       --min-speed 10485760          \
                       --speed-test-peers 4          \
                       --speed-test-secs 6           \
                       --min-agreement 1             \
                       --concurrency 100             \
                       --probe-timeout 3000          \
                       --dry-run
```

| Flag | Note |
|------|------|
| `--snapshot-dir` | Validator full snapshot archive directory: `--full-snapshot-archive-path`, else `--snapshots`, else `--ledger` |
| `--rpc <URL>` | Required for clusters other than `mainnet`, `testnet`, `devnet` |
| `--dry-run` | Selection without download |
| `-v`, `-vv` | Logs to stderr: info, debug |

Units: rates in bytes/s, `--probe-timeout` in ms, `--speed-test-secs` in s.

Flags and defaults: `--help`, [docs/CLI.md](docs/CLI.md). Report, `--json` schema, exit codes: [docs/OUTPUT.md](docs/OUTPUT.md).

| Exit | Description |
|------|-------------|
| 0 | Downloaded, found (`--dry-run`), or local snapshot within `--max-behind` |
| 1 | Internal error |
| 2 | Invalid arguments |
| 3 | No peer serves an acceptable snapshot |
| 4 | Cluster RPC unreachable, or shred version unknown |
| 5 | Fewer peers than `--min-agreement` serve the selected snapshot |
| 6 | Download failed |
| 7 | Snapshot directory missing or not writable |
| 130 | Interrupted |

The library crate `solana-snapshot-finder-core` runs the same search; `Finder::new(config).run(&progress)` returns a `Report`.

## Acknowledgements

Inspired by the Python solana-snapshot-finder by c29r3, used by validator operators for years.

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT license](LICENSE-MIT), at your option.
