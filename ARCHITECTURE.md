# Architecture

Module map. Updated in the same change that adds, moves, or removes a module.

## Workspace

| Path | Responsibility | Must not |
|------|----------------|----------|
| `crates/solana-snapshot-finder-core` | Library: snapshot discovery, verification, download | print to stdout, parse CLI arguments, exit the process |
| `crates/solana-snapshot-finder` | Binary: CLI arguments, progress and report output | hold discovery, verification, or download logic |
| `crates/agave-parity` | Test-only, `publish = false`: compares core parsing with Agave's own crates | be a dependency of any crate; be published |
| `xtask` | Build tooling: lint gate, clippy dashboard, LOC report | be a runtime dependency of any crate |

## crates/solana-snapshot-finder-core

Specs: `docs/OUTPUT.md` (Report, outcome, exit codes), `docs/CLI.md` (Config, selection score, public API).

- Attributes: `#![forbid(unsafe_code)]`, `#![warn(missing_docs)]`.
- Protocol behaviour mirrors Agave master; each module names the Agave source it mirrors.
- No Agave or Solana crate in the manifest; parity tests live in `crates/agave-parity`.
- Public API: `Finder`, `Config`, `Report` and its parts (including `snapshot` types), `Error`, `Progress`, `Event`, re-exported from `lib.rs`. Public enums `#[non_exhaustive]`; public structs have private fields.

Dependency rule: `entry -> service -> domain`, `adapter -> domain`; `domain` imports from no other layer. `service` uses network adapters only through the traits in `src/source/`, as generics; `entry` constructs the adapters.

| Module | Layer | Responsibility | Must not |
|------------------|-------|----------------|----------|
| `src/lib.rs` | entry | module tree, `pub use`, crate docs and attributes | contain logic |
| `src/finder.rs` | entry | `Finder::run`: builds `RpcClient` per `--rpc` URL and `HttpPeerClient`, runs `pipeline::search` | hold pipeline steps |
| `src/config.rs` | entry | `Config`, `Cluster`: defaults of `docs/CLI.md`, setters, `SearchSettings` | perform I/O |
| `src/error.rs` | domain | `Error`: conditions that prevent any search, `kind()` | carry unsuccessful search endings (those are `Outcome`) |
| `src/progress.rs` | domain | `Progress` trait, `Event`, `Phase` | depend on a terminal library |
| `src/snapshot/mod.rs` | domain | module tree and re-exports | contain logic |
| `src/snapshot/slot.rs` | domain | `Slot` newtype over `u64` | mix with other `u64` quantities |
| `src/snapshot/snapshot_hash.rs` | domain | `SnapshotHash`: 32 bytes; parses and prints as `solana_hash::Hash` | compute hashes |
| `src/snapshot/base58.rs` | domain | base58 decode/encode of exactly 32 bytes, as `five8::decode_32` with the 44-char limit | depend on a Solana or Agave crate |
| `src/snapshot/archive_format.rs` | domain | `ArchiveFormat`: `tar.zst`, `tar.lz4` (as Agave), extension splitting | accept formats Agave does not produce |
| `src/snapshot/full_archive.rs` | domain | `FullSnapshotArchive`: parse and print `snapshot-<slot>-<hash>.<ext>` as Agave `parse_full_snapshot_archive_filename` / `build_full_snapshot_archive_path` | accept anything Agave rejects, reject anything Agave accepts |
| `src/snapshot/incremental_archive.rs` | domain | `IncrementalSnapshotArchive`: parse and print `incremental-snapshot-<base>-<slot>-<hash>.<ext>` as Agave `parse_incremental_snapshot_archive_filename` | add checks Agave does not make |
| `src/snapshot/name_parts.rs` | domain | slot (`[[:digit:]]+` as `u64`) and hash field parsers shared by both archive kinds | be visible outside `snapshot` |
| `src/snapshot/error.rs` | domain | `ArchiveNameError`, `InvalidSnapshotHash` | carry I/O errors |
| `src/selection/mod.rs` | domain | module tree | contain logic |
| `src/selection/node.rs` | domain | `Node`: identity, probed RPC address and its `RpcSource`, version | hold probe results |
| `src/selection/candidate.rs` | domain | `Candidate`: node, full and incremental archive, probe latency; slots behind tip | apply rules |
| `src/selection/filter.rs` | domain | `Filters`, `SlotTarget` (also checks the local snapshot slot), `SkipReason`: rejection and incremental pruning (`docs/CLI.md`, Selection step 1) | perform I/O |
| `src/selection/exclusion.rs` | domain | `PeerExclusion`, `SnapshotExclusion`: `FromStr` of the flag value and matchers | perform I/O |
| `src/selection/order.rs` | domain | speed-test order | measure speed |
| `src/selection/slot_time.rs` | domain | `SlotTime` from `getRecentPerformanceSamples` totals | assume a slot duration |
| `src/selection/score.rs` | domain | `score`, `SelectionKey` order of tested peers | measure speed |
| `src/selection/serving_limit.rs` | domain | `serving_limit`, `within_serving_limit`: Agave fallback transfer limits, 12000 s full, 250 s incremental | assume a peer's snapshot interval |
| `src/selection/agreement.rs` | domain | `peers_serving`: agreement count | filter candidates |
| `src/report/run_report.rs` | domain | `Report`, `ReportParts`, schema version | format for display |
| `src/report/cluster_summary.rs` | domain | `ClusterSummary` | query the cluster |
| `src/report/local_summary.rs` | domain | `LocalSummary`: the local snapshot at run start and its file paths | read directories |
| `src/report/timing.rs` | domain | `Timing` | measure time |
| `src/report/mod.rs` | domain | module tree and re-exports | contain logic |
| `src/report/candidate_entry.rs` | domain | `CandidateEntry`: one usable peer in candidate order | hold speed-test results |
| `src/report/decision.rs` | domain | `Decision`, `TestedPeer`, `TestResult`, `Agreement` | choose peers |
| `src/report/outcome.rs` | domain | `Outcome` of a finished search | carry errors that prevent a search |
| `src/report/download_summary.rs` | domain | `DownloadSummary`, `ArchiveDownload`, `DownloadStatus` | perform I/O |
| `src/report/discovery.rs` | domain | `Discovery`, `Skipped` counts, `SkipCause` with the probe failure buckets and `LocalNewer` | decide skips |
| `src/source/mod.rs` | domain | module tree | contain logic |
| `src/source/cluster.rs` | domain | `ClusterSource` trait (`Send` futures), `ClusterNode`, `ClusterSourceError` | name a transport |
| `src/source/peer.rs` | domain | `PeerClient` trait (`Send` futures), `Probe`, `SpeedTest`, `PeerError` | name a transport |
| `src/test_server.rs` | test only | HTTP/1.1 server on 127.0.0.1 with a response per path (optionally paced or paused once, without `Content-Length`, or one-shot), for adapter tests | be compiled outside tests |
| `src/rpc/mod.rs` | adapter | module tree | contain logic |
| `src/rpc/client.rs` | adapter | `RpcClient`: `ClusterSource` over one URL; `getSlot` finalized, `getIdentity`, `getClusterNodes`, `getRecentPerformanceSamples` limit 60; HTTP 429 retried as Agave `HttpSender` | fail over between URLs |
| `src/rpc/envelope.rs` | adapter | JSON-RPC 2.0 request body, response and error object | know method result types |
| `src/rpc/contact_info.rs` | adapter | `RpcContactInfo` subset to `ClusterNode` | filter nodes |
| `src/rpc/identity.rs` | adapter | `RpcIdentity` | interpret the identity |
| `src/rpc/perf_sample.rs` | adapter | `RpcPerfSample` subset | compute slot time |
| `src/peer/mod.rs` | adapter | module tree | contain logic |
| `src/peer/client.rs` | adapter | `HttpPeerClient`: `PeerClient` over HTTP, redirects off, 30 s read timeout, download floor checked from 60 s after the start | choose which peer to use |
| `src/peer/error.rs` | adapter | `reqwest::Error` to `PeerError`; timeouts to `PeerError::Timeout` | classify HTTP statuses |
| `src/peer/probe.rs` | adapter | `/snapshot.tar.bz2`, `/incremental-snapshot.tar.bz2` 303 `Location` to archive names, latency | follow redirects |
| `src/peer/speed_test.rs` | adapter | timed read of an archive; header timeout, throughput, `Content-Length` required | write files |
| `src/peer/download.rs` | adapter | download to `<name>.partial`, `Content-Length` and the format's magic number required, average-rate floor against the serving limit, flush and on-disk length check, rename; removal on failure or drop; `--max-rate`; `download_tests.rs` holds its tests | resume |
| `src/local/mod.rs` | adapter | module tree | contain logic |
| `src/local/partial.rs` | adapter | `remove_partials`: delete `<archive name>.partial` regular files left by a killed run | delete any other entry |
| `src/local/scan.rs` | adapter | highest full archive and highest incremental per base slot with their paths, each directory read with its `remote/` subdirectory (unreadable entries skipped, a `remote` file ignored); the local snapshot Agave loads (`snapshot_slot`, `files`); `same_full` and `is_newer` compare as Agave loads | delete or modify existing archives |
| `src/pipeline/mod.rs` | service | module tree | contain logic |
| `src/pipeline/discover.rs` | service | probe targets (published RPC, then gossip IP with `--private-rpc-port`; one probe per address; shred version required, `cluster_shred_version` from the RPC node's entry), `probe_all` with `--concurrency` in flight | filter candidates |
| `src/pipeline/select.rs` | service | filters with skip counts (`local_newer` included), candidate order, tested archive by local state, speed test one peer at a time, `--min-speed` and serving limit, score order | download |
| `src/pipeline/probe_set.rs` | service | `probe_all`: `JoinSet` probes, `--concurrency` in flight, aborted on drop | interpret probe results |
| `src/pipeline/fetch.rs` | service | agreement per scored peer, `--dry-run` stop, full download, next scored peer on a failed full download or, with the local full kept, a snapshot obtained not above the local snapshot; end on a local I/O error, a snapshot obtained outside `--slot` or `--max-behind`, or a snapshot not above the local one after a full download; `fetch_tests.rs` and `fetch_slot_tests.rs` (`--slot`) hold its tests | download an incremental chosen before the full download |
| `src/pipeline/incremental.rs` | service | incremental after the full download: selected peer re-probe, then candidates with the same full archive, freshest first, only above the local incremental on that full archive; else the local one kept | download without passing the incremental filters |
| `src/pipeline/fake_peer.rs` | test only | `FakePeers`: `PeerClient` with fixed answers per address | be compiled outside tests |
| `src/pipeline/search.rs` | service | directory checks, `.partial` removal, local scan, end on a fresh local snapshot after the cluster query, then the shred version, `--attempts` passes on `no_match` and on failed later attempts, `Report` assembly; `search_tests.rs` holds its tests | import from `rpc`, `peer` |
| `src/pipeline/cluster_state.rs` | service | tip, identity, nodes from the first `--rpc` URL that answers; slot time from it, else from the first later URL whose `getRecentPerformanceSamples` succeeds | filter nodes |
| `src/pipeline/fake_cluster.rs` | test only | `FakeCluster`: `ClusterSource` with fixed answers, failing from the N-th `getSlot`, or failing `getRecentPerformanceSamples` only | be compiled outside tests |

## crates/solana-snapshot-finder

Attribute: `#![forbid(unsafe_code)]`.

| Module | Responsibility | Must not |
|--------|----------------|----------|
| `src/main.rs` | parse args, color choice, tokio current-thread runtime, `Finder::run` raced against Ctrl-C (dropping the run removes `.partial`), output, runtime shutdown with a 500 ms grace for blocking jobs, exit; under 100 lines | decide outcomes, render output, or map exit codes |
| `src/output.rs` | write the `--json` document to stdout or the console lines to stderr (std handles), stop on a write error, return the exit code (an unserializable `Report` is `internal`, exit 1) | decide outcomes |
| `src/args.rs` | clap definitions with environment variables, UTF-8 directory paths, conversion to `Config`; test that defaults equal `Config::new` | perform network or file I/O |
| `src/logging.rs` | `tracing-subscriber` on stderr for `-v` / non-empty `RUST_LOG`; failed log writes dropped | write to stdout |
| `src/progress_bar.rs` | `Bars`: `Progress` drawing one indicatif bar per phase on stderr; off when stderr is not a terminal, `--json`, `--quiet` | write to stdout |
| `src/exit_code.rs` | map `Outcome` / `Error` to the exit codes in `docs/OUTPUT.md` | decide outcomes |
| `src/render/mod.rs` | module tree | contain logic |
| `src/render/theme.rs` | `Theme`: colors, Unicode glyphs or ASCII fallback | write output |
| `src/render/console.rs` | phase lines and result line from `Report`; `--rpc` URL shown without user info, path, query | influence selection |
| `src/render/table.rs` | bordered table with bold header, ANSI-aware widths | influence selection |
| `src/render/json.rs` | `Report`, error, internal error, and interrupted documents; non-ASCII escaped as `\uXXXX` | write output |
| `tests/exit_codes.rs` | process exit codes: closed stdout or stderr (also with logs), Ctrl-C during a blocked file operation, `SNAPSHOT_FINDER_VERBOSE`; stderr: error sources in logs, empty `RUST_LOG`, `--color always` over `NO_COLOR`; `--rpc` on a refused loopback port only | contact a cluster |

## crates/agave-parity

Tests that need Agave or Solana crates. `src/lib.rs` is empty.

| Module | Responsibility | Must not |
|--------|----------------|----------|
| `tests/hash.rs` | `SnapshotHash` against `solana_hash::Hash` on ~80k deterministic inputs: accept/reject, bytes, printed text | be skipped by `cargo test --workspace` |

## xtask

Lint gate and file size report.

| Module | Responsibility | Must not |
|--------|----------------|----------|
| `src/main.rs` | Subcommand dispatch and help text | contain command logic |
| `src/lint.rs` | Clippy and rustdoc gate (`lint-prod`) | parse diagnostics by text prefix |
| `src/dashboard.rs` | JSON diagnostic model, counts grouped by lint / crate / file | gate on anything |
| `src/detail.rs` | Per-warning detail with `file:line`, optional lint filter | gate on anything |
| `src/loc_report.rs` | File size report, soft 500 / hard 800 | follow symlinks, fail on one unreadable entry |
| `tests/lint_gate.rs` | `lint-prod` exit status on scratch crates; unknown command and help | run against the workspace |
| `tests/loc_report.rs` | `loc-report` on scratch trees: symlinks, non-UTF-8 and unreadable entries, `audit/` and `target/` exclusion | run against the workspace |
