//! Binary-level tests for `cargo xtask loc-report` on scratch workspaces.
//!
//! Each test builds a tree under `std::env::temp_dir()`, runs the xtask
//! binary there, and removes the directory on drop.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

struct Scratch {
    dir: PathBuf,
}

impl Scratch {
    /// Creates `<tmp>/<name>_<pid>/src/main.rs` (one line).
    fn new(name: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("xtask_loc_report_{name}_{}", std::process::id()));
        if dir.exists() {
            fs::remove_dir_all(&dir).unwrap();
        }
        fs::create_dir_all(dir.join("src")).unwrap();
        fs::write(dir.join("src/main.rs"), "fn main() {}\n").unwrap();
        Self { dir }
    }

    fn path(&self) -> &Path {
        &self.dir
    }

    fn write(&self, rel: &str, content: &[u8]) {
        let p = self.dir.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, content).unwrap();
    }

    fn loc_report(&self) -> Output {
        Command::new(env!("CARGO_BIN_EXE_xtask"))
            .arg("loc-report")
            .current_dir(&self.dir)
            .output()
            .unwrap()
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        if let Err(e) = fs::remove_dir_all(&self.dir) {
            eprintln!("cleanup {}: {e}", self.dir.display());
        }
    }
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// Returns the LINES column of the table row whose path ends with `suffix`.
fn row_lines(stdout: &str, suffix: &str) -> Option<usize> {
    stdout
        .lines()
        .find(|l| l.ends_with(suffix))
        .and_then(|l| l.split_whitespace().next())
        .and_then(|n| n.parse().ok())
}

fn assert_success(out: &Output) -> String {
    let stdout = text(&out.stdout);
    let stderr = text(&out.stderr);
    assert!(
        out.status.success(),
        "status={:?}\nstdout:\n{stdout}\nstderr:\n{stderr}",
        out.status
    );
    stdout
}

/// IO-01: a directory symlink inside the tree is not followed.
#[cfg(unix)]
#[test]
fn symlink_to_directory_is_not_followed() {
    let scratch = Scratch::new("symlink_dir");
    std::os::unix::fs::symlink(scratch.path().join("src"), scratch.path().join("src/link"))
        .unwrap();

    let stdout = assert_success(&scratch.loc_report());
    assert!(
        stdout.contains("Total files scanned: 1"),
        "stdout:\n{stdout}"
    );
    assert!(!stdout.contains("src/link/"), "stdout:\n{stdout}");
}

/// IO-01 boundary: a symlink to a `.rs` file is skipped, not double counted.
#[cfg(unix)]
#[test]
fn symlink_to_file_is_skipped() {
    let scratch = Scratch::new("symlink_file");
    std::os::unix::fs::symlink(
        scratch.path().join("src/main.rs"),
        scratch.path().join("src/alias.rs"),
    )
    .unwrap();

    let stdout = assert_success(&scratch.loc_report());
    assert!(
        stdout.contains("Total files scanned: 1"),
        "stdout:\n{stdout}"
    );
    assert!(!stdout.contains("alias.rs"), "stdout:\n{stdout}");
}

/// ERR-02: a non-UTF-8 `.rs` file is counted on bytes instead of aborting.
#[test]
fn non_utf8_file_is_counted() {
    let scratch = Scratch::new("non_utf8");
    scratch.write("src/bad.rs", b"fn main() {}\n\xff\xfe\n");

    let stdout = assert_success(&scratch.loc_report());
    assert!(
        stdout.contains("Total files scanned: 2"),
        "stdout:\n{stdout}"
    );
    assert_eq!(
        row_lines(&stdout, "src/bad.rs"),
        Some(2),
        "stdout:\n{stdout}"
    );
}

/// ERR-02: an unreadable subdirectory is reported as skipped; the report
/// still completes with exit 0.
#[cfg(unix)]
#[test]
fn unreadable_subdirectory_is_skipped() {
    use std::os::unix::fs::PermissionsExt;

    struct RestorePerms(PathBuf);
    impl Drop for RestorePerms {
        fn drop(&mut self) {
            if let Err(e) = fs::set_permissions(&self.0, fs::Permissions::from_mode(0o755)) {
                eprintln!("restore perms {}: {e}", self.0.display());
            }
        }
    }

    let scratch = Scratch::new("unreadable_dir");
    scratch.write("src/locked/hidden.rs", b"fn h() {}\n");
    let locked = scratch.path().join("src/locked");
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
    let _restore = RestorePerms(locked.clone());
    if fs::read_dir(&locked).is_ok() {
        // Running with elevated privileges; the precondition does not hold.
        return;
    }

    let out = scratch.loc_report();
    let stdout = assert_success(&out);
    let stderr = text(&out.stderr);
    assert!(
        stdout.contains("Total files scanned: 1"),
        "stdout:\n{stdout}"
    );
    assert!(
        stdout.contains("Skipped (unreadable): 1"),
        "stdout:\n{stdout}"
    );
    assert!(stderr.contains("[SKIP]"), "stderr:\n{stderr}");
}

/// LOGIC-01: module directories named `audit` or `target` below the root
/// are scanned.
#[test]
fn nested_audit_and_target_modules_are_scanned() {
    let scratch = Scratch::new("nested_names");
    scratch.write("src/audit/big.rs", "fn f() {}\n".repeat(900).as_bytes());
    scratch.write("src/target/mod.rs", b"pub fn t() {}\n");

    let stdout = assert_success(&scratch.loc_report());
    assert!(
        stdout.contains("Total files scanned: 3"),
        "stdout:\n{stdout}"
    );
    assert!(
        stdout.contains("[!!] src/audit/big.rs"),
        "stdout:\n{stdout}"
    );
    assert!(
        stdout.contains("strong warn (>800 LOC): 1"),
        "stdout:\n{stdout}"
    );
}

/// LOGIC-01 boundary: root-level `audit/` stays excluded.
#[test]
fn root_audit_directory_is_excluded() {
    let scratch = Scratch::new("root_audit");
    scratch.write("audit/x.rs", b"fn x() {}\n");

    let stdout = assert_success(&scratch.loc_report());
    assert!(
        stdout.contains("Total files scanned: 1"),
        "stdout:\n{stdout}"
    );
    assert!(!stdout.contains("audit/x.rs"), "stdout:\n{stdout}");
}

/// LOGIC-01 boundary: a nested `target/` is excluded only when it carries
/// cargo's `CACHEDIR.TAG` marker.
#[test]
fn nested_target_excluded_only_with_cachedir_tag() {
    let scratch = Scratch::new("nested_target");
    scratch.write("examples/a/src/lib.rs", b"pub fn a() {}\n");
    scratch.write(
        "examples/a/target/CACHEDIR.TAG",
        b"Signature: 8a477f597d28d172789f06886806bc55\n",
    );
    scratch.write(
        "examples/a/target/debug/build/out.rs",
        b"fn generated() {}\n",
    );
    scratch.write("examples/b/target/mod.rs", b"pub fn b() {}\n");

    let stdout = assert_success(&scratch.loc_report());
    assert!(
        stdout.contains("Total files scanned: 3"),
        "stdout:\n{stdout}"
    );
    assert!(!stdout.contains("examples/a/target/"), "stdout:\n{stdout}");
    assert!(
        stdout.contains("examples/b/target/mod.rs"),
        "stdout:\n{stdout}"
    );
}
