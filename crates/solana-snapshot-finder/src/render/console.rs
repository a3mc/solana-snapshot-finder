//! Console layout of `docs/OUTPUT.md`: one block per phase, then the result line.

use solana_snapshot_finder_core::{
    ArchiveDownload, CandidateEntry, DownloadStatus, Error, FullSnapshotArchive,
    IncrementalSnapshotArchive, Outcome, Report, Slot, TestResult, TestedPeer,
};

use super::json::message;
use super::table::table;
use super::theme::Theme;

/// Label column width.
const LABEL_WIDTH: usize = 9;
const BYTES_PER_GIB: f64 = 1_073_741_824.0;
const BYTES_PER_MB: f64 = 1_000_000.0;

const PEER_HEADERS: [&str; 11] = [
    "#", "peer", "address", "ver", "full", "incr", "behind", "probe", "speed", "after dl", "result",
];
/// Right-aligned columns: rank, slots, latency, speed, slots.
const PEER_RIGHT: [bool; 11] = [
    true, false, false, false, true, true, true, true, true, true, false,
];

pub fn report(report: &Report, theme: Theme) -> Vec<String> {
    let mut out = vec![
        cluster_line(report, theme),
        local_line(report, theme),
        String::new(),
        discover_line(report, theme),
    ];
    out.extend(skipped_line(report, theme));
    if !report.decision().tested().is_empty() {
        out.push(String::new());
        out.extend(speed_block(report, theme));
        out.push(String::new());
    }
    if let Some(agreement) = report.decision().agreement() {
        let mark = if agreement.is_met() {
            theme.check()
        } else {
            theme.cross()
        };
        let value = format!(
            "{mark} {} peers serve the selected full archive{}",
            theme.value(&agreement.peers_same_snapshot().to_string()),
            theme.join(&[
                String::new(),
                format!("min {}", theme.value(&agreement.required().to_string()))
            ]),
        );
        out.push(row(theme, "verify", &value));
    }
    if let Some(download) = report.download() {
        out.push(row(
            theme,
            "download",
            &format!("full  {}", archive(download.full(), theme)),
        ));
        out.push(row(
            theme,
            "",
            &format!("incr  {}", archive(download.incremental(), theme)),
        ));
    }
    out.push(String::new());
    out.push(result_line(report, theme));
    out
}

fn row(theme: Theme, label: &str, value: &str) -> String {
    format!(
        " {}{} {value}",
        theme.bold(label),
        " ".repeat(LABEL_WIDTH.saturating_sub(label.len()))
    )
}

/// `word value`, value colored.
fn kv(theme: Theme, key: &str, value: impl ToString) -> String {
    format!("{key} {}", theme.value(&value.to_string()))
}

/// `value word`, value colored.
fn vk(theme: Theme, value: impl ToString, key: &str) -> String {
    format!("{} {key}", theme.value(&value.to_string()))
}

fn cluster_line(report: &Report, theme: Theme) -> String {
    let cluster = report.cluster();
    let mut parts = vec![
        theme.value(&origin(cluster.rpc_url())),
        kv(theme, "tip", cluster.tip_slot()),
    ];
    if let Some(shred) = cluster.shred_version() {
        parts.push(kv(theme, "shred", shred));
    }
    if let Some(ms) = cluster.slot_time_ms() {
        parts.push(kv(theme, "slot time", format!("{ms} ms")));
    }
    row(theme, "cluster", &theme.join(&parts))
}

fn local_line(report: &Report, theme: Theme) -> String {
    let local = report.local();
    let mut parts = vec![
        theme.value(&local.snapshot_dir().display().to_string()),
        local
            .full()
            .map_or_else(|| "full none".to_owned(), |f| kv(theme, "full", f.slot())),
    ];
    if let Some(incremental) = local.incremental() {
        parts.push(kv(theme, "incr", incremental.slot()));
    }
    if !local.removed_partials().is_empty() {
        parts.push(format!(
            "removed {} .partial",
            theme.value(&local.removed_partials().len().to_string())
        ));
    }
    row(theme, "local", &theme.join(&parts))
}

fn discover_line(report: &Report, theme: Theme) -> String {
    let discovery = report.discovery();
    let parts = [
        vk(theme, discovery.nodes_in_gossip(), "nodes"),
        vk(theme, discovery.nodes_probed(), "probed"),
        vk(theme, discovery.nodes_probed_private_rpc(), "private rpc"),
        vk(theme, discovery.nodes_usable(), "usable"),
        theme.value(&secs(report.timing_ms().discover())),
    ];
    row(theme, "discover", &theme.join(&parts))
}

/// Every non-zero skip count, in the order of `discovery.skipped` in the
/// JSON report; none when nothing was skipped.
fn skipped_line(report: &Report, theme: Theme) -> Option<String> {
    let parts: Vec<String> = report
        .discovery()
        .skipped()
        .counts()
        .into_iter()
        .filter(|(_, count)| *count > 0)
        .map(|(reason, count)| kv(theme, &reason.replace('_', " "), count))
        .collect();
    (!parts.is_empty()).then(|| row(theme, "skipped", &theme.join(&parts)))
}

/// Summary row, then one table row per speed-tested peer, in test order.
fn speed_block(report: &Report, theme: Theme) -> Vec<String> {
    let tested = report.decision().tested();
    let summary = theme.join(&[
        vk(theme, tested.len(), "tested"),
        theme.value(&secs(report.timing_ms().speed_test())),
    ]);
    let rows: Vec<[String; 11]> = tested
        .iter()
        .map(|peer| {
            let candidate = report.candidates().iter().find(|c| c.rank() == peer.rank());
            peer_row(peer, candidate, theme)
        })
        .collect();
    let mut out = vec![row(theme, "speed", &summary)];
    out.extend(table(PEER_HEADERS, PEER_RIGHT, &rows, theme));
    out
}

fn peer_row(peer: &TestedPeer, candidate: Option<&CandidateEntry>, theme: Theme) -> [String; 11] {
    let none = || "-".to_owned();
    let cell = |text: String| theme.value(&text);
    let [identity, address, version, full, incremental, behind, probe] = candidate.map_or_else(
        || std::array::from_fn(|_| none()),
        |c| {
            [
                theme.short(c.identity()),
                c.rpc_addr().to_string(),
                c.version().unwrap_or("-").to_owned(),
                c.full().slot().to_string(),
                c.incremental().map_or_else(none, |i| i.slot().to_string()),
                c.slots_behind_tip().to_string(),
                format!("{} ms", c.probe_latency_ms()),
            ]
        },
    );
    [
        peer.rank().to_string(),
        cell(identity),
        cell(address),
        cell(version),
        cell(full),
        cell(incremental),
        cell(behind),
        cell(probe),
        cell(peer.throughput_bps().map_or_else(none, mbps)),
        cell(
            peer.score_slots_behind_at_finish()
                .map_or_else(none, |s| s.to_string()),
        ),
        test_result(peer.result(), theme),
    ]
}

fn test_result(result: TestResult, theme: Theme) -> String {
    match result {
        TestResult::Selected => format!("{} {}", theme.check(), theme.ok("selected")),
        TestResult::Scored => "scored".to_owned(),
        TestResult::TooSlow => theme.warn("too slow"),
        TestResult::Unreachable => theme.warn("unreachable"),
        TestResult::SnapshotChanged => theme.warn("snapshot changed"),
        TestResult::DownloadFailed => {
            format!("{} {}", theme.cross(), theme.fail("download failed"))
        }
        _ => String::new(),
    }
}

/// Downloaded: file name, size, time, rate; the directory is on the
/// `local` line.
fn archive(download: &ArchiveDownload, theme: Theme) -> String {
    match download.status() {
        DownloadStatus::Downloaded => {
            let name = download
                .file()
                .and_then(|f| f.file_name())
                .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
            theme.join(&[
                theme.value(&name),
                theme.value(&size(download.bytes())),
                theme.value(&secs(download.duration_ms())),
                theme.value(&mbps(download.avg_throughput_bps())),
            ])
        }
        DownloadStatus::SkippedLocalMatch => "skipped, local archive kept".to_owned(),
        DownloadStatus::NotNeeded => "not needed".to_owned(),
        DownloadStatus::Unavailable => theme.warn("unavailable"),
        DownloadStatus::Failed => theme.fail("failed"),
        _ => String::new(),
    }
}

fn selected(report: &Report) -> Option<&CandidateEntry> {
    let rank = report.decision().selected_rank()?;
    report.candidates().iter().find(|c| c.rank() == rank)
}

pub fn result_line(report: &Report, theme: Theme) -> String {
    let total = theme.value(&secs(report.timing_ms().total()));
    let (mark, word, mut parts) = match report.outcome() {
        Outcome::Downloaded | Outcome::Found => {
            let verb = if report.outcome() == Outcome::Found {
                "found"
            } else {
                "done"
            };
            let mut parts = Vec::new();
            if let Some(c) = selected(report) {
                parts.extend(slots(report, c, theme));
                parts.push(format!(
                    "{} {}",
                    theme.value(&theme.short(c.identity())),
                    theme.value(&c.rpc_addr().to_string())
                ));
            }
            (theme.check(), theme.ok(verb), parts)
        }
        Outcome::LocalSnapshotFresh => {
            let local = report.local();
            let mut parts: Vec<String> = local
                .incremental()
                .map(IncrementalSnapshotArchive::slot)
                .or_else(|| local.full().map(FullSnapshotArchive::slot))
                .map_or_else(Vec::new, |slot| at_slot(report, slot, theme).to_vec());
            let files: Vec<String> = local
                .files()
                .iter()
                .map(|path| theme.value(&path.display().to_string()))
                .collect();
            parts.push(format!("{}; nothing downloaded", files.join(", ")));
            return format!(
                " {} {}  {}",
                theme.check(),
                theme.ok("local snapshot"),
                theme.join(&parts)
            );
        }
        Outcome::NoMatch => (theme.cross(), theme.fail("no match"), Vec::new()),
        Outcome::VerificationFailed => {
            (theme.cross(), theme.fail("verification failed"), Vec::new())
        }
        Outcome::DownloadFailed => (theme.cross(), theme.fail("download failed"), Vec::new()),
        _ => return format!(" {} {:?}", theme.cross(), report.outcome()),
    };
    parts.push(total);
    format!(" {mark} {word}  {}", theme.join(&parts))
}

/// Slot the validator starts from, and slots behind the tip. With a
/// download: the incremental downloaded or kept (`download.incremental.file`),
/// else the full archive.
/// Without one (`--dry-run`): the selected candidate's snapshot.
fn slots(report: &Report, candidate: &CandidateEntry, theme: Theme) -> [String; 2] {
    let full = candidate.full().slot();
    let slot = report.download().map_or_else(
        || {
            candidate
                .incremental()
                .map_or(full, IncrementalSnapshotArchive::slot)
        },
        |download| {
            download
                .incremental()
                .file()
                .and_then(|path| path.file_name()?.to_str()?.parse().ok())
                .map_or(full, |i: IncrementalSnapshotArchive| i.slot())
        },
    );
    at_slot(report, slot, theme)
}

/// `slot S`, `N behind tip`.
fn at_slot(report: &Report, slot: Slot, theme: Theme) -> [String; 2] {
    let behind = report.cluster().tip_slot().get().saturating_sub(slot.get());
    [kv(theme, "slot", slot), vk(theme, behind, "behind tip")]
}

/// The `--rpc` URL is printed as `origin`.
pub fn error_line(err: &Error, theme: Theme) -> String {
    let mut text = message(err);
    if let Error::RpcUnreachable { url, .. } = err {
        text = text.replace(url.as_str(), &origin(url));
    }
    message_line(&text, theme)
}

pub fn message_line(message: &str, theme: Theme) -> String {
    format!(" {} {}  {message}", theme.cross(), theme.fail("error"))
}

pub fn interrupted_line(theme: Theme) -> String {
    format!(" {} {}", theme.cross(), theme.fail("interrupted"))
}

/// `url` without user info, path, query, and fragment, which may hold API
/// keys: `scheme://host[:port]`, or `host[:port]` without a scheme; no host
/// when a `\` precedes the last `@`.
fn origin(url: &str) -> String {
    let (scheme, rest) = url.split_once("://").unwrap_or(("", url));
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    // WHATWG URL parsing (reqwest) reads `\` as `/` in special schemes. With
    // a `\` before the last `@`, that `@` may be in the path and the text on
    // either side of it a secret; no host is printed.
    let host = match authority.rsplit_once('@') {
        Some((user_info, _)) if user_info.contains('\\') => "",
        Some((_, host)) => host,
        None => authority,
    };
    let host = host.split('\\').next().unwrap_or_default();
    if scheme.is_empty() {
        host.to_owned()
    } else {
        format!("{scheme}://{host}")
    }
}

fn secs(ms: u64) -> String {
    format!("{:.1}s", ms as f64 / 1000.0)
}

/// MB below 1 GiB, else GiB.
fn size(bytes: u64) -> String {
    let bytes = bytes as f64;
    if bytes < BYTES_PER_GIB {
        format!("{:.1} MB", bytes / BYTES_PER_MB)
    } else {
        format!("{:.1} GiB", bytes / BYTES_PER_GIB)
    }
}

fn mbps(bps: u64) -> String {
    format!("{:.0} MB/s", bps as f64 / BYTES_PER_MB)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn origin_drops_credentials_path_and_query() {
        let cases = [
            (
                "https://rpc.example.com/abc123?api-key=SECRET",
                "https://rpc.example.com",
            ),
            (
                "http://user:TOKEN@rpc.example.com:8899/x",
                "http://rpc.example.com:8899",
            ),
            ("http://[::1]:8899/#frag", "http://[::1]:8899"),
            ("rpc.example.com:8899/abc123", "rpc.example.com:8899"),
            ("http://127.0.0.1:1\\SECRET", "http://127.0.0.1:1"),
            // `\` before the last `@`: user info or path, either may hold a secret.
            ("http://user:pa\\ss@rpc.example.com/x", "http://"),
            ("http://127.0.0.1:1\\x@SECRET4", "http://"),
            (
                "https://api.mainnet.solana.com",
                "https://api.mainnet.solana.com",
            ),
        ];
        for (url, expected) in cases {
            assert_eq!(origin(url), expected);
        }
        assert!(!origin("http://127.0.0.1:1\\x@SECRET4").contains("SECRET4"));
    }

    #[test]
    fn sizes_use_mb_below_one_gib() {
        assert_eq!(size(2_600_000), "2.6 MB");
        assert_eq!(size(1_073_741_823), "1073.7 MB");
        assert_eq!(size(2_147_483_648), "2.0 GiB");
    }
}
