//! Custom rule path filters: what the listing shows and what the cache keeps.

use std::path::Path;

use sloplint::cli::Format;
use sloplint::rules_cmd::{RulesRequest, render};
use sloplint::{Report, RunOptions, run};
use sloplint_core::RulePattern;
use sloplint_core::rules::RuleFilter;

const CONFIG: &str = r#"[[custom_rules]]
id = "custom/outside"
language = "rust"
severity = "minor"
message = "outside"
why = "w"
fix = "f"
query = "(function_item) @match"
include = ["support/**"]

[[custom_rules]]
id = "custom/inside"
language = "rust"
severity = "minor"
message = "inside"
why = "w"
fix = "f"
query = "(function_item) @match"
exclude = ["support/**"]
"#;

fn tempdir() -> (tempfile::TempDir, std::path::PathBuf) {
    let tmp = tempfile::tempdir().unwrap_or_else(|e| panic!("tempdir: {e}"));
    let root = std::fs::canonicalize(tmp.path())
        .unwrap_or_else(|e| panic!("canonicalize {}: {e}", tmp.path().display()));
    (tmp, root)
}

fn write(root: &Path, rel: &str, body: &str) {
    let path = root.join(rel);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .unwrap_or_else(|e| panic!("mkdir {}: {e}", parent.display()));
    }
    std::fs::write(&path, body)
        .unwrap_or_else(|e| panic!("write {}: {e}", path.display()));
}

fn listing(root: &Path, format: Format) -> String {
    render(&RulesRequest {
        cwd: root.to_path_buf(),
        root: Some(root.to_path_buf()),
        format,
        ..RulesRequest::default()
    })
    .unwrap_or_else(|e| panic!("rules: {e}"))
}

#[test]
fn path_filter_listing_shows_why_a_file_is_out_of_scope() {
    let (_tmp, root) = tempdir();
    write(&root, "sloplint.toml", CONFIG);

    let text = listing(&root, Format::Agent);
    for (id, scope) in [
        ("custom/outside", " language=rust include=[\"support/**\"] | "),
        ("custom/inside", " language=rust exclude=[\"support/**\"] | "),
    ] {
        let line = text.lines().find(|line| line.starts_with(id));
        assert!(
            line.is_some_and(|line| line.contains(scope)),
            "{id} must list `{scope}`, got {line:?}"
        );
    }
    let json = listing(&root, Format::Json);
    assert!(
        json.contains("\"language\":\"rust\",\"include\":[\"support/**\"],\"exclude\":[]"),
        "json listing must carry the scope: {json}"
    );
}

fn findings(root: &Path, cache: Option<&Path>, selector: Option<&str>) -> Vec<(String, String)> {
    let filter = selector
        .map(|id| RulePattern::parse(id).unwrap_or_else(|e| panic!("selector {id}: {e}")))
        .into_iter()
        .collect();
    let report: Report = run(&RunOptions {
        cwd: root.to_path_buf(),
        root: Some(root.to_path_buf()),
        rule_filter: RuleFilter(filter),
        use_cache: cache.is_some(),
        cache_root: cache.map(Path::to_path_buf),
        jobs: 1,
        ..RunOptions::default()
    })
    .unwrap_or_else(|e| panic!("run: {e}"));
    report
        .findings
        .iter()
        .filter(|finding| finding.rule.starts_with("custom/"))
        .map(|finding| (finding.path.to_string(), finding.rule.to_string()))
        .collect()
}

#[test]
fn path_filter_results_do_not_depend_on_the_selector_that_filled_the_cache() {
    let (_tmp, root) = tempdir();
    write(&root, "sloplint.toml", CONFIG);
    write(&root, "src/lib.rs", "pub fn a() {}\n");
    write(&root, "support/lib.rs", "pub fn b() {}\n");

    let all = findings(&root, None, None);
    let pair = |path: &str, rule: &str| (path.to_string(), rule.to_string());
    assert_eq!(
        all,
        [
            pair("src/lib.rs", "custom/inside"),
            pair("support/lib.rs", "custom/outside")
        ]
    );
    for selector in ["custom/inside", "custom/outside"] {
        let (_home, home) = tempdir();
        let only = findings(&root, None, Some(selector));
        assert_eq!(findings(&root, Some(&home), Some(selector)), only, "cold filtered");
        assert_eq!(findings(&root, Some(&home), None), all, "warm unfiltered");
        assert_eq!(findings(&root, Some(&home), Some(selector)), only, "warm filtered");
    }
}
