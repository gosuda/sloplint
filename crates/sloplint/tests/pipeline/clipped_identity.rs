//! A site on a line longer than the 160-character preview keeps an identity
//! from the whole line, so renames the preview cannot show stay new debt.
//!
//! O1: two function names on one long line shared the preview, so the ratchet
//! treated a rename as the same finding and reported no new debt.

use std::path::{Path, PathBuf};

use sloplint::{Report, RunOptions, run};
use sloplint_core::config::{Mode, Strictness};
use sloplint_core::{FailOn, Severity};

const PREFIX: &str = "/*";
const FILLER: usize = 170;

fn project() -> (tempfile::TempDir, PathBuf) {
    let tmp = tempfile::tempdir().unwrap_or_else(|e| panic!("tempdir: {e}"));
    let root = std::fs::canonicalize(tmp.path()).unwrap_or_else(|e| panic!("canonicalize: {e}"));
    put(&root, "sloplint.toml", "[project]\nfail_on = \"never\"\n");
    (tmp, root)
}

fn put(root: &Path, rel: &str, body: &str) {
    let path = root.join(rel);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)
            .unwrap_or_else(|e| panic!("could not create parent for {rel}: {e}"));
    }
    std::fs::write(&path, body).unwrap_or_else(|e| panic!("could not write fixture {rel}: {e}"));
}

fn long_line(filler: &str, name: &str) -> String {
    format!("{PREFIX}{filler}*/ pub fn {name}() {{}}\n")
}

fn options(root: &Path, mode: Mode) -> RunOptions {
    RunOptions {
        cwd: root.to_path_buf(),
        root: Some(root.to_path_buf()),
        strictness: Some(Strictness::Standard),
        mode: Some(mode),
        fail_on: Some(FailOn::At(Severity::Minor)),
        use_cache: false,
        jobs: 2,
        ..RunOptions::default()
    }
}

fn run_ok(options: &RunOptions) -> Report {
    run(options).unwrap_or_else(|e| panic!("run failed: {e}"))
}

fn record(root: &Path) {
    let mut options = options(root, Mode::Threshold);
    options.write_baseline = true;
    run_ok(&options);
}

fn fingerprints(report: &Report) -> Vec<String> {
    report
        .findings
        .iter()
        .map(|finding| finding.fingerprint.to_string())
        .collect()
}

#[test]
fn a_rename_past_the_preview_is_new_debt_and_a_stale_record() {
    let zeros = "0".repeat(FILLER);
    let (_tmp, root) = project();
    put(&root, "src/lib.rs", &long_line(&zeros, "handle"));
    record(&root);

    put(&root, "src/lib.rs", &long_line(&zeros, "process"));
    let ratchet = run_ok(&options(&root, Mode::Ratchet));
    assert_eq!(
        ratchet.summary.findings, 1,
        "the renamed site is new debt: {:?}",
        ratchet.findings
    );
    assert_eq!(
        ratchet.summary.baselined, 0,
        "the old identity matches nothing"
    );
    assert_eq!(ratchet.summary.stale, 1, "the old identity is stale");
    let threshold = sloplint::execute(&options(&root, Mode::Threshold))
        .unwrap_or_else(|e| panic!("threshold run failed: {e}"));
    assert!(
        threshold.decision.failed,
        "a threshold check fails on the renamed site"
    );
}

#[test]
fn a_blank_line_shift_keeps_the_identity() {
    let zeros = "0".repeat(FILLER);
    let (_tmp, root) = project();
    put(&root, "src/lib.rs", &long_line(&zeros, "handle"));
    record(&root);
    let before = run_ok(&options(&root, Mode::Threshold));
    assert_eq!(before.findings.len(), 1, "{:?}", before.findings);
    let shifted_source = format!("\n{}", long_line(&zeros, "handle"));
    put(&root, "src/lib.rs", &shifted_source);
    let after = run_ok(&options(&root, Mode::Threshold));
    assert_eq!(after.findings.len(), 1, "{:?}", after.findings);
    assert_eq!(after.findings[0].line, 2, "the site moved one line down");
    assert_eq!(
        fingerprints(&after),
        fingerprints(&before),
        "a shifted line keeps the same identity"
    );
    let ratchet = run_ok(&options(&root, Mode::Ratchet));
    assert_eq!(ratchet.summary.stale, 0, "nothing became stale");
    assert_eq!(
        ratchet.summary.baselined, 1,
        "the shifted site stays baselined"
    );
}

#[test]
fn multibyte_text_around_the_boundary_still_separates_a_rename() {
    let filler = format!("{}\u{e9}", "e".repeat(FILLER - 1));
    let (_tmp, root) = project();
    put(&root, "src/lib.rs", &long_line(&filler, "handle"));
    record(&root);

    put(&root, "src/lib.rs", &long_line(&filler, "process"));
    let ratchet = run_ok(&options(&root, Mode::Ratchet));
    assert_eq!(ratchet.summary.findings, 1, "{:?}", ratchet.findings);
    assert_eq!(ratchet.summary.stale, 1, "{:?}", ratchet.summary);
}

#[test]
fn a_suppressed_duplicate_keeps_the_surviving_identity() {
    let zeros = "0".repeat(FILLER);
    let (_tmp, root) = project();
    put(&root, "src/lib.rs", &long_line(&zeros, "handle"));
    record(&root);
    let survivor_report = run_ok(&options(&root, Mode::Threshold));
    assert_eq!(
        survivor_report.findings.len(),
        1,
        "{:?}",
        survivor_report.findings
    );
    let survivor = fingerprints(&survivor_report);

    put(
        &root,
        "src/lib.rs",
        &format!(
            "{}\n// sloplint-allow(grep/generic-name): probe duplicate\n{}\n",
            long_line(&zeros, "handle"),
            long_line(&zeros, "read")
        ),
    );
    let ratchet = run_ok(&options(&root, Mode::Ratchet));
    assert_eq!(
        ratchet.summary.baselined, 1,
        "the surviving site keeps its identity: {:?}",
        ratchet.summary
    );
    let threshold = run_ok(&options(&root, Mode::Threshold));
    assert!(!survivor[0].is_empty(), "the baseline fingerprint exists");
    assert!(
        !fingerprint_of(&threshold, "handle").is_empty(),
        "the survivor is present in a threshold report: {:?}",
        threshold.findings
    );
    assert_eq!(
        fingerprint_of(&threshold, "handle"),
        survivor[0],
        "the survivor's fingerprint must not move"
    );
}

fn fingerprint_of(report: &Report, name: &str) -> String {
    report
        .findings
        .iter()
        .find(|finding| finding.message.contains(name))
        .map(|finding| finding.fingerprint.to_string())
        .unwrap_or_default()
}
