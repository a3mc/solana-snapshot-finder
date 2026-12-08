use std::collections::HashMap;
use std::process::{Command, ExitStatus, Stdio};

use crate::dashboard::Diagnostic;

const SUMMARY_GROUPS: usize = 20;
const SUMMARY_LOCATIONS: usize = 3;

/// Diagnostics parsed from `cargo --message-format=json` stdout.
#[derive(Debug, Default)]
pub struct LintSummary {
    pub errors: usize,
    pub warnings: usize,
    /// Lint code (message text when the diagnostic has no code) to locations
    /// in emission order.
    pub groups: HashMap<String, Vec<String>>,
    /// Human-readable diagnostics in emission order.
    pub rendered: Vec<String>,
}

impl LintSummary {
    pub const fn total(&self) -> usize {
        self.errors + self.warnings
    }
}

/// Parses one JSON message per line; anything else is ignored.
pub fn parse_diagnostics(stdout: &str) -> LintSummary {
    let mut summary = LintSummary::default();

    for line in stdout.lines() {
        let Ok(diagnostic) = serde_json::from_str::<Diagnostic>(line) else {
            continue;
        };
        if diagnostic.reason.as_deref() != Some("compiler-message") {
            continue;
        }
        let Some(message) = diagnostic.message else {
            continue;
        };
        // rustc's trailing "aborting due to N previous errors" / "N warnings
        // emitted" carry neither a code nor a span.
        if message.code.is_none() && message.spans.is_empty() {
            continue;
        }
        match message.level.as_deref() {
            Some("error") => summary.errors += 1,
            Some("warning") => summary.warnings += 1,
            _ => continue,
        }

        let key = message
            .code
            .map_or_else(|| message.message.unwrap_or_default(), |c| c.code);
        let location = message
            .spans
            .first()
            .map(|s| format!("{}:{}", s.file_name, s.line_start))
            .unwrap_or_default();
        summary.groups.entry(key).or_default().push(location);

        if let Some(rendered) = message.rendered {
            summary.rendered.push(rendered);
        }
    }

    summary
}

/// Summary table lines grouped by lint code; empty when there are no groups.
pub fn summary_lines(summary: &LintSummary, scope: &str) -> Vec<String> {
    let mut lines = Vec::new();
    if summary.groups.is_empty() {
        return lines;
    }

    lines.push(String::new());
    lines.push(format!("  Lint Summary ({scope}):"));
    lines.push("=".repeat(80));

    let mut groups: Vec<_> = summary.groups.iter().collect();
    groups.sort_by(|a, b| b.1.len().cmp(&a.1.len()).then(a.0.cmp(b.0)));

    for (code, locations) in groups.iter().take(SUMMARY_GROUPS) {
        lines.push(String::new());
        lines.push(format!("  [{:>3}] {code}", locations.len()));
        for loc in locations.iter().take(SUMMARY_LOCATIONS) {
            if !loc.is_empty() {
                lines.push(format!("        {loc}"));
            }
        }
        if locations.len() > SUMMARY_LOCATIONS {
            lines.push(format!(
                "        ... and {} more",
                locations.len() - SUMMARY_LOCATIONS
            ));
        }
    }

    if groups.len() > SUMMARY_GROUPS {
        lines.push(String::new());
        lines.push(format!(
            "  ... and {} more lint types",
            groups.len() - SUMMARY_GROUPS
        ));
    }

    lines.push(String::new());
    lines.push("=".repeat(80));
    lines.push(format!(
        "Total: {} diagnostics across {} lint types",
        summary.total(),
        groups.len()
    ));
    lines
}

/// The child's exit status is the verdict; parsed counts are presentation.
pub fn verdict(status: ExitStatus, summary: &LintSummary) -> Result<(), String> {
    if status.success() {
        return Ok(());
    }
    Err(format!(
        "clippy exited with {status} ({} errors, {} warnings)",
        summary.errors, summary.warnings
    ))
}

fn run_clippy_gate(clippy_args: &[&str]) -> Result<(), String> {
    // stderr is inherited so cargo's status lines stream to the terminal;
    // diagnostics arrive as JSON on stdout and are echoed from `rendered`.
    let output = Command::new("cargo")
        .args(clippy_args)
        .stderr(Stdio::inherit())
        .output()
        .map_err(|e| format!("Failed to run clippy: {e}"))?;

    let stdout = String::from_utf8_lossy(&output.stdout);
    let summary = parse_diagnostics(&stdout);

    for rendered in &summary.rendered {
        print!("{rendered}");
    }
    for line in summary_lines(&summary, "Production Code") {
        println!("{line}");
    }

    if let Err(e) = verdict(output.status, &summary) {
        println!(
            "\n[FAIL] {} errors, {} warnings",
            summary.errors, summary.warnings
        );
        return Err(e);
    }

    if summary.warnings > 0 {
        // With `-D warnings` rustc reports lints as errors, so this branch
        // covers only warnings emitted outside the deny scope.
        println!("\n[WARN] {} warnings found", summary.warnings);
    } else {
        println!("\n[PASS] Production code: zero warnings");
    }

    Ok(())
}

pub fn run_lint_production() -> Result<(), String> {
    // Arguments equal the clippy step of .github/workflows/ci.yml; the exit status is the verdict.
    println!("--- Clippy: workspace, all targets, locked, -D warnings (CI parity) ---\n");

    run_clippy_gate(&[
        "clippy",
        "--workspace",
        "--all-targets",
        "--locked",
        "--message-format=json",
        "--",
        "-D",
        "warnings",
    ])?;
    run_doc_gate()
}

/// `cargo doc` with rustdoc warnings (broken intra-doc links) as errors.
fn run_doc_gate() -> Result<(), String> {
    println!("\n--- Rustdoc: workspace, no deps, locked, -D warnings ---\n");
    let status = Command::new("cargo")
        .args(["doc", "--workspace", "--no-deps", "--locked"])
        .env("RUSTDOCFLAGS", "-D warnings")
        .status()
        .map_err(|e| format!("Failed to run cargo doc: {e}"))?;
    if !status.success() {
        return Err(format!("cargo doc exited with {status}"));
    }
    println!("[PASS] Documentation: zero warnings");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{LintSummary, parse_diagnostics, summary_lines, verdict};

    fn message(level: &str, code: Option<&str>, file: &str, line: usize) -> String {
        let code = code.map_or_else(|| "null".to_string(), |c| format!("{{\"code\":\"{c}\"}}"));
        format!(
            "{{\"reason\":\"compiler-message\",\"message\":{{\"message\":\"msg\",\
             \"code\":{code},\"level\":\"{level}\",\
             \"spans\":[{{\"file_name\":\"{file}\",\"line_start\":{line}}}],\
             \"rendered\":\"{level}: msg\\n\"}}}}"
        )
    }

    #[test]
    fn counts_error_by_level_and_groups_by_code_with_location() {
        let out = message(
            "error",
            Some("clippy::unwrap_used"),
            "crates/fixture/src/lib.rs",
            7,
        );
        let summary = parse_diagnostics(&out);
        assert_eq!((summary.errors, summary.warnings), (1, 0));
        assert_eq!(
            summary.groups.get("clippy::unwrap_used"),
            Some(&vec!["crates/fixture/src/lib.rs:7".to_string()])
        );
        assert_eq!(summary.rendered, vec!["error: msg\n".to_string()]);
    }

    #[test]
    fn same_code_at_different_spans_keeps_each_location() {
        let out = format!(
            "{}\n{}\n",
            message("warning", Some("clippy::x"), "a.rs", 1),
            message("warning", Some("clippy::x"), "b.rs", 2)
        );
        let summary = parse_diagnostics(&out);
        assert_eq!((summary.errors, summary.warnings), (0, 2));
        assert_eq!(
            summary.groups.get("clippy::x"),
            Some(&vec!["a.rs:1".to_string(), "b.rs:2".to_string()])
        );
    }

    #[test]
    fn ignores_non_diagnostic_lines_and_rustc_summaries() {
        let out = concat!(
            "{\"reason\":\"compiler-artifact\",\"target\":{\"name\":\"fixture\"}}\n",
            "not json at all\n",
            "{\"reason\":\"compiler-message\",\"message\":{\"message\":\"aborting due to 1 previous error\",",
            "\"code\":null,\"level\":\"error\",\"spans\":[],\"rendered\":\"error: aborting\\n\"}}\n",
            "{\"reason\":\"compiler-message\",\"message\":{\"message\":\"n\",\"code\":null,",
            "\"level\":\"note\",\"spans\":[{\"file_name\":\"a.rs\",\"line_start\":1}],\"rendered\":null}}\n",
        );
        let summary = parse_diagnostics(out);
        assert_eq!(summary.total(), 0);
        assert!(summary.groups.is_empty());
        assert!(summary.rendered.is_empty());
    }

    #[test]
    fn diagnostic_without_code_groups_by_message_text() {
        let out = "{\"reason\":\"compiler-message\",\"message\":{\"message\":\"expected `;`\",\
                   \"code\":null,\"level\":\"error\",\
                   \"spans\":[{\"file_name\":\"a.rs\",\"line_start\":3}],\"rendered\":null}}\n";
        let summary = parse_diagnostics(out);
        assert_eq!(summary.errors, 1);
        assert_eq!(
            summary.groups.get("expected `;`"),
            Some(&vec!["a.rs:3".to_string()])
        );
    }

    #[test]
    fn summary_reports_all_groups_beyond_display_limit() {
        let out: String = (0..21)
            .map(|i| message("error", Some(&format!("clippy::l{i:02}")), "a.rs", i + 1) + "\n")
            .collect();
        let lines = summary_lines(&parse_diagnostics(&out), "Scope");
        assert!(
            lines.iter().any(|l| l == "  ... and 1 more lint types"),
            "{lines:?}"
        );
        assert!(
            lines
                .iter()
                .any(|l| l == "Total: 21 diagnostics across 21 lint types"),
            "{lines:?}"
        );
        assert_eq!(lines.iter().filter(|l| l.starts_with("  [")).count(), 20);
    }

    #[test]
    fn summary_truncates_locations_per_group() {
        let out: String = (1..=5)
            .map(|i| message("error", Some("clippy::x"), "a.rs", i) + "\n")
            .collect();
        let lines = summary_lines(&parse_diagnostics(&out), "Scope");
        assert!(lines.iter().any(|l| l == "  [  5] clippy::x"), "{lines:?}");
        assert!(
            lines.iter().any(|l| l == "        ... and 2 more"),
            "{lines:?}"
        );
        assert_eq!(
            lines
                .iter()
                .filter(|l| l.starts_with("        a.rs:"))
                .count(),
            3
        );
    }

    #[test]
    fn summary_is_empty_without_diagnostics() {
        assert!(summary_lines(&LintSummary::default(), "Scope").is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn verdict_follows_exit_status_not_parsed_counts() {
        use std::os::unix::process::ExitStatusExt;
        use std::process::ExitStatus;

        let none = LintSummary::default();
        assert!(verdict(ExitStatus::from_raw(0), &none).is_ok());
        // Failed child with nothing parsed (e.g. colored or unparseable output).
        assert!(verdict(ExitStatus::from_raw(1 << 8), &none).is_err());
    }
}
