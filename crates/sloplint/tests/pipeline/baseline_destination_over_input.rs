//! A baseline must never overwrite a file the same run analyzes. Recording onto a
//! source or manifest input is refused before the walk, and a data skip is not
//! turned into a baseline that reports itself as skipped on every run.

use std::fs;
use std::path::{Path, PathBuf};

use sloplint::{RunError, RunOptions, run};
use sloplint_core::FailOn;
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
    let (_tmp, root) = project("src/ledger.rs");
    let original = "pub fn ledger(flag: bool) {}\n";
    fs::write(root.join("src/ledger.rs"), original).unwrap_or_else(|e| panic!("write: {e}"));

    let Err(error) = run(&record_options(&root)) else {
        panic!("recording a baseline onto an analyzed source must fail");
    };
    let RunError::BaselineIsInput { role, .. } = error else {
        panic!("expected the analyzed-input refusal, got: {error}");
    };
    assert_eq!(role, "source");
    let after = fs::read_to_string(root.join("src/ledger.rs"))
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
    assert_eq!(
        first.summary.skipped, 1,
        "the fixture beside the baseline is still skipped"
    );
    let written =
        fs::read(root.join("testdata/ledger.json")).unwrap_or_else(|e| panic!("read: {e}"));
    let second = run(&record_options(&root)).unwrap_or_else(|e| panic!("second record: {e}"));
    assert_eq!(
        fs::read(root.join("testdata/ledger.json")).unwrap_or_else(|e| panic!("read: {e}")),
        written,
        "a repeated record is byte-identical"
    );
    assert_eq!(
        second.summary.skipped, 1,
        "the baseline does not count as skipped"
    );
    let checked = run(&check_options(&root)).unwrap_or_else(|e| panic!("check: {e}"));
    assert_eq!(checked.summary.skipped, 1);
}

#[test]
fn a_missing_data_destination_with_a_source_extension_is_refused() {
    let (_tmp, root) = project("testdata/ledger.rs");
    fs::create_dir_all(root.join("testdata")).unwrap_or_else(|e| panic!("mkdir: {e}"));

    let Err(RunError::BaselineIsInput { role, .. }) = run(&record_options(&root)) else {
        panic!("a data-glob path that looks like a source must be refused");
    };
    assert_eq!(role, "source");
    assert!(
        !root.join("testdata/ledger.rs").exists(),
        "the refusal creates no file at the destination"
    );
}

#[test]
fn a_data_baseline_does_not_fail_its_own_ratchet_skip_gate() {
    let (_tmp, root) = project("testdata/ledger.json");
    fs::create_dir_all(root.join("testdata")).unwrap_or_else(|e| panic!("mkdir: {e}"));
    let mut record = record_options(&root);
    record.mode = Some(Mode::Ratchet);
    record.fail_on_skipped = true;
    run(&record).unwrap_or_else(|e| panic!("record: {e}"));

    let mut check = check_options(&root);
    check.mode = Some(Mode::Ratchet);
    check.fail_on_skipped = true;
    let checked = sloplint::execute(&check).unwrap_or_else(|e| panic!("check: {e}"));
    assert!(
        !checked.decision.failed,
        "the baseline must not report itself as newly skipped: {:?}",
        checked.report.skipped_gate
    );
}

#[test]
fn a_missing_excluded_destination_with_a_source_extension_is_refused() {
    let (_tmp, root) = project("excluded/ledger.rs");
    fs::write(
        root.join("sloplint.toml"),
        "[project]\nbaseline = \"excluded/ledger.rs\"\nexclude = [\"excluded/**\"]\n",
    )
    .unwrap_or_else(|e| panic!("write config: {e}"));
    fs::create_dir_all(root.join("excluded")).unwrap_or_else(|e| panic!("mkdir excluded: {e}"));

    let Err(RunError::BaselineIsInput { role, .. }) = run(&record_options(&root)) else {
        panic!("an excluded path that looks like a source must be refused");
    };
    assert_eq!(role, "source");
    assert!(
        !root.join("excluded/ledger.rs").exists(),
        "the refusal creates no file at the destination"
    );
}

/// Prints the capability skip, or fails when SLOPLINT_REQUIRE_FS_CAPS demands it.
fn skip_unless_fs_caps_required(context: &str, error: &std::io::Error) {
    if std::env::var_os("SLOPLINT_REQUIRE_FS_CAPS").is_some_and(|value| !value.is_empty()) {
        panic!("SLOPLINT_REQUIRE_FS_CAPS is set but the capability is missing: {context}: {error}");
    }
    eprintln!("SKIP (capability unavailable) {context}: {error}");
}

#[cfg(unix)]
fn plant_file_link(target: &Path, link: &Path) -> std::io::Result<()> {
    std::os::unix::fs::symlink(target, link)
}

#[cfg(windows)]
fn plant_file_link(target: &Path, link: &Path) -> std::io::Result<()> {
    std::os::windows::fs::symlink_file(target, link)
}

#[cfg(unix)]
fn link_privilege_missing(_error: &std::io::Error) -> bool {
    false
}

#[cfg(windows)]
fn link_privilege_missing(error: &std::io::Error) -> bool {
    error.raw_os_error() == Some(1314)
}

#[test]
fn a_destination_linked_to_a_source_input_is_refused() {
    let (_tmp, root) = project("alias.json");
    let target = root.join("src/lib.rs");
    let prior = "{\"version\":1,\"findings\":[],\"skipped\":[]}\n";
    fs::write(&target, prior).unwrap_or_else(|e| panic!("write target: {e}"));
    let link = root.join("alias.json");
    if let Err(error) = plant_file_link(&target, &link) {
        if link_privilege_missing(&error) {
            skip_unless_fs_caps_required("create a file symlink", &error);
            return;
        }
        panic!("symlink: {error}");
    }

    let Err(RunError::BaselineIsInput { role, .. }) = run(&record_options(&root)) else {
        panic!("a baseline link whose target the run analyzes must fail");
    };
    assert_eq!(role, "source");
    assert_eq!(
        fs::read_to_string(&target).unwrap_or_else(|e| panic!("read target: {e}")),
        prior,
        "the analyzed link target is untouched"
    );
}

#[test]
fn a_check_run_keeps_a_non_data_skip_at_the_baseline_path_visible() {
    let (_tmp, root) = project("src/app.rs");
    let target = root.join("src/lib.rs");
    let link = root.join("src/app.rs");
    if let Err(error) = plant_file_link(&target, &link) {
        if link_privilege_missing(&error) {
            skip_unless_fs_caps_required("create a file symlink", &error);
            return;
        }
        panic!("symlink: {error}");
    }

    let mut check = check_options(&root);
    check.fail_on = Some(FailOn::Never);
    check.fail_on_skipped = true;
    let checked = sloplint::execute(&check).unwrap_or_else(|e| panic!("check: {e}"));
    assert!(
        checked.decision.failed,
        "a symlink at the baseline path must still fail the skip gate"
    );
    assert!(
        checked.report.skipped_gate.iter().any(|entry| {
            entry.path.as_ref() == "src/app.rs" && entry.reason.as_ref() == "symlink"
        }),
        "the gate names the non-data skip at the baseline path: {:?}",
        checked.report.skipped_gate
    );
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
