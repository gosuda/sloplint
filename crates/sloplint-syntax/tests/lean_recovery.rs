//! Lean recovery preserves healthy commands and the original source coordinates.

use std::sync::LazyLock;

use sloplint_core::lang::Lang;
use sloplint_core::role::CodeRole;
use sloplint_core::{Confidence, CustomRuleSpec, Severity};
use sloplint_syntax::{Analysis, CustomRules, FileInput, Parsers, analyze};

static NO_CUSTOM: LazyLock<CustomRules> =
    LazyLock::new(|| CustomRules::compile(&[]).expect("empty custom rules compile"));

fn run(source: &str) -> Analysis<'_> {
    let input = FileInput {
        lang: Lang::Lean,
        path: "src/recovery.lean",
        source,
        role: CodeRole::Library,
    };
    analyze(&mut Parsers::new(), &input, &NO_CUSTOM)
}

fn assert_partial(analysis: &Analysis<'_>, error_line: u32) {
    assert!(analysis.partial, "the surviving commands must be analyzed");
    assert!(
        !analysis.timed_out,
        "small malformed inputs must not time out"
    );
    assert_eq!(
        analysis
            .parse_error
            .expect("the original error remains")
            .line,
        error_line,
    );
}

fn functions<'s>(analysis: &Analysis<'s>) -> Vec<(&'s str, u32)> {
    analysis
        .facts
        .functions
        .iter()
        .map(|function| (function.name, function.pos.line))
        .collect()
}

fn import_lines(analysis: &Analysis<'_>) -> Vec<u32> {
    analysis
        .facts
        .imports
        .iter()
        .map(|import| import.pos.line)
        .collect()
}

#[test]
fn hidden_missing_keeps_both_neighbors() {
    let source = "import Lean\n\
                  \n\
                  open Lean Meta\n\
                  \n\
                  def good (x : Nat) : Nat := x + 1\n\
                  \n\
                  theorem le_mid : MyNat.le = (.≤.) := rfl\n\
                  \n\
                  def after (y : Nat) : Nat := y * 2\n\
                  \n\
                  open Foo.Bar\n";
    let analysis = run(source);
    assert_partial(&analysis, 7);
    assert_eq!(functions(&analysis), [("good", 5), ("after", 9)]);
    assert_eq!(import_lines(&analysis), [1, 3, 3, 11]);
    assert!(analysis.tainted.contains(7));
    for line in [1, 3, 5, 9, 11] {
        assert!(!analysis.tainted.contains(line), "healthy line {line}");
    }
}

#[test]
fn indented_commands_recover_independently() {
    let source = "namespace Demo\n\
                  \n\
                  \x20\x20 open Lean Meta\n\
                  \n\
                  \x20\x20 theorem mid : MyNat.le = (.≤.) := rfl\n\
                  \n\
                  \x20\x20 open Foo.Bar\n\
                  \n\
                  end Demo\n";
    let analysis = run(source);
    assert_partial(&analysis, 5);
    assert_eq!(import_lines(&analysis), [3, 3, 7]);
    assert!(analysis.tainted.contains(5));
    for line in [1, 3, 7, 9] {
        assert!(!analysis.tainted.contains(line), "healthy line {line}");
    }
}

#[test]
fn braced_tactic_taints_only_its_swallowed_commands() {
    let source = "import Lean\n\
                  \n\
                  open Lean Meta\n\
                  \n\
                  def good (x : Nat) : Nat := x + 1\n\
                  \n\
                  example (h : A ∨ B) : True := by\n\
                  \x20 constructor\n\
                  \x20 {\n\
                  \x20   cases h with\n\
                  \x20   | inl a => trivial\n\
                  \x20   | inr b => trivial\n\
                  \x20 }\n\
                  \n\
                  open Foo.Bar\n";
    let analysis = run(source);
    assert_partial(&analysis, 7);
    assert_eq!(functions(&analysis), [("good", 5)]);
    assert_eq!(import_lines(&analysis), [1, 3, 3]);
    assert!(!analysis.tainted.contains(3));
    assert!(!analysis.tainted.contains(5));
    assert!(analysis.tainted.contains(7));
    assert!(analysis.tainted.contains(15));
}

const GAPLESS: &str = "import Lean\n\
                      \n\
                      open Lean Meta Std.HashSet\n\
                      \n\
                      variable [BEq α] [Hashable α]\n\
                      \n\
                      def good (x : Nat) : Nat := x\n\
                      \n\
                      def anyM [Monad m] (s : Std.HashSet α) (f : α → m Bool) : m Bool := do\n\
                      \x20 for a in s do\n\
                      \x20   let value := if ← f a then\n\
                      \x20     true\n\
                      \x20 return false\n";

#[test]
fn short_do_conditional_keeps_the_complete_loop() {
    let source = GAPLESS
        .replace("let value := if", "if")
        .replace("true\n", "return true\n");
    let analysis = run(&source);
    assert!(!analysis.partial && analysis.parse_error.is_none() && !analysis.timed_out);
    assert_eq!(functions(&analysis), [("good", 7), ("anyM", 9)]);
}

#[test]
fn gapless_error_root_keeps_healthy_prefix() {
    let analysis = run(GAPLESS);
    assert_partial(&analysis, 9);
    assert_eq!(functions(&analysis), [("good", 7)]);
    assert_eq!(import_lines(&analysis), [1, 3, 3, 3]);
    assert!(!analysis.tainted.contains(7));
    assert!(analysis.tainted.contains(9));
    assert!(analysis.tainted.contains(13));
}

#[test]
fn trailing_comments_do_not_erase_healthy_commands() {
    for comment in [
        "-- ordinary comment",
        "/- ordinary comment -/",
        "-- sloplint-allow-file: retained trailing directive",
        "/- sloplint-allow-file: retained trailing directive -/",
    ] {
        let source = GAPLESS.replace(
            "open Lean Meta Std.HashSet",
            &format!("open Lean Meta Std.HashSet {comment}"),
        );
        let analysis = run(&source);
        assert_partial(&analysis, 9);
        assert_eq!(import_lines(&analysis), [1, 3, 3, 3], "{comment}");
        assert_eq!(functions(&analysis), [("good", 7)], "{comment}");
        assert!(!analysis.tainted.contains(3), "{comment}");
        assert_eq!(
            analysis.comments.iter().any(|text| text.text == comment),
            comment.contains("sloplint-allow-file"),
            "only directive comments remain available for suppression processing",
        );
    }
}

#[test]
fn fragment_recovery_keeps_earlier_blanking_and_taint() {
    let source = GAPLESS.replace(
        "def anyM",
        "theorem le_mid : MyNat.le = (.≤.) := rfl\n\ndef anyM",
    );
    let analysis = run(&source);
    assert_partial(&analysis, 9);
    assert_eq!(functions(&analysis), [("good", 7)]);
    assert_eq!(import_lines(&analysis), [1, 3, 3, 3]);
    for line in [9, 11, 12, 13, 14, 15] {
        assert!(analysis.tainted.contains(line), "removed line {line}");
    }
    for line in [1, 3, 5, 7] {
        assert!(!analysis.tainted.contains(line), "healthy line {line}");
    }
}

#[test]
fn comments_from_both_recovery_stages_remain_available() {
    let source = GAPLESS
        .replace(
            "def anyM",
            "theorem le_mid : MyNat.le = (.≤.) := rfl -- sloplint-allow-file: removed theorem\n\ndef anyM",
        )
        .replace(
            " return false",
            " -- sloplint-allow-file: removed loop\n return false",
        );
    let analysis = run(&source);
    assert_partial(&analysis, 9);
    assert_eq!(functions(&analysis), [("good", 7)]);
    for text in ["removed theorem", "removed loop"] {
        assert!(
            analysis
                .comments
                .iter()
                .any(|comment| comment.text.contains(text)),
            "the original parse must retain comment {text:?}",
        );
    }
}

#[test]
fn error_root_keeps_a_healthy_suffix() {
    let source = format!("{GAPLESS}\ndef after (y : Nat) : Nat := y\n");
    let analysis = run(&source);
    assert_partial(&analysis, 11);
    assert_eq!(functions(&analysis), [("good", 7), ("after", 15)]);
    assert_eq!(import_lines(&analysis), [1, 3, 3, 3]);
    assert!(!analysis.tainted.contains(15));
}

#[test]
fn an_unclosed_bracket_does_not_swallow_later_commands() {
    let source = "def good := 1\ndef bad (x : Nat := x\ndef after (y : Nat) : Nat := y\n";
    let analysis = run(source);
    assert_partial(&analysis, 3);
    assert_eq!(functions(&analysis), [("good", 1), ("after", 3)]);
    assert!(
        analysis.tainted.contains(2),
        "the broken declaration is removed"
    );
    assert!(
        !analysis.tainted.contains(3),
        "the command after the unbalanced bracket survives"
    );
}

#[test]
fn text_inside_unicode_term_brackets_is_not_a_declaration() {
    let source = "def bad := ⟨\ndef after (x : Nat) : Nat := x\n⟩\ndef tail := 2\n";
    let analysis = run(source);
    assert_partial(&analysis, 2);
    assert_eq!(functions(&analysis), [("tail", 4)]);
    for line in [1, 2, 3] {
        assert!(
            analysis.tainted.contains(line),
            "the broken bracket text is removed"
        );
    }
    assert!(
        !analysis.tainted.contains(4),
        "the declaration after the brackets survives"
    );
}

#[test]
fn recovered_suffix_keeps_its_attributes_and_modifiers() {
    for prefix in ["@[simp]\nprivate ", "public meta ", "noncomputable "] {
        let source = format!("{GAPLESS}\n{prefix}def after (y : Nat) : Nat := y\n");
        let analysis = run(&source);
        assert_partial(&analysis, 11);
        let after = analysis
            .facts
            .functions
            .iter()
            .find(|function| function.name == "after")
            .expect("the declaration after the failed command survives");
        assert!(!analysis.tainted.contains(after.pos.line), "{prefix}");
        assert!(!analysis.tainted.contains(15), "prefix row: {prefix}");
    }
}

#[test]
fn command_text_inside_literals_and_comments_is_not_recovered() {
    for opaque in [
        "\"before\ndef ghost (x : Nat) : Nat := x\nafter\"",
        "r#\"before\ndef ghost (x : Nat) : Nat := x\nafter\"#",
        "/- before\n/- nested -/\ndef ghost (x : Nat) : Nat := x\nafter -/",
        "s!\"before {\"nested\"}\ndef ghost (x : Nat) : Nat := x\nafter\"",
        "`(command|\ndef ghost (x : Nat) : Nat := x\n)",
    ] {
        let source = format!("{GAPLESS}\n {opaque}\n\ndef after (y : Nat) : Nat := y\n");
        let analysis = run(&source);
        assert!(analysis.partial, "healthy commands survive: {opaque}");
        assert!(!analysis.timed_out, "small input must finish: {opaque}");
        assert!(analysis.parse_error.is_some(), "original error: {opaque}");
        let names: Vec<_> = functions(&analysis)
            .into_iter()
            .map(|(name, _)| name)
            .collect();
        assert_eq!(names, ["good", "after"], "{opaque}");
    }
}

#[test]
fn commands_exposed_from_unsupported_string_arguments_are_not_code() {
    for contents in ["open Ghost\n", "def ghost (x : Nat) : Nat := x\nafter"] {
        let broken = format!("deprecated_module\n \"before\n{contents}\"\n");
        let failed = run(&broken);
        assert!(
            !failed.partial,
            "no independent command survives: {contents}"
        );
        assert!(
            failed.facts.functions.is_empty(),
            "quoted declarations: {contents}"
        );
        assert!(
            failed.facts.imports.is_empty(),
            "quoted imports: {contents}"
        );

        let source = format!("{broken}\ndef after (y : Nat) : Nat := y\n");
        let analysis = run(&source);
        assert!(
            analysis.partial,
            "the real declaration survives: {contents}"
        );
        assert_eq!(
            functions(&analysis)
                .iter()
                .map(|(name, _)| *name)
                .collect::<Vec<_>>(),
            ["after"]
        );
        assert!(
            analysis.facts.imports.is_empty(),
            "quoted imports: {contents}"
        );
        assert!(
            analysis.tainted.contains(3),
            "quoted code is removed: {contents}"
        );
    }
}

#[test]
fn module_preamble_does_not_become_a_failed_fragment() {
    let source = format!("module\n{GAPLESS}");
    let analysis = run(&source);
    assert_partial(&analysis, 10);
    assert_eq!(functions(&analysis), [("good", 8)]);
    assert_eq!(import_lines(&analysis), [2, 4, 4, 4]);
    assert!(!analysis.tainted.contains(1));
}

#[test]
fn a_file_without_surviving_commands_stays_failed() {
    let source = "deprecated_module\n\
                  \x20 \"This module has been moved\"\n\
                  \x20 (since := \"2026-10-05\")\n";
    let analysis = run(source);
    assert!(analysis.parse_error.is_some());
    assert!(!analysis.partial);
    assert!(analysis.facts.functions.is_empty());
    assert!(analysis.facts.imports.is_empty());
}

#[test]
fn comments_alone_do_not_count_as_recovered_code() {
    let source = "-- sloplint-allow-file: comment without surviving commands\n\
                  theorem le_mid : MyNat.le = (.≤.) := rfl\n";
    let analysis = run(source);
    assert!(analysis.parse_error.is_some());
    assert!(!analysis.partial, "a surviving comment is not a command");
    assert!(analysis.facts.functions.is_empty());
    assert!(analysis.facts.imports.is_empty());
    assert_eq!(analysis.comments.len(), 1);
}

fn query_rule(language: &str, query: &str) -> CustomRuleSpec {
    CustomRuleSpec {
        id: format!("custom/{language}-hit"),
        language: language.to_string(),
        grammar: None,
        severity: Severity::Minor,
        confidence: Confidence::Medium,
        message: "hit".to_string(),
        why: "test why".to_string(),
        fix: "test fix".to_string(),
        query: query.to_string(),
        include: Vec::new(),
        exclude: Vec::new(),
    }
}

#[test]
fn a_stray_token_keeps_the_declaration_on_its_row() {
    let source = "; def after : True := by\n  sorry\n";
    let rules = CustomRules::compile(&[query_rule("lean", "(sorry) @match")])
        .expect("probe query compiles");
    let input = FileInput {
        lang: Lang::Lean,
        path: "src/recovery.lean",
        source,
        role: CodeRole::Library,
    };
    let analysis = analyze(&mut Parsers::new(), &input, &rules);
    assert_partial(&analysis, 1);
    assert_eq!(
        functions(&analysis),
        [("after", 1)],
        "the declaration beside the stray token survives"
    );
    assert!(!analysis.tainted.contains(1), "a separator truncates nothing");
    assert!(
        !analysis.tainted.contains(2),
        "the declaration body is not blanked"
    );
    let hits: Vec<u32> = analysis
        .custom_hits
        .iter()
        .map(|hit| hit.pos.line)
        .collect();
    assert_eq!(hits, [2], "the body stays available to rules");
}

fn query_hits<'s>(analysis: &Analysis<'s>) -> Vec<(u32, &'s str)> {
    analysis
        .custom_hits
        .iter()
        .map(|hit| (hit.pos.line, hit.captures[0].1))
        .collect()
}

#[test]
fn custom_captures_skip_leaves_the_normalizer_wrote() {
    const NAME: &str = "(let name: (identifier) @match)";
    let pipes =
        "example (h : (True ∨ True) ∧ True) : True := by\n  obtain ⟨a | a, b⟩ := h\n  · exact a\n";
    let cases = [
        ("def pick : Nat := let := 4; this\n", NAME, &[][..]),
        ("def pick : Nat := let x := 4; x\n", NAME, &["x"][..]),
        (
            "def pick : Nat := let := 4; let x := this; x\n",
            NAME,
            &["x"],
        ),
        (
            "def pick : Nat := letI := 4; let x := this; x\n",
            NAME,
            &["x"],
        ),
        (
            "def pick : Nat := let : Nat := 4; let x := this; x\n",
            NAME,
            &["x"],
        ),
        (
            "def pick : Nat := let := 4; this\n",
            "(let name: (identifier) @name) @match",
            &[],
        ),
        (
            "def pick : Nat := let := 4; this\n",
            "(let) @match",
            &["let := 4; this"],
        ),
        ("def pick : Nat := let := 4; this\n", "\":=\" @match", &[":="]),
        (pipes, "\",\" @match", &[","]),
    ];
    let mut found = Vec::new();
    let mut expected = Vec::new();
    for (source, query, texts) in cases {
        let rules = CustomRules::compile(&[query_rule("lean", query)]).expect("query compiles");
        let input = FileInput {
            lang: Lang::Lean,
            path: "src/recovery.lean",
            source,
            role: CodeRole::Library,
        };
        let analysis = analyze(&mut Parsers::new(), &input, &rules);
        assert!(analysis.parse_error.is_none(), "{source}");
        let hits: Vec<String> = query_hits(&analysis)
            .into_iter()
            .map(|(_, text)| text.to_string())
            .collect();
        found.push((source, query, hits));
        expected.push((
            source,
            query,
            texts.iter().map(ToString::to_string).collect::<Vec<_>>(),
        ));
    }
    assert_eq!(found, expected);
}

#[test]
fn rewritten_captures_do_not_consume_the_hit_budget() {
    let mut source = "def pick : Nat := let := 4; this\n".repeat(1_100);
    source.push_str("def last : Nat := let x := 4; x\n");
    let rules = CustomRules::compile(&[query_rule("lean", "(let name: (identifier) @match)")])
        .expect("query compiles");
    let input = FileInput {
        lang: Lang::Lean,
        path: "src/recovery.lean",
        source: &source,
        role: CodeRole::Library,
    };
    let analysis = analyze(&mut Parsers::new(), &input, &rules);
    assert_eq!(query_hits(&analysis), [(1_101, "x")]);
    assert!(
        analysis.custom_capped.is_empty(),
        "{:?}",
        analysis.custom_capped
    );
}

#[test]
fn stray_tokens_keep_healthy_declarations_and_taint_severed_tails() {
    let rules = CustomRules::compile(&[query_rule("lean", "(declaration) @match")])
        .expect("query compiles");
    let cases = [
        ("; def after : True := by\n  sorry\n", &[1][..]),
        (";\ndef after : True := by\n  sorry\n", &[2][..]),
        (") def after : True := trivial\n", &[1]),
        ("def after : True := trivial ;\n", &[1]),
        ("def after : True :=\n  trivial ;\ndef b : Nat := 1\n", &[1, 3]),
        ("def after : True := trivial\n  ;\ndef b : Nat := 1\n", &[1, 3]),
        ("def a : Nat := 1 + ;\ndef b : Nat := 2\n", &[2]),
    ];
    let mut found = Vec::new();
    let mut expected = Vec::new();
    for (source, lines) in cases {
        let input = FileInput {
            lang: Lang::Lean,
            path: "src/recovery.lean",
            source,
            role: CodeRole::Library,
        };
        let analysis = analyze(&mut Parsers::new(), &input, &rules);
        assert!(analysis.partial && analysis.parse_error.is_some(), "{source}");
        let untainted: Vec<u32> = query_hits(&analysis)
            .into_iter()
            .map(|(line, _)| line)
            .filter(|&line| !analysis.tainted.contains(line))
            .collect();
        found.push((source, untainted));
        expected.push((source, lines.to_vec()));
    }
    assert_eq!(found, expected);
}

#[test]
fn tactic_proofs_close_without_swallowing_neighbors() {
    for (label, snippet, after_line) in [
        (
            "split",
            "example (h : True ∨ True) : True := by\n  rcases h with h | h\n  · exact h\n  · exact h\n",
            6,
        ),
        (
            "nested",
            "example (h : True ∧ True ∧ True) : True := by\n  rcases h with ⟨_, ⟨x, _⟩⟩\n  exact x\n",
            5,
        ),
        (
            "simpOnly",
            "example (n : Nat) (h : n + 0 = 2) : n = 2 := by\n  simpa only [Nat.add_zero] using h\n",
            4,
        ),
        (
            "decl",
            "example (n : Nat) : n = n := by\n  have clear (m : Nat) : m = m := rfl\n  exact clear n\n",
            5,
        ),
        (
            "orCase",
            "example (h : (True ∨ True) ∧ True) : True := by\n  rcases h with ⟨a | a, _⟩\n  · exact a\n  · exact a\n",
            6,
        ),
        (
            "rcEq",
            "example (x : Nat) : True := by\n  rcases e : x with _ | n\n  · exact True.intro\n  · exact True.intro\n",
            6,
        ),
        (
            "more",
            "example (a b : True ∧ True) : True := by\n  rcases a, b with ⟨⟨x, _⟩, ⟨_, _⟩⟩\n  exact x\n",
            5,
        ),
        (
            "haveFn",
            "example (h : True) : True := by\n  have useIt (x : True) : True := x\n  exact useIt h\n",
            5,
        ),
    ] {
        let source =
            format!("def before (x : Nat) : Nat := x\n{snippet}def after (y : Nat) : Nat := y\n");
        let analysis = run(&source);
        assert!(
            !analysis.partial && analysis.parse_error.is_none() && !analysis.timed_out,
            "{label}"
        );
        assert_eq!(
            functions(&analysis),
            [("before", 1), ("", 2), ("after", after_line)],
            "{label}"
        );
    }
}

#[test]
fn multiple_rcases_targets_share_one_pattern() {
    let valid = "example (a b : True ∧ True) : True := by\n  rcases a, b with ⟨⟨_, a⟩, ⟨b, _⟩⟩\n  exact a\n";
    let clean = run(valid);
    assert!(!clean.timed_out && clean.parse_error.is_none());
    assert!(!clean.facts.calls.iter().any(|call| call.callee == "rcases"));
    let separate = run(
        "example (a b : True ∧ True) : True := by\n  rcases a, b with ⟨_, a⟩, ⟨b, _⟩\n  exact a\n",
    );
    assert!(separate.parse_error.is_some() && !separate.timed_out);
}

#[test]
fn incomplete_tactic_at_eof_keeps_parse_error() {
    for (label, source) in [
        (
            "rcases h with",
            "example (h : True) : True := by\n  rcases h with\n",
        ),
        (
            "simpa using",
            "example (h : True) : True := by\n  simpa using\n",
        ),
    ] {
        let analysis = run(source);
        assert!(analysis.parse_error.is_some(), "{label}");
        assert!(!analysis.timed_out, "{label}");
    }
}
