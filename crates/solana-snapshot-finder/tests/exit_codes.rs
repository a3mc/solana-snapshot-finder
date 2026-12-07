//! Exit codes of the binary process (`docs/OUTPUT.md`) when the output
//! stream is closed, on Ctrl-C, and on an invalid environment variable; log
//! and color output on stderr. Every run uses `--rpc` on a refused loopback
//! port; none reaches a cluster.

use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const MISSING_DIR: &str = "/nonexistent-snapshot-finder-test-dir";

fn finder(snapshot_dir: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_solana-snapshot-finder"));
    command
        .arg("--snapshot-dir")
        .arg(snapshot_dir)
        .args(["--rpc", "http://127.0.0.1:1", "--attempts", "1"])
        .env_remove("RUST_LOG")
        .env_remove("NO_COLOR")
        .stdin(Stdio::null());
    command
}

fn closed_pipe() -> io::Result<io::PipeWriter> {
    let (reader, writer) = io::pipe()?;
    drop(reader);
    Ok(writer)
}

fn temp_dir(test: &str) -> io::Result<PathBuf> {
    let dir = std::env::temp_dir().join(format!("ssf-bin-{test}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

#[test]
fn closed_stdout_keeps_the_exit_code() {
    let status = finder(Path::new(MISSING_DIR))
        .arg("--json")
        .stdout(closed_pipe().unwrap())
        .stderr(Stdio::null())
        .status()
        .unwrap();
    assert_eq!(status.code(), Some(7));
}

#[test]
fn closed_stderr_keeps_the_exit_code() {
    let status = finder(Path::new(MISSING_DIR))
        .stdout(Stdio::null())
        .stderr(closed_pipe().unwrap())
        .status()
        .unwrap();
    assert_eq!(status.code(), Some(7));
}

/// stderr of a run that fails at the cluster RPC call (exit code 4).
fn rpc_failure_stderr(test: &str, args: &[&str], env: &[(&str, &str)]) -> io::Result<String> {
    let dir = temp_dir(test)?;
    let output = finder(&dir)
        .args(args)
        .envs(env.iter().copied())
        .stdout(Stdio::null())
        .output()?;
    std::fs::remove_dir_all(&dir)?;
    if output.status.code() != Some(4) {
        return Err(io::Error::other(format!("exit status {}", output.status)));
    }
    Ok(String::from_utf8_lossy(&output.stderr).into_owned())
}

/// A log event written to a closed stderr does not abort the run.
#[test]
fn closed_stderr_with_logs_keeps_the_exit_code_and_document() {
    let dir = temp_dir("closed-stderr-logs").unwrap();
    let status = finder(&dir)
        .arg("-v")
        .stdout(Stdio::null())
        .stderr(closed_pipe().unwrap())
        .status()
        .unwrap();
    assert_eq!(status.code(), Some(4));
    let output = finder(&dir)
        .args(["--json", "-v"])
        .stderr(closed_pipe().unwrap())
        .output()
        .unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(output.status.code(), Some(4));
    assert!(String::from_utf8_lossy(&output.stdout).contains("\"rpc_unreachable\""));
}

#[test]
fn logged_errors_carry_their_sources() {
    let stderr = rpc_failure_stderr("log-sources", &["-v"], &[]).unwrap();
    assert!(stderr.contains("error.sources"), "{stderr}");
}

#[test]
fn empty_rust_log_keeps_verbose() {
    let stderr = rpc_failure_stderr("empty-rust-log", &["-v"], &[("RUST_LOG", "")]).unwrap();
    assert!(stderr.contains("cluster RPC failed"), "{stderr}");
}

/// no-color.org: a command-line argument overrides `NO_COLOR`.
#[test]
fn color_always_overrides_no_color() {
    let colored =
        rpc_failure_stderr("color-always", &["--color", "always"], &[("NO_COLOR", "1")]).unwrap();
    assert!(colored.contains('\x1b'), "{colored}");
    let auto = rpc_failure_stderr("color-auto", &[], &[("NO_COLOR", "1")]).unwrap();
    assert!(!auto.contains('\x1b'), "{auto}");
}

#[test]
fn verbose_is_read_from_the_environment() {
    let run = |value: &str| {
        finder(Path::new(MISSING_DIR))
            .env("SNAPSHOT_FINDER_VERBOSE", value)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .unwrap()
            .code()
    };
    assert_eq!(run("x"), Some(2));
    assert_eq!(run("2"), Some(7));
}

/// The write check blocks in the blocking pool on a FIFO without a reader.
#[test]
fn interrupt_exits_while_a_file_operation_blocks() {
    let dir = temp_dir("interrupt").unwrap();
    let fifo = dir.join(".snapshot-finder-write-check");
    assert!(
        Command::new("mkfifo")
            .arg(&fifo)
            .status()
            .unwrap()
            .success()
    );
    let mut child = finder(&dir)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    // Time for the Ctrl-C handler to be installed.
    std::thread::sleep(Duration::from_secs(1));
    let pid = child.id().to_string();
    assert!(
        Command::new("kill")
            .args(["-INT", &pid])
            .status()
            .unwrap()
            .success()
    );
    let deadline = Instant::now() + Duration::from_secs(5);
    let code = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status.code();
        }
        if Instant::now() > deadline {
            child.kill().unwrap();
            child.wait().unwrap();
            break None;
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(code, Some(130));
}
