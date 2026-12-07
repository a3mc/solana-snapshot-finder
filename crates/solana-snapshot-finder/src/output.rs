//! Writes the result of a run: one JSON document on stdout with `--json`,
//! console lines on stderr otherwise. Returns the exit code of
//! `docs/OUTPUT.md`. Uses `render` and `exit_code`; decides no outcome.

use std::io::{self, Write};

use solana_snapshot_finder_core::{Error, Report};

use crate::args::Args;
use crate::exit_code;
use crate::render::theme::Theme;
use crate::render::{console, json};

/// Writes `result` (`None`: Ctrl-C) and returns its exit code.
pub fn result(args: &Args, theme: Theme, result: Option<&Result<Report, Error>>) -> u8 {
    if args.json {
        let (code, document) = match result {
            None => (exit_code::INTERRUPTED, json::interrupted()),
            Some(Ok(report)) => report_document(report),
            Some(Err(err)) => (exit_code::for_error(err), json::error(err)),
        };
        write_lines(io::stdout().lock(), &[document]);
        return code;
    }
    let (code, lines) = match result {
        None => (
            exit_code::INTERRUPTED,
            vec![console::interrupted_line(theme)],
        ),
        Some(Ok(report)) => {
            let lines = if args.quiet {
                vec![console::result_line(report, theme)]
            } else {
                console::report(report, theme)
            };
            (exit_code::for_outcome(report.outcome()), lines)
        }
        Some(Err(err)) => (
            exit_code::for_error(err),
            vec![console::error_line(err, theme)],
        ),
    };
    write_console(args, &lines);
    code
}

/// Writes an internal error raised before the run; returns its exit code.
pub fn internal(args: &Args, theme: Theme, message: &str) -> u8 {
    if args.json {
        write_lines(io::stdout().lock(), &[json::internal(message)]);
    } else {
        write_console(args, &[console::message_line(message, theme)]);
    }
    exit_code::INTERNAL
}

/// A report that cannot be serialized is an `internal` error, so the
/// document and the exit code agree.
fn report_document(report: &Report) -> (u8, String) {
    match json::report(report) {
        Ok(document) => (exit_code::for_outcome(report.outcome()), document),
        Err(err) => (exit_code::INTERNAL, json::internal(&err.to_string())),
    }
}

/// Console lines on stderr, between empty lines unless `--quiet`.
fn write_console(args: &Args, lines: &[String]) {
    let mut out = io::stderr().lock();
    if args.quiet {
        write_lines(out, lines);
        return;
    }
    let _ = writeln!(out);
    write_lines(&mut out, lines);
    let _ = writeln!(out);
}

/// Stops at the first write error (reader gone, disk full); the exit code
/// still reports the run.
fn write_lines(mut out: impl Write, lines: &[String]) {
    for line in lines {
        if writeln!(out, "{line}").is_err() {
            return;
        }
    }
}
