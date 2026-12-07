# Output specification

The library returns one `Report` value and prints nothing. The binary renders the `Report` in one of two modes.

The run writes only the downloaded archives (as `<name>.partial`, renamed when complete). It also creates and removes `.snapshot-finder-write-check` in each snapshot directory, and removes leftover `<archive name>.partial` files.

## Streams

| Mode | stdout | stderr |
|------|--------|--------|
| Console (default) | nothing | progress bars, phase lines, result |
| `--json` | exactly one JSON document, written once at the end | logs only, when `-v` is given or `RUST_LOG` is non-empty |

Progress bars are drawn only when stderr is a terminal, and not with `--json` or `--quiet`. The phase lines below are printed when the run ends. Colors follow `--color auto|always|never`; with `auto`, a non-empty `NO_COLOR` turns them off.

A write error on stdout or stderr (closed pipe, full disk) stops the output; the exit code still reports the run.

## Command

One command. It downloads by default.

| Flag | Effect |
|------|--------|
| `--dry-run` | Run discovery, ranking, speed test, and verification; download nothing. `download` in the `Report` is `null`. |
| `--json` | One JSON document on stdout. |

All flags, defaults, environment variables, and the selection score: `docs/CLI.md`.

## Outcome, errors, exit codes

`Finder::run` returns `Result<Report, Error>`.

- `Ok(Report)`: the search ran. `Report.outcome` says how it ended, including the unsuccessful endings (no match, verification failed, download failed). The report still carries every candidate, decision, and timing collected up to that point.
- `Err(Error)`: a condition that prevents any search (cluster RPC unreachable, snapshot directory not writable).

With `--json`, stdout always holds one JSON document, also on `Err`: `{"schema_version":1,"outcome":"error","error":{"kind":"rpc_unreachable","message":"..."}}`.

| Exit code | `outcome` / error | Meaning |
|-----------|-------------------|---------|
| 0 | `downloaded`, `found`, `local_snapshot_fresh` | Snapshot downloaded (without `--slot`, above the local snapshot); `found` with `--dry-run`; `local_snapshot_fresh`: the local snapshot is at `--slot` or within `--max-behind`, nothing probed or downloaded (`docs/CLI.md`, Local snapshot) |
| 1 | `error` / `internal` | Internal error: a bug, or a resource the run needs (async runtime, HTTP client) could not be created |
| 2 | (none: argument parsing) | Invalid arguments; no JSON is written |
| 3 | `no_match` | No peer passed the filters (`local_newer` included), or no tested peer passed the speed test and the serving limit |
| 4 | `error` / `rpc_unreachable`, `shred_version_unknown` | Cluster RPC unreachable (a `--rpc` URL that cannot be parsed included) or returned an invalid response; the `--rpc` node is not in its own `getClusterNodes`, `--expected-shred-version` is not given, and the local snapshot does not end the run |
| 5 | `verification_failed` | Peer agreement below `--min-agreement` |
| 6 | `download_failed` | Download failed from every scored peer (a snapshot obtained not above the local snapshot counts as failed, `docs/CLI.md`, Download order; after a full download it ends the run at once), or a local I/O error (disk full, permissions) while saving the full or the incremental archive; under `--slot` at an incremental slot, also when the incremental at that slot was not obtained after the full archive; without `--slot`, also when the snapshot obtained is further than `--max-behind` from the tip used for selection (only the full archive obtained). A full archive already downloaded stays on disk and is in `download.full` |
| 7 | `error` / `snapshot_dir` | Snapshot or incremental snapshot directory missing or not writable, or its `remote/` subdirectory not readable |
| 130 | `interrupted` | Ctrl-C (SIGINT). The `.partial` file is removed |

## Report

Units are fixed: slots as integers, sizes in bytes, durations in milliseconds (`*_ms`), throughput in bytes per second (`*_bps`), timestamps in milliseconds since the Unix epoch (`*_unix_ms`). Console output converts to MB or GiB, MB/s, and seconds; JSON never does.

`schema_version` starts at 1 and increases on any change that removes or renames a field. New fields may appear without a version change; consumers ignore unknown fields.

```json
{
  "schema_version": 1,
  "tool_version": "0.1.0",
  "outcome": "downloaded",
  "started_at_unix_ms": 1796378102000,
  "dry_run": false,
  "cluster": {
    "rpc_url": "https://api.mainnet.solana.com",
    "tip_slot": 318442917,
    "shred_version": 50093,
    "tip_queried_at_unix_ms": 1796378102000,
    "slot_time_ms": 400
  },
  "local": {
    "snapshot_dir": "/mnt/ledger",
    "incremental_snapshot_dir": "/mnt/ledger",
    "full": { "slot": 318400000, "hash": "9xQe...", "format": "tar.zst" },
    "incremental": null,
    "files": ["/mnt/ledger/snapshot-318400000-9xQe....tar.zst"],
    "removed_partials": []
  },
  "discovery": {
    "nodes_in_gossip": 4812,
    "nodes_probed": 4812,
    "nodes_probed_private_rpc": 2660,
    "nodes_usable": 37,
    "skipped": {
      "no_rpc_port": 0,
      "shred_version": 0,
      "duplicate_addr": 0,
      "timeout": 4650,
      "unreachable": 120,
      "no_snapshot": 5,
      "http_status": 0,
      "invalid_response": 0,
      "excluded": 0,
      "slot_mismatch": 0,
      "too_far_behind": 0,
      "probe_latency": 0,
      "local_newer": 0
    }
  },
  "candidates": [
    {
      "rank": 1,
      "identity": "7Np4...kQ2",
      "rpc_addr": "192.0.2.10:8899",
      "rpc_source": "gossip",
      "version": "2.2.14",
      "full": { "slot": 318400000, "hash": "9xQe...", "format": "tar.zst" },
      "incremental": { "base_slot": 318400000, "slot": 318442100, "hash": "Gx3...", "format": "tar.zst" },
      "slots_behind_tip": 817,
      "probe_latency_ms": 18
    }
  ],
  "decision": {
    "selected_rank": 1,
    "tested": [
      {
        "rank": 1,
        "throughput_bps": 412000000,
        "bytes_to_download": 2147483648,
        "score_slots_behind_at_finish": 831,
        "result": "selected"
      }
    ],
    "agreement": { "peers_same_snapshot": 9, "required": 1 }
  },
  "download": {
    "full": { "status": "skipped_local_match", "file": "/mnt/ledger/snapshot-318400000-9xQe....tar.zst", "bytes": 0, "duration_ms": 0, "avg_throughput_bps": 0 },
    "incremental": {
      "status": "downloaded",
      "file": "/mnt/ledger/incremental-snapshot-318400000-318442100-Gx3....tar.zst",
      "bytes": 2147483648,
      "duration_ms": 5100,
      "avg_throughput_bps": 421000000
    }
  },
  "timing_ms": { "discover": 12400, "speed_test": 7000, "download": 6000, "total": 25403 }
}
```

`timing_ms`: phases of the last completed search attempt (`discover` includes filters, `download` includes agreement checks); `total` covers every attempt.

`cluster.rpc_url`: the `--rpc` URL that answered `getSlot`, `getIdentity` and `getClusterNodes`, as given.

`cluster.shred_version`: `--expected-shred-version`, else the `shredVersion` of the `--rpc` node in `getClusterNodes`; `null` only with outcome `local_snapshot_fresh` when neither is known.

`cluster.slot_time_ms`: average slot time measured per attempt from `getRecentPerformanceSamples` of `cluster.rpc_url`, else of the first later `--rpc` URL where the call succeeds; used by the selection score (`docs/CLI.md`). `null` when the call failed on every URL or the samples hold no slots or no time; then peers are ordered without a score (`docs/CLI.md`, Selection).

Value sets:

- `outcome`: `downloaded`, `found`, `local_snapshot_fresh`, `no_match`, `verification_failed`, `download_failed`, `interrupted`, `error`.
- `decision.tested[].result`: `selected`, `scored`, `too_slow`, `unreachable`, `snapshot_changed`, `download_failed`.
- `download.*.status`: `downloaded`, `skipped_local_match` (local full archive with the same slot and hash; local incremental on the full archive's slot, no incremental above it downloaded), `not_needed`, `unavailable` (incremental only), `failed`. `download.*.file`: the archive downloaded or, with `skipped_local_match`, the local archive kept; else `null`.
- `candidates[].rpc_source`: `gossip` or `private_rpc`.
- `discovery.skipped.no_rpc_port`: nodes with no published RPC address under `--no-private-rpc`, and nodes with neither a published RPC address nor a gossip address.
- `discovery.skipped` probe failures: `timeout` (no response within `--probe-timeout`), `unreachable` (any other connection or transport failure), `no_snapshot` (404 on `/snapshot.tar.bz2`), `http_status` (other status than 303 or 404), `invalid_response` (`Location` is not a full archive name).
- `discovery.skipped` targets: a probe address shared by several gossip nodes is probed once; the other nodes count in `duplicate_addr`.
- `discovery.skipped.local_newer`: candidates whose snapshot Agave would not load over the local snapshot (`docs/CLI.md`, Selection step 1.5).
- `*.format`: `tar.zst`, `tar.lz4`.

`download.incremental` is the archive actually fetched (`docs/CLI.md`, Download order). After a failed full download its status is `not_needed`, unless an earlier peer's snapshot was not above the local snapshot.

`download` is `null` when no download was attempted: outcomes `found`, `local_snapshot_fresh`, `no_match`, `verification_failed`.

`local.removed_partials`: paths of leftover `<archive name>.partial` files removed at startup from both snapshot directories.

`local.full`, `local.incremental`: the local snapshot at run start (`docs/CLI.md`, Local snapshot). `local.files`: their paths, in a snapshot directory or its `remote/` subdirectory.

With outcome `local_snapshot_fresh`, `discovery` counts are 0 except `nodes_in_gossip`, `candidates` and `decision.tested` are empty, and the phase times are 0.

`bytes_to_download` comes from the `Content-Length` of the speed-test response; a peer that omits it fails the speed test (`unreachable`). Without performance samples `score_slots_behind_at_finish` is `null` for a peer with an archive to transfer, and every tested peer is ordered by slots behind tip, then probe latency (`docs/CLI.md`, Selection).

Candidates: JSON lists every usable peer. The console shows the speed-tested ones.

## Verification

Verification counts candidates that serve a full archive with the same slot and hash as the peer being tried, that peer included. The required minimum is `--min-agreement` (default 1). A scored peer below it is passed over for the next in score order. When no scored peer reaches it, the run ends with outcome `verification_failed`, before any download. `decision.agreement` holds the count of the selected peer, or of the last peer checked; `null` when no peer was scored.

## Console layout

While a phase runs, its bar redraws in place and is removed when the phase ends; the screen never scrolls with progress updates (with `-v`, log lines are written between redraws). When the run ends, one block per phase is printed:

```
 cluster   https://api.testnet.solana.com · tip 473188478 · shred 35908 · slot time 216 ms
 local     /mnt/ledger · full 471794871 · incr 471861007

 discover  531 nodes · 530 probed · 437 private rpc · 101 usable · 2.3s
 skipped   duplicate addr 1 · timeout 261 · unreachable 166 · too far behind 2

 speed     3 tested · 21.6s
 ┌───┬──────────┬─────────────────────┬────────────┬───────────┬───────────┬────────┬────────┬──────────┬──────────┬──────────────┐
 │ # │ peer     │ address             │ ver        │      full │      incr │ behind │  probe │    speed │ after dl │ result       │
 ├───┼──────────┼─────────────────────┼────────────┼───────────┼───────────┼────────┼────────┼──────────┼──────────┼──────────────┤
 │ 1 │ 7Np4…kQ2 │ 192.0.2.10:8899     │ 4.5.0-rc.1 │ 473130736 │ 473188416 │     62 │ 400 ms │        - │        - │ unreachable  │
 │ 2 │ Hx9a…T4m │ 198.51.100.7:8899   │ 4.4.2      │ 473130736 │ 473188316 │    162 │ 235 ms │ 412 MB/s │      190 │ [✓] selected │
 │ 3 │ Bq2w…Lp8 │ 203.0.113.25:8899   │ 4.5.0-rc.1 │ 473130736 │ 473188316 │    162 │ 391 ms │   5 MB/s │        - │ too slow     │
 └───┴──────────┴─────────────────────┴────────────┴───────────┴───────────┴────────┴────────┴──────────┴──────────┴──────────────┘

 verify    [✓] 91 peers serve the selected full archive · min 1
 download  full  snapshot-473130736-9xQe….tar.zst · 98.2 GiB · 254.3s · 415 MB/s
           incr  incremental-snapshot-473130736-473188316-Gx3….tar.zst · 2.0 GiB · 5.1s · 421 MB/s

 [✓] done  slot 473188316 · 162 behind tip · Hx9a…T4m 198.51.100.7:8899 · 284.0s
```

Console output starts and ends with an empty line, except with `--quiet`. The cluster line shows the `--rpc` URL without user info, path, query, or fragment, which may hold API keys (`scheme://host[:port]`; `scheme://` alone when a `\` precedes the last `@`); so does the error line of `rpc_unreachable`. The shred version is omitted when `cluster.shred_version` is `null`. The `skipped` line lists counts above zero in the order of `discovery.skipped`, and is omitted when all are zero. The table has one row per speed-tested peer (`decision.tested`), in test order: `behind` is `slots_behind_tip`, `probe` the probe latency, `speed` the measured throughput, `after dl` is `score_slots_behind_at_finish`, `-` where a value is `null`. Download lines show the file name; the directory is on the `local` line. Sizes are in MB below 1 GiB, else in GiB. With outcome `local_snapshot_fresh` the result line is `[✓] local snapshot  slot S · N behind tip · <local.files>; nothing downloaded`. Ctrl-C prints `[✗] interrupted`.

Non-terminal fallback (CI logs): same lines, ASCII only (`[ok]`, `[x]`, `-`, `...`), no bars, table drawn with `-`, `|` and `+`.

Color use: section labels and table headers bold; values (URL, slots, counts, addresses, sizes, times, rates) cyan; separators and table borders dim; other text default. `[✓]` and `done`/`found`/`local snapshot`/`selected` green bold, `[✗]` and the failure words of the table, download, result, and error lines red bold, warnings yellow, progress bar filled part cyan, unfilled part dim.
