//! A test attribute exempts its own item, not the line it shares with an
//! exported declaration.
//!
//! R1: `#[test] fn ok() {} pub fn handle() {}` on one line passed at Standard
//! while the same declarations split across two lines reported. Both layouts,
//! both orders, and a non-ASCII prefix must report one finding at `handle`.

use std::path::{Path, PathBuf};

use sloplint::{Execution, RunOptions};
use sloplint_core::config::{Mode, Strictness};

fn project(body: &str) -> (tempfile::TempDir, PathBuf) {
    let tmp = tempfile::tempdir().unwrap_or_else(|e| panic!("tempdir: {e}"));
    let root = std::fs::canonicalize(tmp.path()).unwrap_or_else(|e| panic!("canonicalize: {e}"));
    put(&root, "sloplint.toml", "[project]\nfail_on = \"never\"\n");
    put(&root, "src/lib.rs", body);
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

fn options(root: &Path, cache: Option<&Path>) -> RunOptions {
    RunOptions {
        cwd: root.to_path_buf(),
        root: Some(root.to_path_buf()),
        strictness: Some(Strictness::Standard),
        mode: Some(Mode::Threshold),
        fail_on: Some(sloplint_core::FailOn::At(sloplint_core::Severity::Minor)),
        rule_filter: sloplint_core::RuleFilter(vec![
            sloplint_core::RulePattern::parse("grep/generic-name").expect("selector parses"),
        ]),
        cache_root: cache.map(Path::to_path_buf),
        use_cache: cache.is_some(),
        jobs: 2,
        ..RunOptions::default()
    }
}

fn execute(root: &Path) -> Execution {
    sloplint::execute(&options(root, None)).unwrap_or_else(|e| panic!("run failed: {e}"))
}

fn expected_site(body: &str) -> (u32, u32) {
    let at = body.find("fn handle").unwrap_or(0);
    let before = body.get(..at).unwrap_or("");
    let line = u32::try_from(before.matches('\n').count().saturating_add(1)).unwrap_or(1);
    let column = before
        .rsplit('\n')
        .next()
        .unwrap_or("")
        .chars()
        .count()
        .saturating_add(4);
    (line, u32::try_from(column).unwrap_or(1))
}

fn sites(root: &Path) -> Vec<(u32, u32)> {
    execute(root)
        .report
        .findings
        .iter()
        .map(|finding| (finding.line, finding.column))
        .collect()
}

#[test]
fn one_line_and_split_layouts_report_the_same_site() {
    for (context, body) in [
        ("one line", "#[test] fn ok() {} pub fn handle() {}\n"),
        ("split", "#[test] fn ok() {}\npub fn handle() {}\n"),
    ] {
        let (_tmp, root) = project(body);
        assert_eq!(
            sites(&root),
            vec![expected_site(body)],
            "{context}: exactly one finding at handle"
        );
        let execution = execute(&root);
        assert_eq!(execution.report.findings.len(), 1, "{context}");
        assert!(execution.failed, "{context}: the Standard gate fails");
        assert_eq!(execution.report.summary.skipped, 0, "{context}");
    }
}

#[test]
fn the_reverse_order_reports_the_exported_item() {
    let (_tmp, root) = project("pub fn handle() {} #[test] fn ok() {}\n");
    assert_eq!(sites(&root), vec![(1, 8)], "handle keeps its finding");
    assert!(execute(&root).failed);
}

#[test]
fn a_non_ascii_prefix_keeps_the_site_decision() {
    let body = "/*\u{e9}*/ #[test] fn ok() {} pub fn handle() {}\n";
    let (_tmp, root) = project(body);
    let found = sites(&root);
    assert_eq!(found.len(), 1, "one finding: {found:?}");
    assert_eq!(found[0].0, 1, "on the only line");
    assert!(execute(&root).failed);
}

#[test]
fn an_item_wholly_in_a_test_region_stays_exempt() {
    let (_tmp, root) = project("#[cfg(test)]\nmod tests {\n    fn handle() {}\n}\n");
    assert!(
        sites(&root).is_empty(),
        "a nested test item reports nothing: {:?}",
        sites(&root)
    );
    assert!(!execute(&root).failed);
}

#[test]
fn cold_and_warm_runs_agree_on_the_site() {
    let (_tmp, root) = project("#[test] fn ok() {} pub fn handle() {}\n");
    let cache_tmp = tempfile::tempdir().unwrap_or_else(|e| panic!("tempdir: {e}"));
    let cache = std::fs::canonicalize(cache_tmp.path()).unwrap_or_else(|e| panic!("canon: {e}"));
    let cold = sloplint::execute(&options(&root, Some(&cache)))
        .unwrap_or_else(|e| panic!("cold run: {e}"));
    let warm = sloplint::execute(&options(&root, Some(&cache)))
        .unwrap_or_else(|e| panic!("warm run: {e}"));
    assert_eq!(
        cold.report.findings.len(),
        1,
        "cold reports one finding: {:?}",
        cold.report.findings
    );
    assert_eq!(
        warm.report.findings, cold.report.findings,
        "a warm run must equal the cold one"
    );
}
