use std::fs::{self, ReadDir};
use std::path::{Path, PathBuf};

const WARN_THRESHOLD: usize = 500;
const STRONG_WARN_THRESHOLD: usize = 800;
/// Directory nesting bound below the workspace root.
const MAX_DEPTH: usize = 64;

struct FileLoc {
    path: PathBuf,
    lines: usize,
}

/// Walk result; `skipped` counts entries that could not be read.
#[derive(Default)]
struct Walk {
    files: Vec<FileLoc>,
    skipped: usize,
}

impl Walk {
    fn skip(&mut self, path: &Path, reason: &dyn std::fmt::Display) {
        self.skipped += 1;
        eprintln!("[SKIP] {}: {reason}", path.display());
    }
}

pub fn run_loc_report() -> Result<(), String> {
    println!("--- File LOC report (workspace .rs files) ---\n");

    let workspace_root =
        std::env::current_dir().map_err(|e| format!("Failed to get current directory: {e}"))?;

    let walk = collect_rs_files(&workspace_root)?;
    let mut files = walk.files;
    files.sort_by_key(|b| std::cmp::Reverse(b.lines));

    let mut warn_count = 0_usize;
    let mut strong_warn_count = 0_usize;

    println!("{:>6}  FILE", "LINES");
    println!("{}", "-".repeat(78));

    for f in &files {
        let rel = f.path.strip_prefix(&workspace_root).unwrap_or(&f.path);
        let tag = match f.lines {
            n if n > STRONG_WARN_THRESHOLD => {
                strong_warn_count += 1;
                "[!!]"
            }
            n if n > WARN_THRESHOLD => {
                warn_count += 1;
                "[! ]"
            }
            _ => "    ",
        };
        println!("{:>6}  {tag} {}", f.lines, rel.display());
    }

    println!("\n{}", "=".repeat(78));
    println!("Total files scanned: {}", files.len());
    println!("Skipped (unreadable): {}", walk.skipped);
    println!("  [! ] warn (>{WARN_THRESHOLD} LOC):        {warn_count}");
    println!("  [!!] strong warn (>{STRONG_WARN_THRESHOLD} LOC): {strong_warn_count}");
    println!("{}", "=".repeat(78));

    if strong_warn_count > 0 {
        println!(
            "\n[WARN] {strong_warn_count} file(s) exceed {STRONG_WARN_THRESHOLD} LOC. Consider splitting."
        );
    } else if warn_count > 0 {
        println!("\n[INFO] {warn_count} file(s) exceed {WARN_THRESHOLD} LOC.");
    } else {
        println!("\n[PASS] All files within size targets.");
    }

    // Always succeed: this is a soft signal, not a build gate.
    Ok(())
}

/// Walks `root`; only an unreadable root is fatal (nothing to report).
fn collect_rs_files(root: &Path) -> Result<Walk, String> {
    let entries = fs::read_dir(root).map_err(|e| format!("read_dir {}: {e}", root.display()))?;
    let mut walk = Walk::default();
    visit_entries(root, entries, 0, &mut walk);
    Ok(walk)
}

fn visit_dir(dir: &Path, depth: usize, walk: &mut Walk) {
    match fs::read_dir(dir) {
        Ok(entries) => visit_entries(dir, entries, depth, walk),
        Err(e) => walk.skip(dir, &e),
    }
}

fn visit_entries(dir: &Path, entries: ReadDir, depth: usize, walk: &mut Walk) {
    for entry in entries {
        let entry = match entry {
            Ok(e) => e,
            Err(e) => {
                walk.skip(dir, &e);
                continue;
            }
        };
        let path = entry.path();
        // `file_type()` does not follow symlinks; links are never traversed.
        let file_type = match entry.file_type() {
            Ok(t) => t,
            Err(e) => {
                walk.skip(&path, &e);
                continue;
            }
        };
        if file_type.is_symlink() {
            continue;
        }

        if file_type.is_dir() {
            if is_excluded_dir(&path, depth) {
                continue;
            }
            if depth >= MAX_DEPTH {
                walk.skip(&path, &format!("nesting exceeds {MAX_DEPTH}"));
                continue;
            }
            visit_dir(&path, depth + 1, walk);
            continue;
        }

        if !file_type.is_file() || path.extension().and_then(|e| e.to_str()) != Some("rs") {
            continue;
        }

        match fs::read(&path) {
            Ok(bytes) => walk.files.push(FileLoc {
                lines: count_lines(&bytes),
                path,
            }),
            Err(e) => walk.skip(&path, &e),
        }
    }
}

/// Exclusions are anchored by depth (0 = directly under the workspace root).
///
/// Report directory and hidden directories only at the root; VCS and package directories
/// at any depth; `target` at the root, or nested only when it carries cargo's
/// `CACHEDIR.TAG` marker, so a `target` module directory is scanned.
fn is_excluded_dir(path: &Path, depth: usize) -> bool {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    match name {
        ".git" | "node_modules" => true,
        "audit" => depth == 0,
        hidden if hidden.starts_with('.') => depth == 0,
        "target" => depth == 0 || path.join("CACHEDIR.TAG").is_file(),
        _ => false,
    }
}

/// Line count on bytes; matches `str::lines` for valid UTF-8 (a final
/// unterminated line counts).
fn count_lines(bytes: &[u8]) -> usize {
    let newlines = bytes.iter().filter(|&&b| b == b'\n').count();
    match bytes.last() {
        None | Some(b'\n') => newlines,
        Some(_) => newlines + 1,
    }
}

#[cfg(test)]
mod tests {
    use super::{MAX_DEPTH, Walk, collect_rs_files, count_lines, is_excluded_dir};
    use std::fs;
    use std::path::{Path, PathBuf};

    struct Scratch(PathBuf);
    impl Scratch {
        fn new(name: &str) -> Self {
            let dir =
                std::env::temp_dir().join(format!("xtask_loc_unit_{name}_{}", std::process::id()));
            if dir.exists() {
                fs::remove_dir_all(&dir).unwrap();
            }
            fs::create_dir_all(dir.join("src")).unwrap();
            fs::write(dir.join("src/main.rs"), "fn main() {}\n").unwrap();
            Self(dir)
        }
    }
    impl Drop for Scratch {
        fn drop(&mut self) {
            if let Err(e) = fs::remove_dir_all(&self.0) {
                eprintln!("cleanup {}: {e}", self.0.display());
            }
        }
    }

    fn walk(root: &Path) -> Walk {
        collect_rs_files(root).unwrap()
    }

    #[test]
    fn count_lines_boundaries() {
        assert_eq!(count_lines(b""), 0);
        assert_eq!(count_lines(b"\n"), 1);
        assert_eq!(count_lines(b"a"), 1);
        assert_eq!(count_lines(b"a\n"), 1);
        assert_eq!(count_lines(b"a\nb"), 2);
        assert_eq!(count_lines(b"a\r\nb\r\n"), 2);
        assert_eq!(count_lines(b"fn main() {}\n\xff\xfe\n"), 2);
    }

    #[test]
    fn exclusions_are_anchored_by_depth() {
        assert!(is_excluded_dir(Path::new("/w/audit"), 0));
        assert!(!is_excluded_dir(Path::new("/w/src/audit"), 1));
        assert!(is_excluded_dir(Path::new("/w/.tooling"), 0));
        assert!(!is_excluded_dir(Path::new("/w/x/.tooling"), 1));
        assert!(is_excluded_dir(Path::new("/w/a/b/.git"), 2));
        assert!(is_excluded_dir(Path::new("/w/a/node_modules"), 1));
        assert!(is_excluded_dir(Path::new("/w/target"), 0));
        assert!(!is_excluded_dir(Path::new("/w/src/target"), 1));
        assert!(!is_excluded_dir(Path::new("/w/src/lib"), 1));
    }

    /// IO-01: directories nested deeper than `MAX_DEPTH` are skipped and
    /// counted.
    #[test]
    fn depth_bound_skips_deep_directories() {
        let s = Scratch::new("depth");
        let mut deep = s.0.clone();
        for i in 0..=MAX_DEPTH + 1 {
            deep.push(format!("d{i}"));
        }
        fs::create_dir_all(&deep).unwrap();
        fs::write(deep.join("deep.rs"), "fn d() {}\n").unwrap();
        let w = walk(&s.0);
        assert_eq!(w.files.len(), 1);
        assert_eq!(w.skipped, 1);
    }
}
