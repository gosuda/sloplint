//! A baseline must never overwrite a file the same run analyzes. Recording onto a
//! source or manifest input is refused before the walk, and a data skip is not
//! turned into a baseline that reports itself as skipped on every run.

use std::fs;
use std::path::{Path, PathBuf};

use sloplint::{RunError, RunOptions, run};
use sloplint_core::config::{Mode, Strictness};

fn project(baseline: &str) -> (tempfile::TempDir, PathBuf) {
    let tmp = tempfile::tempdir().unwrap_or_else(|e| panic!("tempdir: {e}"));
    let root = std::fs::canonicalize(tmp.path()).unwrap_or_else(|e| panic!("canonicalize: {e}"));
    fs::write(
        root.join("sloplint.toml"),
        format!("[project]\nbaseline = \"{baseline}\"\n"),
    )
    .unwrap_or_else(|e| panic!("write config: {e}"));
    fs::create_dir_all(root.join("src")).unwrap_or_else(|e| panic!("mkdir src: {e}"));
    fs::write(
        root.join("src/lib.rs"),
        "pub fn handle(flag: bool) {}\n",
    )
    .unwrap_or_else(|e| panic!("write source: {e}"));
    (tmp, root)
}

fn record_options(root: &Path) -> RunOptions {
    options(root, true)
}

fn check_options(root: &Path) -> RunOptions {
    options(root, false)
}

fn options(root: &Path, write_baseline: bool) -> RunOptions {
    RunOptions {
        cwd: root.to_path_buf(),
        root: Some(root.to_path_buf()),
        strictness: Some(Strictness::Standard),
        mode: Some(Mode::Threshold),
        use_cache: false,
        write_baseline,
        ..RunOptions::default()
    }
}

#[test]
fn recording_onto_a_source_input_is_refused() {
    let (_tmp, root) = project("testdata/ledger.rs");
    fs::create_dir_all(root.join("testdata")).unwrap_or_else(|e| panic!("mkdir: {e}"));
    let original = "pub fn ledger(flag: bool) {}\n";
    fs::write(root.join("testdata/ledger.rs"), original).unwrap_or_else(|e| panic!("write: {e}"));

    let Err(error) = run(&record_options(&root)) else {
        panic!("recording a baseline onto an analyzed source must fail");
    };
    let RunError::BaselineIsInput { role, .. } = error else {
        panic!("expected the analyzed-input refusal, got: {error}");
    };
    assert_eq!(role, "source");
    let after = fs::read_to_string(root.join("testdata/ledger.rs"))
        .unwrap_or_else(|e| panic!("read back: {e}"));
    assert_eq!(after, original, "the analyzed source is untouched");
}

#[test]
fn recording_onto_a_manifest_input_is_refused() {
    let (_tmp, root) = project("package.json");
    let original = "{\n  \"name\": \"fixture\"\n}\n";
    fs::write(root.join("package.json"), original).unwrap_or_else(|e| panic!("write: {e}"));

    let Err(RunError::BaselineIsInput { role, .. }) = run(&record_options(&root)) else {
        panic!("recording a baseline onto a manifest must fail");
    };
    assert_eq!(role, "manifest");
    let after =
        fs::read_to_string(root.join("package.json")).unwrap_or_else(|e| panic!("read back: {e}"));
    assert_eq!(after, original, "the manifest is untouched");
}

#[test]
fn a_data_destination_is_excluded_from_the_run() {
    let (_tmp, root) = project("testdata/ledger.json");
    fs::create_dir_all(root.join("testdata")).unwrap_or_else(|e| panic!("mkdir: {e}"));
    let flagged = root.join("testdata/flagged.rs");
    fs::write(&flagged, "pub fn allowed(name: &str) {}\n")
        .unwrap_or_else(|e| panic!("write flagged: {e}"));

    let first = run(&record_options(&root)).unwrap_or_else(|e| panic!("first record: {e}"));
    assert_eq!(first.summary.skipped, 1, "the fixture beside the baseline is still skipped");
    let written = fs::read(root.join("testdata/ledger.json")).unwrap_or_else(|e| panic!("read: {e}"));
    let second = run(&record_options(&root)).unwrap_or_else(|e| panic!("second record: {e}"));
    assert_eq!(
        fs::read(root.join("testdata/ledger.json")).unwrap_or_else(|e| panic!("read: {e}")),
        written,
        "a repeated record is byte-identical"
    );
    assert_eq!(second.summary.skipped, 1, "the baseline does not count as skipped");
    let checked = run(&check_options(&root)).unwrap_or_else(|e| panic!("check: {e}"));
    assert_eq!(checked.summary.skipped, 1);
}

#[test]
fn a_check_run_still_analyzes_the_named_baseline_path() {
    let (_tmp, root) = project("src/app.rs");
    let app = root.join("src/app.rs");
    fs::write(&app, "pub fn handle(flag: bool) {}\n")
        .unwrap_or_else(|e| panic!("write app: {e}"));

    let checked = run(&check_options(&root)).unwrap_or_else(|e| panic!("check: {e}"));
    assert!(
        checked
            .findings
            .iter()
            .any(|finding| finding.path.as_ref() == "src/app.rs"),
        "a check run still analyzes the named baseline path"
    );
}

#[test]
fn a_missing_manifest_destination_is_refused_before_creation() {
    let (_tmp, root) = project("package.json");

    let Err(RunError::BaselineIsInput { role, .. }) = run(&record_options(&root)) else {
        panic!("a missing manifest destination must be refused");
    };
    assert_eq!(role, "manifest");
    assert!(
        !root.join("package.json").exists(),
        "the refusal creates no file at the destination"
    );
}
