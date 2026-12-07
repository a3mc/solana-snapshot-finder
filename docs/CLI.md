# Command-line and configuration specification

Output contract: `docs/OUTPUT.md`.

The library takes one `Config` (`solana_snapshot_finder_core::Config`), built with `Config::new(snapshot_dir)`, which sets every default below, and one setter per flag. Every flag below except `--json`, `--color`, `--quiet` and `--verbose` maps to one setter. Durations are `Duration`, counts that cannot be zero are `NonZero*`. The Output group belongs to the binary only.

Every flag can also be set through an environment variable: `SNAPSHOT_FINDER_` plus the flag name in upper case with `-` replaced by `_` (`--snapshot-dir` reads `SNAPSHOT_FINDER_SNAPSHOT_DIR`). Repeatable flags take a comma-separated list from the variable, and a command-line value is also split on commas (`--rpc A,B` is two URLs). `SNAPSHOT_FINDER_VERBOSE` takes the count of `-v` (`2` is `-vv`). Switches (`--no-private-rpc`, `--dry-run`, `--json`, `--quiet`) take `true` or `false` from the variable; any other value, the empty one included, exits with code 2. A flag given on the command line overrides the variable. `--help` shows the variable for each flag; `--version` (`-V`) prints the program version.

Units: `B/S` is bytes per second. `MS` is milliseconds, `S` seconds.

## Source and target

| Flag | Default | Meaning |
|------|---------|---------|
| `--rpc <URL>` | public RPC of `--cluster` | Source of the tip slot and the gossip node list. Repeatable: the next URL is used when one fails. A URL that cannot be parsed fails like an unreachable one (`rpc_unreachable`, exit code 4), not as an argument error. |
| `--cluster <mainnet\|testnet\|devnet>` | `mainnet` | Selects the default `--rpc`: `https://api.mainnet.solana.com`, `https://api.testnet.solana.com`, `https://api.devnet.solana.com` (Agave `cli-config/src/config_input.rs`, `normalize_to_url_if_moniker`). Ignored when `--rpc` is given. |
| `--snapshot-dir <PATH>` | required | Validator full snapshot archive directory: Agave reads full archives from `--full-snapshot-archive-path`, else `--snapshots`, else `--ledger` (`validator/src/commands/run/args/snapshot_config.rs`). Must exist and be writable (exit code 7). The full archive is downloaded into it. Local full archives are read from it and its `remote/` subdirectory, as Agave. UTF-8 only (exit code 2). |
| `--incremental-snapshot-dir <PATH>` | `--snapshot-dir` | Validator incremental snapshot archive directory: `--incremental-snapshot-archive-path`, else `--snapshots`, else `--ledger`. The default fits a validator whose two archive directories are the same (neither archive path set, or both equal). Must exist and be writable (exit code 7). The incremental archive is downloaded into it. Local incremental archives are read from it and its `remote/` subdirectory, as Agave. UTF-8 only (exit code 2). |
| `--slot <SLOT>` | none | Accept only a snapshot at exactly this slot (cluster restart). Disables `--max-behind`. A local snapshot at this slot ends the run (Local snapshot). |
| `--private-rpc-port <PORT>` | 8899 | Port probed on nodes that publish no RPC address in gossip. 8899 is the conventional JSON-RPC port (`solana-test-validator --rpc-port` default, Agave `validator/src/cli.rs`); `agave-validator --rpc-port` has no default. |
| `--no-private-rpc` | off | Probe only RPC addresses published in gossip. |

### Local snapshot

The local snapshot is the one Agave loads from the snapshot directories, each read with its `remote/` subdirectory: the highest full archive by slot, and the highest incremental archive on that full archive's slot (Agave `ledger/src/bank_forks_utils.rs`, `get_snapshots_to_load`). Its slot is the incremental archive's, else the full archive's.

In each attempt, after the cluster query and before any probe: when the local snapshot is at `--slot`, or without `--slot` at most `--max-behind` slots behind the tip, the run ends with outcome `local_snapshot_fresh` (exit code 0), also under `--dry-run`. Nothing is probed or downloaded, and the shred version is not required (`cluster.shred_version` is `null` when unknown).

### Nodes without a published RPC address

Probed on `<gossip ip>:<--private-rpc-port>` in the same discovery pass. Candidates record `rpc_source` (`docs/OUTPUT.md`).

## Filters

| Flag | Default | Meaning |
|------|---------|---------|
| `--max-behind <SLOTS>` | 1300 | Reject snapshots further than this from the tip. A local snapshot within it ends the run (Local snapshot). |
| `--max-latency <MS>` | none | Reject peers whose probe response takes longer. |
| `--min-speed <B/S>` | 10485760 | Reject peers slower than this in the speed test. Agave `--minimal-snapshot-download-speed` default; Agave aborts a running download below it instead. |
| `--expected-shred-version <N>` | shred version of the `--rpc` node | Probe only nodes whose `getClusterNodes` `shredVersion` equals this. Default: the `shredVersion` of the `getClusterNodes` entry whose pubkey is the `getIdentity` result, as Agave uses the entrypoint's shred version (`validator/src/commands/run/execute.rs`, `get_cluster_shred_version`). Not found, and the local snapshot does not end the run: error `shred_version_unknown` (exit code 4). Always applied. |
| `--exclude-peer <IP[:PORT]\|PUBKEY>` | none | Skip a peer by address or identity pubkey. Repeatable. |
| `--exclude-snapshot <SLOT\|HASH>` | none | Skip an archive by slot or hash. Repeatable. |

## Selection and verification

| Flag | Default | Meaning |
|------|---------|---------|
| `--speed-test-peers <N>` | 15 | Maximum number of peers speed-tested, in candidate order, one at a time. |
| `--speed-test-secs <S>` | 7 | Measurement time per peer, from the response headers, which must arrive within `--probe-timeout`. A body that stalls ends the measurement at this time. |
| `--min-agreement <N>` | 1 | Candidates (after filters, selected one included) that must serve a full archive with the selected slot and hash, any format. `1` disables the check. |

Selection, in order:

1. Filters, in order; the first match is the skip reason (`discovery.skipped`):
    1. `--exclude-peer` (identity or probed RPC address), `--exclude-snapshot` on the full archive: `excluded`.
    2. The incremental archive is dropped, the peer kept, on `--exclude-snapshot`, when not at `--slot`, or when its base slot is not the full archive's slot (Agave `check_are_snapshots_compatible`).
    3. `--slot`: the remaining snapshot slot must equal it: `slot_mismatch`. Otherwise `--max-behind`, inclusive: `too_far_behind`.
    4. `--max-latency`, if set, inclusive: `probe_latency`.
    5. Agave would load the local snapshot instead: the full archive is below the local full archive's slot, or at its slot with another hash (Agave orders full archives by slot only, `snapshots/src/snapshot_archive_info.rs`); or, under `--slot`, a local incremental archive on the full archive's slot is above `--slot` (the local snapshot slot is not compared: at a cluster restart it is normally past `--slot`, and Agave loads a higher full archive with its incremental): `local_newer`. A rejected candidate takes no speed-test place.

   Slots behind the tip are counted from the incremental archive's slot if present, otherwise the full archive's.
2. Candidate order for speed testing: fewest slots behind the tip, then lowest probe latency, then identity.
3. Each tested peer passing `--min-speed` and the serving limit gets a score: estimated slots behind the tip when its download finishes.

   Serving limit: Agave stops a snapshot transfer after max(snapshot interval x slot time, 12000 s) for a full archive and max(interval x slot time, 250 s) for an incremental (`rpc/src/rpc_service.rs`, `FALLBACK_FULL_SNAPSHOT_TIMEOUT_SECS`, `FALLBACK_INCREMENTAL_SNAPSHOT_TIMEOUT_SECS`). The peer's interval is not published; a peer whose `download_secs` for the tested archive exceeds 12000 s (full) or 250 s (incremental) is `too_slow`.

   `score = slots_behind_now + ceil(download_secs / slot_secs)`, with `download_secs = bytes_to_download / measured_throughput`.

   Tested archive: the full archive unless the highest local full archive has its slot and hash; then the incremental archive. `bytes_to_download` is the tested archive's `Content-Length`.

   `slot_secs`: total `samplePeriodSecs` / total `numSlots` from `getRecentPerformanceSamples`, limit 60, per attempt, from the `--rpc` URL that answered the other calls, else from the first later `--rpc` URL where this call succeeds.

   Tip slot: `getSlot`, commitment `finalized`.

   A peer whose speed-test response has no `Content-Length` fails the test (`unreachable`) and is not downloaded from. Without performance samples (the call failed on every `--rpc` URL, or the samples hold no slots or no time) `cluster.slot_time_ms` is `null`, no peer gets a score (`score_slots_behind_at_finish` `null`), and every tested peer is ordered by slots behind tip, then probe latency.

4. Lowest score wins. Ties: lower probe latency, then candidate order. A peer below `--min-agreement` is passed over for the next in score order; none reaching it: `verification_failed`.

`decision.tested[]` in the report carries each peer's score.

## Download and network

| Flag | Default | Meaning |
|------|---------|---------|
| `--max-rate <B/S>` | none | Download rate limit. The score and the serving limit use min(measured throughput, `--max-rate`); `--min-speed` uses the measured throughput. |
| `--concurrency <N>` | 500 | Probes in flight at once. Below the systemd default soft limit of 1024 open files. |
| `--probe-timeout <MS>` | 2000 | Timeout per probe request; also the TCP connect timeout of speed tests and downloads, and the wait for speed-test response headers (a speed test takes at most this plus `--speed-test-secs`). Agave bootstrap `PING_TIMEOUT`, a TCP connect timeout there. |
| `--rpc-timeout <S>` | 30 | Timeout per cluster RPC request. Agave CLI `--rpc-timeout` default. HTTP 429 is retried up to 5 times, after `Retry-After` seconds when below 120, else after 500 ms (Agave `rpc-client/src/http_sender.rs`). |
| `--attempts <N>` | 5 | Search attempts. The next attempt starts when no peer qualifies, or when an attempt after the first fails (cluster RPC, shred version). If the last attempt fails, the run reports the last completed attempt. A failure of the first attempt ends the run with `Err`. |
| `--retry-delay <S>` | 7 | Wait between attempts. |
| `--dry-run` | off | Discovery, ranking, speed test, and verification; no download. |

A download is written to `<name>.partial` and renamed when `Content-Length` bytes have been received and written to disk. A response without `Content-Length` fails the download before the file is created. A body whose first 4 bytes are not the magic number of the format in the archive name (zstd `28 B5 2F FD`, LZ4 `04 22 4D 18`), including a body under 4 bytes, fails the download. The `.partial` file is removed on failure or cancellation; files named `<archive name>.partial` left by a killed run are removed from both snapshot directories at startup; downloads are not resumed (Agave serves archives without `Range`). A connection with no data for 30 s fails the download, as in Agave's snapshot download. A download fails when, at its average rate since the start, the remaining bytes cannot arrive within the serving limit (12000 s full, 250 s incremental, counted from the start of the download; Selection step 3); checked from 60 s after the start.

### Download order

The incremental seen at selection time may be deleted by the peer before the full download ends, so it is not downloaded by name:

1. Download the full snapshot archive (skipped when the highest local full archive has the same slot and hash).
2. Then probe the selected peer again for its current incremental and download it, if its base slot equals the full snapshot's slot and its slot is above the local incremental archive on that slot, if any (Agave loads the highest incremental archive on the full archive's slot, `snapshots/src/paths.rs`).
3. If the selected peer no longer serves such an incremental, or its download fails, probe the other candidates that serve the same full snapshot (same slot and hash) and download from them, freshest incremental first, then lowest probe latency. The incremental must pass step 1.2 of Selection and step 2.
4. If no incremental is downloaded:
    - A local incremental archive on the full archive's slot, also one already on disk next to a full archive downloaded by this run, is kept: status `skipped_local_match`, `download.incremental.file` names it.
    - Otherwise: no peer serves one, `unavailable`; every incremental download fails, `failed` (a local I/O error is not a peer failure, next paragraph).
    - Under `--slot` at the full archive's slot: `not_needed`.
5. Under `--slot` at an incremental slot, when the incremental downloaded or kept is not at that slot, or without `--slot`, when the snapshot obtained (the incremental downloaded or kept, else the full archive) is further than `--max-behind` from the tip the candidates were filtered against, the run ends `download_failed` without trying another peer; the full archive stays on disk and is in `download.full`.
6. Without `--slot`, when the snapshot Agave loads from the archives obtained (the incremental downloaded or kept, else the full archive) is not above the local snapshot slot, the peer is `download_failed`:
    - If it downloaded the full archive, the run ends `download_failed` without trying another peer; the full archive is in `download.full`.
    - Otherwise the next scored peer is tried, as after a failed download. If every peer fails, `download` holds the archives of the last such peer.

A failed download (transport error, truncation, no `Content-Length`, no magic number, 30 s without data, rate below the serving limit, HTTP status) removes the `.partial` file and restarts the download from zero with the next tested peer in score order that passes `--min-agreement`. A local I/O error (disk full, permissions), for the full or the incremental archive, ends the run `download_failed` without trying another peer; a full archive already downloaded stays on disk and is in `download.full`. After a failed full download, `download.incremental` is `not_needed`, unless an earlier peer's snapshot was not above the local snapshot. The run ends `download_failed` when every scored peer has failed. `decision.tested[].result` of a failed peer: `download_failed`.

The candidate table and score use the incremental seen at selection time; `download.incremental` reports the archive actually fetched.

## Output (binary only)

| Flag | Meaning |
|------|---------|
| `--json` | Report as one JSON document on stdout (`docs/OUTPUT.md`). |
| `--color <auto\|always\|never>` | Default `auto`: colors when stderr is a terminal and `NO_COLOR` is unset or empty. `always` and `never` apply regardless of `NO_COLOR` (no-color.org: command-line arguments override it). |
| `-q`, `--quiet` | Console mode: print only the final result line. |
| `-v`, `--verbose` | Logs to stderr: `-v` info, `-vv` debug, one line per skipped peer with the reason; dependencies at warn. A non-empty `RUST_LOG` overrides (`RUST_LOG=debug` includes dependencies); an empty one counts as unset. Never written to stdout. |

## Library API

Public items, re-exported from the crate root; everything else is private:

| Item | Shape |
|------|-------|
| `Config` | settings above, `Config::new(snapshot_dir)` and setters; `Cluster` for `--cluster` |
| `Finder` | `Finder::new(Config)`, `async fn run(&self, progress: &impl Progress) -> Result<Report, Error>` |
| `Report` and its parts | `docs/OUTPUT.md`; `Report.outcome` carries unsuccessful endings |
| Snapshot types | `Slot`, `SnapshotHash`, `ArchiveFormat`, `FullSnapshotArchive`, `IncrementalSnapshotArchive` (parse with `str::parse`, `Display` prints the file name), errors `ArchiveNameError`, `InvalidSnapshotHash` |
| `Error` | conditions that prevent any search: `RpcUnreachable`, `ShredVersionUnknown`, `SnapshotDir`, `Internal` (struct variants, each `#[non_exhaustive]`); `Error::kind()` gives `error.kind` |
| Flag value types | `PeerExclusion`, `SnapshotExclusion` (parse with `str::parse`), error `InvalidExclusion` |
| `Progress` | trait, `Send + Sync`, one method `fn event(&self, event: Event)`; no-op implementation for `()` |
| `Event` | `PhaseStarted(Phase)`, `ItemsDone { done, total }`, `BytesDone { done, total }` (`total`: `Content-Length`), `PhaseFinished(Phase)` |
| `Phase` | `Discover`, `SpeedTest`, `DownloadFull`, `DownloadIncremental` |

Public enums are `#[non_exhaustive]`; public structs have private fields.

Logs: `tracing`; the library installs no subscriber.

Cancellation: dropping the `run` future stops the search and removes any `.partial` file.
