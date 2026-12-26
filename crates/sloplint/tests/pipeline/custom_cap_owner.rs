//! Caps follow the custom query that owns them through selection, cache, and
//! baseline identity.

use std::path::{Path, PathBuf};

use sloplint::{Report, RunOptions, run};
use sloplint_core::config::Mode;
use sloplint_core::rules::RuleFilter;
use sloplint_core::suppress::RulePattern;

const CAP: &str = "meta/custom-cap";
const PAIR: &str = "custom/pair-flood";
const INT: &str = "custom/int-flood";
const COUNT: &str = "custom/count";
const PAIRS: &str = "((identifier) @match (identifier) @other)";
const INTS: &str = "((integer_literal) @match (integer_literal) @other)";

fn project(config: &str) -> (tempfile::TempDir, PathBuf) {
    let tmp = tempfile::tempdir().unwrap_or_else(|e| panic!("tempdir: {e}"));
    let root = std::fs::canonicalize(tmp.path()).unwrap_or_else(|e| panic!("canonicalize: {e}"));
    put(&root, "sloplint.toml", config);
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

fn rule(id: &str, query: &str) -> String {
    format!(
        "[[custom_rules]]\nid = \"{id}\"\nlanguage = \"rust\"\nseverity = \"minor\"\nmessage = \"hit\"\nwhy = \"unbounded\"\nfix = \"anchor the query\"\nquery = \"{query}\"\n"
    )
}

fn use_list(count: usize) -> String {
    let names: String = (0..count)
        .map(|index| format!("flood_alpha_{index:04}, "))
        .collect();
    format!("use crate::{{{names}}};\n")
}

fn options(root: &Path, selectors: &[&str]) -> RunOptions {
    let patterns = selectors
        .iter()
        .map(|selector| {
            RulePattern::parse(selector)
                .unwrap_or_else(|e| panic!("rule selector {selector} did not parse: {e}"))
        })
        .collect();
    RunOptions {
        cwd: root.to_path_buf(),
        root: Some(root.to_path_buf()),
        mode: Some(Mode::Threshold),
        rule_filter: RuleFilter(patterns),
        use_cache: false,
        jobs: 2,
        ..RunOptions::default()
    }
}

fn caps(report: &Report) -> Vec<&sloplint_core::Finding> {
    report
        .findings
        .iter()
        .filter(|finding| &*finding.rule == CAP)
        .collect()
}

fn shape(report: &Report) -> Vec<(String, u32, Option<String>, String)> {
    report
        .findings
        .iter()
        .map(|finding| {
            (
                finding.rule.to_string(),
                finding.line,
                finding.owner.as_deref().map(str::to_string),
                finding.message.clone(),
            )
        })
        .collect()
}

#[test]
fn a_selected_rule_keeps_its_cap_cold_and_warm() {
    let (_tmp, root) = project(&rule(PAIR, PAIRS));
    put(&root, "src/main.rs", &use_list(60));
    let cache = tempfile::tempdir().unwrap_or_else(|e| panic!("cache tempdir: {e}"));

    for selector in [PAIR, "custom/*"] {
        let cold =
            run(&options(&root, &[selector])).unwrap_or_else(|e| panic!("cold {selector}: {e}"));
        let found = caps(&cold);
        assert_eq!(found.len(), 1, "{selector} cold: {:#?}", cold.findings);
        assert_eq!(found[0].owner.as_deref(), Some(PAIR));

        let mut warm = options(&root, &[selector]);
        warm.use_cache = true;
        warm.cache_root = Some(cache.path().to_path_buf());
        let _ = run(&warm).unwrap_or_else(|e| panic!("prime {selector}: {e}"));
        let warm = run(&warm).unwrap_or_else(|e| panic!("warm {selector}: {e}"));
        assert_eq!(shape(&cold), shape(&warm), "{selector}: warm drifted");
    }
}

#[test]
fn caps_for_unselected_rules_stay_out_of_scope() {
    let (_tmp, root) = project(&format!(
        "{}{}",
        rule(PAIR, PAIRS),
        rule("custom/anchored", "(call_expression function: (identifier) @match)")
    ));
    put(&root, "src/main.rs", &format!("{}pub fn handle() {{}}\n", use_list(60)));

    let report = run(&options(&root, &["custom/anchored"]))
        .unwrap_or_else(|e| panic!("run failed: {e}"));
    assert!(caps(&report).is_empty(), "{:#?}", report.findings);
}

#[test]
fn switching_the_capped_query_reports_one_new_and_one_stale_cap() {
    for (label, config) in [
        ("pair first", format!("{}{}", rule(PAIR, PAIRS), rule(INT, INTS))),
        ("int first", format!("{}{}", rule(INT, INTS), rule(PAIR, PAIRS))),
    ] {
        let (_tmp, root) = project(&config);
        put(&root, "src/main.rs", &use_list(60));

        let mut write = options(&root, &[CAP]);
        write.write_baseline = true;
        run(&write).unwrap_or_else(|e| panic!("{label} baseline: {e}"));

        let ints: String = (0..60).map(|index| format!("{index}, ")).collect();
        put(&root, "src/main.rs", &format!("const A: &[u64] = &[{ints}];\n"));

        let mut gate = options(&root, &[CAP]);
        gate.mode = Some(Mode::Ratchet);
        let report = run(&gate).unwrap_or_else(|e| panic!("{label} ratchet: {e}"));
        let found = caps(&report);
        assert_eq!(found.len(), 1, "{label}: {:#?}", report.findings);
        assert_eq!(found[0].owner.as_deref(), Some(INT), "{label}");
        assert_eq!(report.summary.stale, 1, "{label}: {:#?}", report.findings);

        let mut owner = options(&root, &[INT]);
        owner.mode = Some(Mode::Ratchet);
        let report = run(&owner).unwrap_or_else(|e| panic!("{label} owner ratchet: {e}"));
        assert_eq!(
            caps(&report)
                .iter()
                .filter(|finding| finding.owner.as_deref() == Some(INT))
                .count(),
            1,
            "{label} owner: {:#?}",
            report.findings
        );
        assert_eq!(report.summary.stale, 0, "{label} owner");
    }
}

#[test]
fn the_cap_boundary_is_exact() {
    for (count, expected) in [(1024usize, 0usize), (1025, 1)] {
        let (_tmp, root) = project(&rule(COUNT, "(identifier) @match"));
        put(&root, "src/main.rs", &use_list(count));

        let report = run(&options(&root, &[COUNT]))
            .unwrap_or_else(|e| panic!("count {count}: {e}"));
        let found = caps(&report);
        assert_eq!(found.len(), expected, "count {count}: {:#?}", report.findings);
        if expected == 1 {
            assert_eq!(found[0].owner.as_deref(), Some(COUNT));
        }
        assert_eq!(usize::try_from(report.summary.major).ok(), Some(expected), "count {count}");
    }
}
