//! A custom query is rejected before it runs when its predicate is one the
//! engine never evaluates or when a pattern has no unambiguous location capture.
//!
//! C2: `#equal?` was stored as metadata and ignored, so a typo silently widened
//! a rule. C3: two `@match` captures in one pattern anchored the hit on the
//! second capture, and a pattern without one was dropped when a sibling had one.

use std::path::{Path, PathBuf};

use sloplint::rules_cmd::{RulesRequest, render};
use sloplint::{Report, RunError, RunOptions, run};
use sloplint_core::config::{Mode, Strictness};
use sloplint_core::rules::RuleFilter;
use sloplint_core::RulePattern;

const SEND: &str = "fn main() { send(item); read(item); }";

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

fn rule(query: &str) -> String {
    format!(
        "[[custom_rules]]\nid = \"custom/probe\"\nlanguage = \"rust\"\nseverity = \"minor\"\nmessage = \"found {{match}}\"\nwhy = \"probe\"\nfix = \"none\"\nquery = {query:?}\n"
    )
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
        strictness: Some(Strictness::Standard),
        mode: Some(Mode::Threshold),
        rule_filter: RuleFilter(patterns),
        use_cache: false,
        jobs: 1,
        ..RunOptions::default()
    }
}

fn config_error(result: Result<Report, RunError>, context: &str) -> String {
    let Err(error) = result else {
        panic!("{context}: the query must be rejected");
    };
    assert_eq!(error.exit_code(), 2, "{context}: must exit 2, got: {error}");
    error.to_string()
}

fn hits(report: &Report) -> Vec<(String, u32, u32)> {
    report
        .findings
        .iter()
        .map(|finding| (finding.rule.to_string(), finding.line, finding.column))
        .collect()
}

#[test]
fn a_typo_predicate_stops_both_commands_even_when_the_rule_is_out_of_scope() {
    let query = "((call_expression function: (identifier) @match) (#equal? @match \"send\"))";
    let (_tmp, root) = project(&rule(query));
    put(&root, "src/main.rs", SEND);

    for selectors in [vec!["custom/probe"], vec!["complexity/*"], Vec::new()] {
        let text = config_error(run(&options(&root, &selectors)), &format!("check {selectors:?}"));
        assert!(text.contains("custom/probe"), "names the rule: {text}");
        assert!(text.contains("#equal?"), "names the predicate: {text}");
        assert!(text.contains("pattern 1"), "names the pattern: {text}");
    }

    let request = RulesRequest {
        cwd: root.clone(),
        root: Some(root.clone()),
        config: None,
        strictness: None,
        id: Some("custom/probe".into()),
        format: sloplint::cli::Format::Agent,
    };
    let error = render(&request).expect_err("rules must reject the same query");
    assert_eq!(error.exit_code(), 2, "rules must exit 2, got: {error}");
    let text = error.to_string();
    assert!(text.contains("custom/probe"), "names the rule: {text}");
    assert!(text.contains("#equal?"), "names the predicate: {text}");
}

#[test]
fn a_disabled_rule_still_reports_its_own_query_defect() {
    let query = "((call_expression function: (identifier) @match) (#equal? @match \"send\"))";
    let config = format!("{}[rules.\"custom/probe\"]\nlevel = \"off\"\n", rule(query));
    let (_tmp, root) = project(&config);
    put(&root, "src/main.rs", SEND);

    let text = config_error(run(&options(&root, &[])), "disabled rule");
    assert!(text.contains("#equal?"), "names the predicate: {text}");
}

#[test]
fn an_ambiguous_location_capture_is_rejected_before_it_runs() {
    let query =
        "(call_expression function: (identifier) @match arguments: (arguments (identifier) @match))";
    let (_tmp, root) = project(&rule(query));
    put(&root, "src/main.rs", SEND);

    let text = config_error(run(&options(&root, &[])), "two anchors");
    assert!(
        text.contains("captures @match 2 times"),
        "names the anchor count: {text}"
    );
}

#[test]
fn a_pattern_without_an_anchor_is_rejected_before_it_runs() {
    let query = concat!(
        "((call_expression function: (identifier) @match))\n",
        "((call_expression function: (identifier) @callee) (#eq? @callee \"read\"))"
    );
    let (_tmp, root) = project(&rule(query));
    put(&root, "src/main.rs", SEND);

    let text = config_error(run(&options(&root, &[])), "unanchored pattern");
    assert!(text.contains("pattern 2"), "names the pattern: {text}");
    assert!(
        text.contains("captures no @match"),
        "names the anchor gap: {text}"
    );
}

#[test]
fn an_equality_predicate_anchors_the_hit_on_the_callee() {
    let query = "((call_expression function: (identifier) @match) (#eq? @match \"send\"))";
    let (_tmp, root) = project(&rule(query));
    put(&root, "src/main.rs", SEND);

    let report = run(&options(&root, &["custom/probe"])).unwrap_or_else(|e| panic!("run: {e}"));
    assert_eq!(
        hits(&report),
        vec![("custom/probe".to_string(), 1, 13)],
        "{:#?}",
        report.findings
    );
}

#[test]
fn a_non_matching_equality_control_yields_no_hits() {
    let query = "((call_expression function: (identifier) @match) (#eq? @match \"absent\"))";
    let (_tmp, root) = project(&rule(query));
    put(&root, "src/main.rs", SEND);

    let report = run(&options(&root, &["custom/probe"])).unwrap_or_else(|e| panic!("run: {e}"));
    assert!(hits(&report).is_empty(), "{:#?}", report.findings);
}

#[test]
fn individually_anchored_patterns_and_optional_captures_stay_valid() {
    let query = concat!(
        "((call_expression function: (identifier) @match arguments: (arguments (identifier) @arg))",
        " (#eq? @match \"read\"))\n",
        "((call_expression function: (identifier) @match) (#match? @match \"^s\"))"
    );
    let (_tmp, root) = project(&rule(query));
    put(&root, "src/main.rs", SEND);

    let report = run(&options(&root, &["custom/probe"])).unwrap_or_else(|e| panic!("run: {e}"));
    assert_eq!(
        hits(&report),
        vec![
            ("custom/probe".to_string(), 1, 13),
            ("custom/probe".to_string(), 1, 25),
        ],
        "{:#?}",
        report.findings
    );
}
