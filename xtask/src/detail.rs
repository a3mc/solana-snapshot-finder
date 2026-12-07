use std::collections::HashMap;
use std::process::{Command, Stdio};

use crate::dashboard::Diagnostic;

#[derive(Debug)]
struct WarningDetail {
    file: String,
    line: usize,
    lint_code: String,
    message: String,
}

fn collect_warnings(
    stdout: &str,
    workspace_root_str: &str,
    filter_lint: Option<&str>,
) -> Result<Vec<WarningDetail>, String> {
    let mut warnings: Vec<WarningDetail> = Vec::new();

    for line in stdout.lines() {
        if let Ok(diagnostic) = serde_json::from_str::<Diagnostic>(line) {
            if diagnostic.reason.as_deref() != Some("compiler-message") {
                continue;
            }

            if let Some(message) = diagnostic.message {
                if message.level.as_deref() != Some("warning") {
                    continue;
                }

                if let Some(code) = message.code {
                    if let Some(filter) = filter_lint
                        && !code.code.contains(filter)
                    {
                        continue;
                    }

                    if let Some(span) = message.spans.first() {
                        if span.file_name.starts_with('/')
                            && !span.file_name.starts_with(workspace_root_str)
                        {
                            continue;
                        }

                        let file_path = span
                            .file_name
                            .strip_prefix(&format!("{workspace_root_str}/"))
                            .unwrap_or(&span.file_name)
                            .to_string();

                        let msg = message
                            .rendered
                            .as_deref()
                            .unwrap_or("")
                            .lines()
                            .find(|l| l.starts_with("warning:"))
                            .unwrap_or("")
                            .strip_prefix("warning: ")
                            .unwrap_or("")
                            .to_string();

                        warnings.push(WarningDetail {
                            file: file_path,
                            line: span.line_start,
                            lint_code: code.code.clone(),
                            message: msg,
                        });
                    }
                }
            }
        }
    }

    warnings.sort_by(|a, b| a.file.cmp(&b.file).then(a.line.cmp(&b.line)));
    Ok(warnings)
}

fn print_detail_report(warnings: &[WarningDetail]) {
    let mut by_lint: HashMap<String, Vec<&WarningDetail>> = HashMap::new();
    for w in warnings {
        by_lint.entry(w.lint_code.clone()).or_default().push(w);
    }

    let mut lint_list: Vec<_> = by_lint.iter().collect();
    lint_list.sort_by_key(|b| std::cmp::Reverse(b.1.len()));

    for (lint, items) in &lint_list {
        println!("\n|- {} [{} occurrences]", lint, items.len());

        for w in *items {
            println!("|  {}:{}", w.file, w.line);
            if !w.message.is_empty() {
                println!("|     {}", w.message);
            }
        }
    }

    println!("\n{}", "=".repeat(80));

    println!(
        "Total: {} production warnings across {} lint types",
        warnings.len(),
        by_lint.len()
    );
    println!("  Lint types: {}", by_lint.len());
    println!("{}", "=".repeat(80));

    if warnings.is_empty() {
        println!("\n[PASS] Production code: zero warnings");
    }
}

fn run_detail_inner(
    scope: &str,
    clippy_args: &[&str],
    filter_lint: Option<&str>,
) -> Result<(), String> {
    println!("--- {scope}: Detailed Warning Report ---\n");

    if let Some(lint) = filter_lint {
        println!("Filtering: {lint}\n");
    }

    let workspace_root =
        std::env::current_dir().map_err(|e| format!("Failed to get current directory: {e}"))?;
    let workspace_root_str = workspace_root.to_string_lossy();

    let output = Command::new("cargo")
        .args(clippy_args)
        .stderr(Stdio::null())
        .output()
        .map_err(|e| format!("Failed to run clippy: {e}"))?;

    let stdout = String::from_utf8_lossy(&output.stdout);
    let warnings = collect_warnings(&stdout, &workspace_root_str, filter_lint)?;
    print_detail_report(&warnings);

    Ok(())
}

pub fn run_detail_production(filter_lint: Option<&str>) -> Result<(), String> {
    run_detail_inner(
        "Production Code",
        &[
            "clippy",
            "--workspace",
            "--exclude",
            "xtask",
            "--bins",
            "--message-format=json",
            "--",
            "-W",
            "clippy::all",
        ],
        filter_lint,
    )
}
