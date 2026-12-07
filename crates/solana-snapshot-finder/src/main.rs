//! `solana-snapshot-finder` command-line entry point.
//!
//! Parses arguments, runs `Finder::run` until it ends or Ctrl-C, renders the
//! `Report`, exits with the code of `docs/OUTPUT.md`.

#![forbid(unsafe_code)]

mod args;
mod exit_code;
mod logging;
mod output;
mod progress_bar;
mod render;

use std::process::ExitCode;
use std::time::Duration;

use clap::Parser;
use solana_snapshot_finder_core::Finder;

use args::{Args, ColorArg};
use progress_bar::Bars;
use render::theme::Theme;

/// Wait for blocking-pool jobs left by a cancelled run (DNS lookup, file
/// I/O); the process exits without them after it.
const SHUTDOWN_GRACE: Duration = Duration::from_millis(500);

fn main() -> ExitCode {
    let args = Args::parse();
    let terminal = ::console::Term::stderr().is_term();
    // no-color.org: an empty value does not disable color; a command-line
    // argument overrides it.
    let no_color = std::env::var_os("NO_COLOR").is_some_and(|value| !value.is_empty());
    let color = match args.color {
        ColorArg::Always => true,
        ColorArg::Never => false,
        ColorArg::Auto => terminal && !no_color,
    };
    ::console::set_colors_enabled_stderr(color);
    logging::init(args.verbose, color);
    let theme = Theme::new(color, terminal);
    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(err) => {
            let message = format!("tokio runtime: {err}");
            return ExitCode::from(output::internal(&args, theme, &message));
        }
    };
    let bars = Bars::new(terminal && !args.json && !args.quiet);
    let finder = Finder::new(args.config());
    let result = runtime.block_on(async {
        tokio::select! {
            result = finder.run(&bars) => Some(result),
            () = ctrl_c() => None,
        }
    });
    bars.clear();
    let code = output::result(&args, theme, result.as_ref());
    runtime.shutdown_timeout(SHUTDOWN_GRACE);
    ExitCode::from(code)
}

/// Pending forever when the handler cannot be installed.
async fn ctrl_c() {
    if tokio::signal::ctrl_c().await.is_err() {
        std::future::pending::<()>().await;
    }
}
