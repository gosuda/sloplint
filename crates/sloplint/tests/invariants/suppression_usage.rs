//! Per-operand suppression usage: `meta/unused-suppression` names each active operand that
//! matched no finding, whatever its siblings did, and suppressed duplicates do not renumber
//! the fingerprints of the findings that stay visible.

use sloplint::{Report, RunOptions};
use sloplint_core::{RuleFilter, RulePattern};

use super::{run_ok, standard, tempdir, write};

const BOOL_FN: &str = "pub fn handle(flag: bool, other: bool) {}\n";

/// The messages of every `meta/unused-suppression` finding, in report order.
fn unused_messages(report: &Report) -> Vec<&str> {
    report
        .findings
        .iter()
        .filter(|f| &*f.rule == "meta/unused-suppression")
        .map(|f| f.message.as_str())
        .collect()
}

fn one_unused_naming(report: &Report, operand: &str, silent: &str) {
    let messages = unused_messages(report);
    assert_eq!(
        messages.len(),
        1,
        "exactly one directive-level unused finding is expected, got {messages:?}"
    );
    assert!(
        messages[0].contains(operand),
        "the unused finding must name the unused active operand `{operand}`: {messages:?}"
    );
    assert!(
        !messages[0].contains(silent),
        "the unused finding must not name `{silent}`: {messages:?}"
    );
}

#[test]
fn unused_active_operand_is_reported_beside_a_used_sibling() {
    let (_tmp, root) = tempdir();
    write(
        &root,
        "src/lib.rs",
        &format!(
            "// sloplint-allow(complexity/boolean-params, slop/echo-comment): flags are the contract\n{BOOL_FN}"
        ),
    );
    let report = run_ok(&standard(&root));
    one_unused_naming(&report, "slop/echo-comment", "complexity/boolean-params");
    assert_eq!(
        report
            .findings
            .iter()
            .find(|f| &*f.rule == "meta/unused-suppression")
            .map(|f| f.line),
        Some(1),
        "the unused finding sits at the directive's own line"
    );
}

#[test]
fn inactive_operands_are_silent_when_filtered_out() {
    let (_tmp, root) = tempdir();
    write(
        &root,
        "src/lib.rs",
        "// sloplint-allow(slop/echo-comment, complexity/cognitive-depth): reviewed\npub fn handle() {}\n",
    );
    let options = RunOptions {
        rule_filter: RuleFilter(vec![
            RulePattern::parse("slop/echo-comment").unwrap_or_else(|e| panic!("pattern: {e}")),
            RulePattern::parse("meta/unused-suppression")
                .unwrap_or_else(|e| panic!("pattern: {e}")),
        ]),
        ..standard(&root)
    };
    let report = run_ok(&options);
    one_unused_naming(&report, "slop/echo-comment", "complexity/cognitive-depth");
}

#[test]
fn inactive_operands_are_silent_when_turned_off_in_config() {
    let (_tmp, root) = tempdir();
    write(
        &root,
        "sloplint.toml",
        "[rules.\"complexity/cognitive-depth\"]\nlevel = \"off\"\n",
    );
    write(
        &root,
        "src/lib.rs",
        "// sloplint-allow(slop/echo-comment, complexity/cognitive-depth): reviewed\npub fn handle() {}\n",
    );
    let report = run_ok(&standard(&root));
    one_unused_naming(&report, "slop/echo-comment", "complexity/cognitive-depth");
}

#[test]
fn directive_whose_operands_all_match_reports_nothing() {
    let (_tmp, root) = tempdir();
    write(
        &root,
        "src/lib.rs",
        &format!(
            "// sloplint-allow(complexity/boolean-params, grep/generic-name): both are the contract\n{BOOL_FN}"
        ),
    );
    let report = run_ok(&standard(&root));
    assert!(
        unused_messages(&report).is_empty(),
        "every operand matched, so no unused finding is expected: {:?}",
        unused_messages(&report)
    );
}

#[test]
fn unused_family_operand_is_reported_beside_a_used_exact_operand() {
    let (_tmp, root) = tempdir();
    write(
        &root,
        "src/lib.rs",
        "// sloplint-allow(complexity/boolean-params, grep/*): flags are the contract\npub fn process_order(flag: bool, other: bool) {}\n",
    );
    let report = run_ok(&standard(&root));
    one_unused_naming(&report, "grep/*", "complexity/boolean-params");
}

#[test]
fn suppressed_duplicate_does_not_renumber_the_visible_fingerprint() {
    let (_tmp, with_duplicate) = tempdir();
    write(
        &with_duplicate,
        "src/lib.rs",
        "// sloplint-allow(grep/generic-name): the name is the contract\npub fn handle() {}\npub fn handle() {}\n",
    );
    let (_tmp_alone, alone) = tempdir();
    write(&alone, "src/lib.rs", "pub fn handle() {}\n");

    let visible = |report: &Report| -> Vec<String> {
        report
            .findings
            .iter()
            .filter(|f| &*f.rule == "grep/generic-name")
            .map(|f| f.fingerprint.to_string())
            .collect()
    };
    let with = visible(&run_ok(&standard(&with_duplicate)));
    let without = visible(&run_ok(&standard(&alone)));
    assert_eq!(
        with.len(),
        1,
        "the suppressed copy leaves one visible finding"
    );
    assert_eq!(
        with, without,
        "a visible finding keeps its fingerprint when a suppressed duplicate is deleted"
    );
}

const DEEP_FN: &str = "pub fn reconcile_ledger(a: i32, b: i32, c: i32, d: i32, e: i32, f: i32) -> i32 {\n    if a > 0 {\n        if b > 0 {\n            if c > 0 {\n                if d > 0 {\n                    if e > 0 {\n                        if f > 0 {\n                            return 1;\n                        }\n                    }\n                }\n            }\n        }\n    }\n    0\n}\n";

const DEPTH_LEVELS: &str = "[rules.\"complexity/cognitive-depth\"]\nlevel = \"minor\"\n[rules.\"complexity/nesting-depth\"]\nlevel = \"minor\"\n";

#[test]
fn allow_nesting_keeps_cognitive_without_unused() {
    let (_tmp, root) = tempdir();
    write(&root, "sloplint.toml", DEPTH_LEVELS);
    write(
        &root,
        "src/lib.rs",
        &format!("// sloplint-allow(complexity/nesting-depth): nesting is reviewed\n{DEEP_FN}"),
    );
    let report = run_ok(&standard(&root));
    assert!(
        report
            .findings
            .iter()
            .any(|f| &*f.rule == "complexity/cognitive-depth"),
        "allowing nesting keeps the cognitive finding: {:?}",
        report.findings
    );
    assert!(
        report
            .findings
            .iter()
            .all(|f| &*f.rule != "complexity/nesting-depth"),
        "the allowed nesting finding stays suppressed: {:?}",
        report.findings
    );
    assert!(
        unused_messages(&report).is_empty(),
        "the used nesting operand reports no unused: {:?}",
        unused_messages(&report)
    );
}

#[test]
fn allow_cognitive_keeps_nesting() {
    let (_tmp, root) = tempdir();
    write(&root, "sloplint.toml", DEPTH_LEVELS);
    write(
        &root,
        "src/lib.rs",
        &format!("// sloplint-allow(complexity/cognitive-depth): cognitive is reviewed\n{DEEP_FN}"),
    );
    let report = run_ok(&standard(&root));
    assert!(
        report
            .findings
            .iter()
            .any(|f| &*f.rule == "complexity/nesting-depth"),
        "allowing cognitive keeps the nesting finding: {:?}",
        report.findings
    );
    assert!(
        report
            .findings
            .iter()
            .all(|f| &*f.rule != "complexity/cognitive-depth"),
        "the allowed cognitive finding stays suppressed: {:?}",
        report.findings
    );
    assert!(
        unused_messages(&report).is_empty(),
        "the used cognitive operand reports no unused: {:?}",
        unused_messages(&report)
    );
}

const SETTLE_DECL: &str = "// sloplint-allow(grep/generic-name): historical name\npub fn settle() {}\n";

fn audit_selector(patterns: &[&str]) -> RuleFilter {
    RuleFilter(
        patterns
            .iter()
            .map(|pattern| RulePattern::parse(pattern).unwrap_or_else(|e| panic!("{pattern}: {e}")))
            .collect(),
    )
}

#[test]
fn audit_selector_alone_reports_a_directive_its_filtered_operand_never_ran() {
    let (_tmp, root) = tempdir();
    write(&root, "src/lib.rs", SETTLE_DECL);
    for selector in ["meta/unused-suppression", "meta/*"] {
        let options = RunOptions {
            rule_filter: audit_selector(&[selector]),
            ..standard(&root)
        };
        let report = run_ok(&options);
        one_unused_naming(&report, "grep/generic-name", "meta/unused-suppression");
    }
}

#[test]
fn audit_selector_keeps_an_unselected_operand_silent() {
    let (_tmp, root) = tempdir();
    write(&root, "src/lib.rs", SETTLE_DECL);
    let options = RunOptions {
        rule_filter: audit_selector(&["meta/unused-suppression", "slop/echo-comment"]),
        ..standard(&root)
    };
    let report = run_ok(&options);
    assert!(
        unused_messages(&report).is_empty(),
        "an operand outside the selector stays silent: {:?}",
        unused_messages(&report)
    );
}

#[test]
fn audit_selector_stays_filtered_when_its_ordinary_rule_is_disabled() {
    let (_tmp, root) = tempdir();
    write(
        &root,
        "sloplint.toml",
        "[rules.\"slop/echo-comment\"]\nlevel = \"off\"\n",
    );
    write(&root, "src/lib.rs", SETTLE_DECL);
    let options = RunOptions {
        rule_filter: audit_selector(&["meta/unused-suppression", "slop/echo-comment"]),
        ..standard(&root)
    };
    let report = run_ok(&options);
    assert!(
        unused_messages(&report).is_empty(),
        "a selected ordinary rule makes the selector mixed even when disabled: {:?}",
        unused_messages(&report)
    );
}

#[test]
fn audit_selector_keeps_a_disabled_operand_silent() {
    let (_tmp, root) = tempdir();
    write(
        &root,
        "sloplint.toml",
        "[rules.\"grep/generic-name\"]\nlevel = \"off\"\n",
    );
    write(&root, "src/lib.rs", SETTLE_DECL);
    let options = RunOptions {
        rule_filter: audit_selector(&["meta/unused-suppression"]),
        ..standard(&root)
    };
    let report = run_ok(&options);
    assert!(
        unused_messages(&report).is_empty(),
        "a disabled operand is not an audit operand: {:?}",
        unused_messages(&report)
    );
}
