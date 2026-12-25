//! Custom queries must name a predicate the engine evaluates and exactly one
//! location capture per pattern.
//!
//! C2: an unknown predicate such as `#equal?` is stored as metadata and never
//! evaluated, so a typo silently widened a rule to every match. C3: a pattern
//! with two `@match` captures reported the second one's position, and a pattern
//! without one was dropped whenever a sibling pattern supplied the anchor.

use sloplint_core::config::parse_config;
use sloplint_core::lang::Lang;
use sloplint_core::role::CodeRole;
use sloplint_core::{CustomRuleSpec, Severity};
use sloplint_syntax::{CustomRules, FileInput, Parsers, analyze};

fn spec(query: &str) -> CustomRuleSpec {
    CustomRuleSpec {
        id: "custom/probe".into(),
        language: "rust".into(),
        grammar: None,
        severity: Severity::Minor,
        confidence: sloplint_core::Confidence::Medium,
        message: "found {match}".into(),
        why: "probe".into(),
        fix: "none".into(),
        query: query.into(),
        include: Vec::new(),
        exclude: Vec::new(),
    }
}

fn message(query: &str) -> String {
    match CustomRules::compile(&[spec(query)]) {
        Ok(_) => panic!("query must be rejected: {query}"),
        Err(error) => error.to_string(),
    }
}

#[test]
fn an_unknown_predicate_is_rejected_with_its_pattern() {
    let text = message("((call_expression function: (identifier) @match) (#equal? @match \"send\"))");
    assert!(text.contains("custom/probe"), "names the rule: {text}");
    assert!(text.contains("#equal?"), "names the predicate: {text}");
    assert!(text.contains("pattern 1"), "names the pattern: {text}");
}

#[test]
fn a_second_unknown_predicate_names_its_own_pattern() {
    let query = concat!(
        "((call_expression function: (identifier) @match) (#eq? @match \"send\"))\n",
        "((call_expression function: (identifier) @match) (#typo? @match \"read\"))"
    );
    let text = message(query);
    assert!(text.contains("#typo?"), "names the predicate: {text}");
    assert!(text.contains("pattern 2"), "names the pattern: {text}");
}

#[test]
fn two_location_captures_in_one_pattern_are_rejected() {
    let query =
        "(call_expression function: (identifier) @match arguments: (arguments (identifier) @match))";
    let text = message(query);
    assert!(text.contains("pattern 1"), "names the pattern: {text}");
    assert!(
        text.contains("captures @match 2 times"),
        "names the anchor count: {text}"
    );
}

#[test]
fn predicate_and_comment_text_does_not_inflate_the_static_count() {
    let query = concat!(
        "((call_expression function: (identifier) @match arguments: (arguments (identifier) @match))\n",
        " (; @match \"@match\"\n",
        " #eq? @match \"@match\"))"
    );
    let text = message(query);
    assert!(
        text.contains("captures @match 2 times"),
        "only capture operators count: {text}"
    );
}

#[test]
fn a_pattern_without_a_location_capture_is_rejected() {
    let query = concat!(
        "((call_expression function: (identifier) @match))\n",
        "((call_expression function: (identifier) @callee) (#eq? @callee \"send\"))"
    );
    let text = message(query);
    assert!(text.contains("pattern 2"), "names the pattern: {text}");
    assert!(
        text.contains("captures no @match"),
        "names the anchor gap: {text}"
    );
}

#[test]
fn each_pattern_may_anchor_itself() {
    let query = concat!(
        "((call_expression function: (identifier) @match) (#eq? @match \"send\"))\n",
        "((call_expression function: (identifier) @match arguments: (arguments (identifier) @arg))",
        " (#eq? @match \"read\"))"
    );
    CustomRules::compile(&[spec(query)]).expect("individually anchored patterns compile");
}

#[test]
fn predicate_forms_do_not_count_as_location_captures() {
    let text = message("((call_expression function: (identifier) @callee) (#eq? @callee \"send\"))");
    assert!(
        text.contains("captures no @match"),
        "a predicate reference is not an anchor: {text}"
    );
}

#[test]
fn supported_predicates_are_accepted() {
    for predicate in [
        "eq?",
        "not-eq?",
        "any-eq?",
        "any-not-eq?",
        "match?",
        "not-match?",
        "any-match?",
        "any-not-match?",
        "any-of?",
        "not-any-of?",
    ] {
        let query = format!(
            "((call_expression function: (identifier) @match) (#{predicate} @match \"send\"))"
        );
        CustomRules::compile(&[spec(&query)])
            .unwrap_or_else(|e| panic!("#{predicate} must be supported: {e}"));
    }
}

#[test]
fn a_predicate_inside_a_string_is_not_a_predicate() {
    let query = "((call_expression function: (identifier) @match) (#eq? @match \"#typo?\"))";
    CustomRules::compile(&[spec(query)]).expect("a quoted hash is data, not a predicate");
}

#[test]
fn a_predicate_in_a_comment_is_not_a_predicate() {
    let query = "((call_expression function: (identifier) @match) ; (#typo? @match \"x\")\n)";
    CustomRules::compile(&[spec(query)]).expect("a commented predicate is data");
}

#[test]
fn repeated_location_captures_are_rejected() {
    let text = message("(arguments (identifier)+ @match)");
    assert!(text.contains("pattern 1"), "names the pattern: {text}");
    assert!(
        text.contains("captures @match one or more times"),
        "names the repetition: {text}"
    );
}

#[test]
fn optional_location_captures_are_rejected() {
    let text = message("(arguments (identifier)? @match)");
    assert!(text.contains("pattern 1"), "names the pattern: {text}");
    assert!(
        text.contains("captures @match zero or one times"),
        "names the option: {text}"
    );
}

#[test]
fn alternatives_may_each_supply_the_single_location_capture() {
    CustomRules::compile(&[spec("[(identifier) @match (field_identifier) @match]")])
        .expect("each alternative supplies exactly one anchor");
}

#[test]
fn comments_before_a_predicate_do_not_hide_it() {
    let query = "((call_expression function: (identifier) @match) (; explanation\n #eq? @match \"send\"))";
    CustomRules::compile(&[spec(query)]).expect("the supported commented predicate compiles");
}

#[test]
fn a_comment_only_query_is_rejected() {
    let text = message("; TODO");
    assert!(text.contains("query has no patterns"), "names the empty query: {text}");
}

#[test]
fn tsx_only_queries_compile_with_grammar_qualifier_and_name_failing_grammar_without_it() {
    let mut ts_rule = spec("(jsx_self_closing_element) @match");
    ts_rule.language = "typescript".into();
    let err = CustomRules::compile(&[ts_rule.clone()])
        .err()
        .expect("TS grammar rejects jsx_self_closing_element")
        .to_string();
    assert!(err.contains("grammar `typescript`"), "names failing grammar: {err}");

    ts_rule.grammar = Some("tsx".into());
    let rules = CustomRules::compile(&[ts_rule]).expect("tsx-qualified rule compiles");
    let ts_input = FileInput {
        lang: Lang::TypeScript,
        path: "src/app.ts",
        source: "export const x = 1;\n",
        role: CodeRole::Library,
    };
    let tsx_input = FileInput {
        lang: Lang::Tsx,
        path: "src/App.tsx",
        source: "export const view = <Widget />;\n",
        role: CodeRole::Library,
    };
    let mut parsers = Parsers::new();
    assert!(analyze(&mut parsers, &ts_input, &rules).custom_hits.is_empty());
    assert_eq!(rules.query_starts(), 0);
    assert_eq!(
        analyze(&mut parsers, &tsx_input, &rules).custom_hits.len(),
        1
    );
    assert_eq!(rules.query_starts(), 1);
}

#[test]
fn ineligible_custom_rules_skip_query_cursor_execution() {
    let config = parse_config(
        concat!(
            "[[custom_rules]]\n",
            "id = \"custom/probe\"\n",
            "language = \"rust\"\n",
            "severity = \"minor\"\n",
            "message = \"found {match}\"\n",
            "why = \"probe\"\n",
            "fix = \"none\"\n",
            "query = \"(identifier) @match\"\n",
            "include = [\"support/**\"]\n",
        ),
        "sloplint.toml",
    )
    .expect("config parses");
    let rules = CustomRules::from_config(&config).expect("rule compiles");
    let mut parsers = Parsers::new();
    let skipped = analyze(
        &mut parsers,
        &FileInput {
            lang: Lang::Rust,
            path: "src/lib.rs",
            source: "pub fn demo() -> i32 { 1 }\n",
            role: CodeRole::Library,
        },
        &rules,
    );
    assert!(skipped.custom_hits.is_empty());
    assert_eq!(rules.query_starts(), 0, "no QueryCursor runs for excluded files");

    let matched = analyze(
        &mut parsers,
        &FileInput {
            lang: Lang::Rust,
            path: "support/lib.rs",
            source: "pub fn demo() -> i32 { 1 }\n",
            role: CodeRole::Library,
        },
        &rules,
    );
    assert_eq!(matched.custom_hits.len(), 1);
    assert_eq!(rules.query_starts(), 1);
}
