//! A malformed ignore pattern is reported once, on stderr, with its line, while
//! the remaining patterns still apply and the JSON report stays byte-stable.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn project(ignore: &str, extra: bool) -> (tempfile::TempDir, PathBuf) {
    let tmp = tempfile::tempdir().unwrap_or_else(|e| panic!("tempdir: {e}"));
    let root = fs::canonicalize(tmp.path()).unwrap_or_else(|e| panic!("canonicalize: {e}"));
    let git = Command::new("git")
        .args(["init", "-q", "--initial-branch", "main"])
        .current_dir(&root)
        .status()
        .unwrap_or_else(|e| panic!("git init: {e}"));
    assert!(git.success(), "git init failed");
    fs::write(root.join(".ignore"), ignore).unwrap_or_else(|e| panic!("write ignore: {e}"));
    fs::write(root.join("omitted.rs"), "pub fn handle(flag: bool) {}\n")
        .unwrap_or_else(|e| panic!("write omitted: {e}"));
    if extra {
        fs::write(root.join("selected.rs"), "pub fn selected(flag: bool) {}\n")
            .unwrap_or_else(|e| panic!("write selected: {e}"));
    }
    (tmp, root)
}

fn check(root: &Path, jobs: &str) -> Output {
    Command::new(env!("CARGO_BIN_EXE_sloplint"))
        .current_dir(root)
        .args(["check", "--no-cache", "--format", "json", "--fail-on", "never"])
        .args(["--jobs", jobs])
        .output()
        .unwrap_or_else(|e| panic!("spawn sloplint: {e}"))
}

#[derive(serde::Deserialize)]
struct JsonReport {
    summary: JsonSummary,
}

#[derive(serde::Deserialize)]
struct JsonSummary {
    files: u64,
}

fn files_in(stdout: &[u8]) -> u64 {
    sonic_rs::from_slice::<JsonReport>(stdout)
        .unwrap_or_else(|e| panic!("stdout is not the JSON report: {e}"))
        .summary
        .files
}

#[test]
fn a_malformed_pattern_is_reported_once_with_its_line() {
    let (_tmp, root) = project("{foo\nomitted.rs\n", true);
    let out = check(&root, "1");
    assert!(out.status.success(), "a malformed pattern is not a failure");
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    let warnings: Vec<&str> = stderr
        .lines()
        .filter(|line| line.contains(".ignore"))
        .collect();
    assert_eq!(warnings.len(), 1, "one warning, got: {stderr}");
    assert!(
        warnings[0].contains("line 1"),
        "the warning names the offending line: {stderr}"
    );
    assert_eq!(files_in(&out.stdout), 1, "the valid pattern stays applied");
}

#[test]
fn a_valid_ignore_file_warns_about_nothing() {
    let (_tmp, root) = project("omitted.rs\n", true);
    let out = check(&root, "1");
    assert!(out.status.success());
    assert!(
        out.stderr.is_empty(),
        "a clean ignore file warns about nothing: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(files_in(&out.stdout), 1);
}

#[test]
fn the_report_and_the_warning_are_stable_across_worker_counts() {
    let (_tmp, root) = project("{foo\nomitted.rs\n", true);
    let one = check(&root, "1");
    let four = check(&root, "4");
    assert_eq!(one.stdout, four.stdout, "JSON stdout is worker-independent");
    assert_eq!(one.stderr, four.stderr, "the warning is worker-independent");
    assert_eq!(files_in(&one.stdout), 1);
}

#[test]
fn checkout_controlled_terminal_controls_are_escaped_in_the_warning() {
    let (_tmp, root) = project("{foo\u{1b}[2J\nomitted.rs\n", true);
    let out = check(&root, "1");
    assert!(out.status.success());
    assert!(
        !out.stderr.contains(&0x1b),
        "stderr must not contain a raw escape byte: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("\\x1b"),
        "stderr must show the escape byte: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[cfg(target_os = "linux")]
#[test]
fn a_full_stderr_does_not_prevent_the_json_report() {
    use std::fs::OpenOptions;
    use std::process::Stdio;

    let (_tmp, root) = project("{foo\nomitted.rs\n", true);
    let full = OpenOptions::new()
        .write(true)
        .open("/dev/full")
        .unwrap_or_else(|e| panic!("open /dev/full: {e}"));
    let out = Command::new(env!("CARGO_BIN_EXE_sloplint"))
        .current_dir(&root)
        .args(["check", "--no-cache", "--format", "json", "--fail-on", "never"])
        .stderr(Stdio::from(full))
        .output()
        .unwrap_or_else(|e| panic!("spawn sloplint: {e}"));
    assert!(
        out.status.success(),
        "warning output must not panic or change the exit status: {out:?}"
    );
    assert_eq!(files_in(&out.stdout), 1, "the report is still written");
}

#[test]
fn the_baseline_command_reports_the_malformed_pattern() {
    let (_tmp, root) = project("{foo\nomitted.rs\n", true);
    let out = Command::new(env!("CARGO_BIN_EXE_sloplint"))
        .current_dir(&root)
        .args(["baseline", "--no-cache"])
        .output()
        .unwrap_or_else(|e| panic!("spawn sloplint: {e}"));
    assert!(out.status.success(), "baseline failed: {out:?}");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains(".ignore") && stderr.contains("line 1"),
        "baseline must report the malformed pattern: {stderr}"
    );
}
