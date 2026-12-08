mod dashboard;
mod detail;
mod lint;
mod loc_report;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let subcommand = args.get(1).map(String::as_str);

    let result = match subcommand {
        Some("lint-prod") => lint::run_lint_production(),
        Some("dashboard-prod") => dashboard::run_dashboard_production(),
        Some("detail-prod") => detail::run_detail_production(args.get(2).map(String::as_str)),
        Some("loc-report") => loc_report::run_loc_report(),
        Some("fix") => {
            eprintln!(
                "[DENIED] Automatic fixes are disabled. Every change must be manually reviewed."
            );
            Err("cargo xtask fix is disabled".to_string())
        }
        None | Some("help" | "-h" | "--help") => {
            print_help();
            Ok(())
        }
        Some(unknown) => {
            eprintln!("[FAIL] unknown command '{unknown}'; run `cargo xtask help`");
            std::process::exit(2);
        }
    };

    if let Err(e) = result {
        eprintln!("[FAIL] {e}");
        std::process::exit(1);
    }
}

fn print_help() {
    println!(
        "Usage: cargo xtask <COMMAND>

Commands:
  lint-prod         Strict CI-parity clippy: --workspace --all-targets --locked -- -D warnings,
                    then cargo doc --workspace --no-deps --locked with RUSTDOCFLAGS=-D warnings
                    (run before commit; passing here means CI will pass)
  dashboard-prod    Dashboard for production code only
  detail-prod [LINT]  Detailed warning report for production only
  loc-report        File size report. Warns at >500 LOC, strong-warns at >800.
                    Symlinks are not followed; unreadable entries are skipped.

Run from the workspace root.

Examples:
  cargo xtask lint-prod
  cargo xtask dashboard-prod
  cargo xtask detail-prod clippy::unwrap_used
  cargo xtask loc-report"
    );
}
