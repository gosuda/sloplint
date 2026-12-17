//! Lean 4 constructs the vendored grammar must accept, observed through a
//! raw-tree walk because a hidden MISSING recovery node sets `has_error`
//! without producing a cursor-visible error position.
//!
//! The vendored grammar starts from upstream commit `fefc2ef`, with local
//! fixes recorded in `vendor/tree-sitter-lean/sloplint-grammar.patch`.
//! Each test pins a construct class so a re-vendor cannot silently drop it.
//! There is no external Lean corpus in this repository, so the fixtures
//! below are the coverage.

#[path = "lean_strings.rs"]
mod strings;

use std::ops::ControlFlow;
use std::sync::LazyLock;

use sloplint_core::facts::{ArgShape, ImportKind};
use sloplint_core::lang::Lang;
use sloplint_core::role::CodeRole;
use sloplint_syntax::{Analysis, CustomRules, FileInput, Parsers, analyze};

static NO_CUSTOM: LazyLock<CustomRules> =
    LazyLock::new(|| CustomRules::compile(&[]).expect("empty custom rules compile"));

fn run<'s>(path: &'s str, source: &'s str) -> Analysis<'s> {
    let input = FileInput {
        lang: Lang::Lean,
        path,
        source,
        role: CodeRole::Library,
    };
    let analysis = analyze(&mut Parsers::new(), &input, &NO_CUSTOM);
    assert!(!analysis.timed_out, "{path}: parse timed out:\n{source}");
    analysis
}

fn run_clean<'s>(path: &'s str, source: &'s str) -> Analysis<'s> {
    let tree = parse_raw(source);
    assert!(
        first_problem(&tree).is_none(),
        "{path} has a recovery node: {:?}",
        first_problem(&tree)
    );
    let analysis = run(path, source);
    assert!(
        analysis.parse_error.is_none(),
        "{path} must parse cleanly, first error at {:?}",
        analysis.parse_error
    );
    analysis
}

#[track_caller]
fn run_error(path: &str, source: &str) -> tree_sitter::Tree {
    let analysis = run(path, source);
    let tree = parse_raw(source);
    assert!(
        first_problem(&tree).is_some(),
        "{path}: expected a raw recovery node:\n{source}"
    );
    assert!(
        analysis.parse_error.is_some(),
        "{path}: expected a parse error:\n{source}"
    );
    tree
}

fn parse_raw(source: &str) -> tree_sitter::Tree {
    let language: tree_sitter::Language = tree_sitter_lean::LANGUAGE.into();
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&language).expect("lean language loads");
    let mut checks = 0;
    let mut progress = |_: &tree_sitter::ParseState| {
        checks += 1;
        if checks > 10_000 {
            ControlFlow::Break(())
        } else {
            ControlFlow::Continue(())
        }
    };
    parser
        .parse_with_options(
            &mut |offset, _| source.as_bytes().get(offset..).unwrap_or_default(),
            None,
            Some(tree_sitter::ParseOptions::new().progress_callback(&mut progress)),
        )
        .expect("parser must advance instead of replaying zero-width layout tokens")
}

#[test]
fn malformed_nested_tactic_keeps_progress_and_later_declarations() {
    let source = "theorem nested (h : True) : True := by\n  have inner : True := by\n    have copy := h\n    exact copy ?\n  have outer := inner\n  exact outer\ndef after : Nat := 0\n";
    let tree = run_error("src/malformed_nested.lean", source);
    let root = tree.root_node();
    assert!(root.has_error(), "a dangling named-hole marker is invalid");
    assert_eq!(root.end_byte(), source.len());
    let last_index =
        u32::try_from(root.named_child_count() - 1).expect("test child count fits u32");
    let last = root.named_child(last_index).expect("following declaration");
    assert_eq!(last.kind(), "declaration");
    let definition = last.named_child(0).expect("definition after the error");
    assert_eq!(definition.kind(), "def");
    let name = definition
        .child_by_field_name("name")
        .expect("definition name");
    assert_eq!(name.utf8_text(source.as_bytes()), Ok("after"));
}

#[test]
fn nested_tactic_siblings_preserve_function_and_call_facts() {
    let source = "theorem nested (h : True) : True := by\n  have inner : True := by\n    have copy := h\n    exact copy\n  have outer := inner\n  exact outer\ndef after : Nat := 0\n";
    let analysis = run_clean("src/nested.lean", source);
    assert_eq!(function_names(&analysis), ["nested", "after"]);
    let exacts: Vec<_> = analysis
        .facts
        .calls
        .iter()
        .filter(|call| call.callee == "exact")
        .collect();
    assert_eq!(
        exacts.len(),
        2,
        "both sibling tactics keep their exact application, got {:?}",
        analysis
            .facts
            .calls
            .iter()
            .map(|call| (call.callee, call.pos))
            .collect::<Vec<_>>()
    );
    let mut exact_lines: Vec<u32> = exacts.iter().map(|call| call.pos.line).collect();
    exact_lines.sort_unstable();
    assert_eq!(
        exact_lines,
        [4, 6],
        "the inner and outer exact calls keep their own lines"
    );
    let (nested_line, after_line) = (
        analysis.facts.functions[0].pos.line,
        analysis.facts.functions[1].pos.line,
    );
    assert!(
        exacts
            .iter()
            .all(|call| nested_line < call.pos.line && call.pos.line < after_line),
        "both exact calls belong to the outer proof between the declarations, got {:?}",
        exacts.iter().map(|call| call.pos).collect::<Vec<_>>()
    );
}
#[test]
fn inline_block_comment_after_by_keeps_full_token_span() {
    let source = "theorem t : True := by /- explanation -/ exact trivial\n";
    let analysis = run_clean("src/inline_block_comment.lean", source);
    let tree = parse_raw(source);
    assert_eq!(
        tree.root_node().end_byte(),
        source.len(),
        "the tree must cover the trailing tactic"
    );
    assert_eq!(
        node_texts(&tree, source, "block_comment"),
        ["/- explanation -/"],
        "the comment token must span its full text, not a zero-width extra"
    );
    assert!(
        analysis
            .facts
            .calls
            .iter()
            .any(|call| call.callee == "exact"),
        "the tactic after the inline comment stays visible to the adapter"
    );
}

#[test]
fn outdented_comments_do_not_close_a_do_block() {
    let source = "def f : IO Nat := do\n  pure ()\n-- note\n/- b -/\n-- last\n  pure 2\n";
    let analysis = run_clean("src/f.lean", source);
    assert_eq!(
        analysis
            .facts
            .calls
            .iter()
            .filter(|c| c.callee == "pure")
            .map(|c| c.pos.line)
            .collect::<Vec<_>>(),
        [2, 6]
    );
    run_error(
        "src/f.lean",
        "def f : IO Nat := do\n  pure ()\n/- broken\n  pure 2\n",
    );
}

#[test]
fn inline_raw_string_after_by_keeps_full_token_span() {
    // Tactics are generic terms, so a raw string can occupy the first tactic
    // slot: the layout probe runs there, which is exactly the stale-mark
    // position. Without the fix the scanner emits a zero-width phantom plus
    // the real token, so the tree holds two raw strings instead of one.
    let source = "theorem t : True := by r\"hi\"\n";
    let analysis = run_clean("src/inline_raw_string.lean", source);
    let tree = parse_raw(source);
    assert_eq!(
        tree.root_node().end_byte(),
        source.len(),
        "the tree must cover the raw string tactic"
    );
    assert_eq!(
        node_texts(&tree, source, "raw_string"),
        ["r\"hi\""],
        "the raw string must be one full-span token, not a zero-width phantom plus the text"
    );
    assert!(
        analysis.parse_error.is_none(),
        "the first-slot raw string parses without recovery"
    );
}

fn node_texts(tree: &tree_sitter::Tree, source: &str, kind: &str) -> Vec<String> {
    let mut texts = Vec::new();
    let mut cursor = tree.walk();
    loop {
        let node = cursor.node();
        if node.kind() == kind {
            texts.push(
                node.utf8_text(source.as_bytes())
                    .expect("node text stays in bounds")
                    .to_string(),
            );
        }
        if cursor.goto_first_child() {
            continue;
        }
        while !cursor.goto_next_sibling() {
            if !cursor.goto_parent() {
                return texts;
            }
        }
    }
}

/// True when the tree holds a visible ERROR node or a MISSING node anywhere.
/// When the walk finds no such node but the root still reports an error, the
/// recovery is hidden, so the root position is reported instead of silence.
fn first_problem(tree: &tree_sitter::Tree) -> Option<String> {
    let mut cursor = tree.walk();
    loop {
        let node = cursor.node();
        if node.is_error() || node.is_missing() {
            return Some(format!("{} at {}", node.kind(), node.start_position()));
        }
        if cursor.goto_first_child() {
            continue;
        }
        while !cursor.goto_next_sibling() {
            if !cursor.goto_parent() {
                return tree
                    .root_node()
                    .has_error()
                    .then(|| format!("error at {}", tree.root_node().start_position()));
            }
        }
    }
}

fn function_names<'a>(analysis: &'a Analysis<'a>) -> Vec<&'a str> {
    analysis.facts.functions.iter().map(|f| f.name).collect()
}

#[test]
fn invalid_lean_still_reports_a_parse_error() {
    run_error("src/bad.lean", "def f (x : Nat) :=");
}

#[test]
fn extended_norm_keeps_its_suffix_and_inner_application() {
    let source = "def magnitude (f : ℝ → ℝ) (x : ℝ) := ‖f x‖ₑ\ndef after := 0\n";
    let analysis = run_clean("src/norm.lean", source);
    assert_eq!(function_names(&analysis), ["magnitude", "after"]);
    let tree = parse_raw(source);
    assert_eq!(node_texts(&tree, source, "norm_lit"), ["‖f x‖ₑ"]);
    assert_eq!(node_texts(&tree, source, "app"), ["f x"]);
}

#[test]
fn norm_close_rejects_detached_repeated_or_unknown_subscripts() {
    for source in ["#check ‖x‖ ₑ", "#check ‖x‖ₑₑ", "#check ‖x‖ₐ"] {
        run_error("src/bad_norm.lean", source);
    }
}

#[test]
fn definition_commands_keep_their_shapes() {
    let source = "def add (x : Nat) (y : Nat) : Nat := x + y\ntheorem add_zero (n : Nat) : n + 0 = n := by simp\nlemma add_zero_lemma (n : Nat) : n + 0 = n := by simp\nabbrev MyNat := Nat\naxiom myAx : Nat\nopaque myOp : Nat → Nat\ninstance : ToString Nat where\n  toString _ := \"s\"\ninductive Color where\n  | red : Color\n  | green : Color\nstructure Point where\n  x : Nat\n  y : Nat\nexample : 1 + 1 = 2 := by decide\nconstant myConst : Nat\nmutual\n  def even : Nat → Bool\n    | 0 => true\n    | _ + 1 => !even\nend\n";
    let analysis = run_clean("src/defns.lean", source);
    for want in [
        "add",
        "add_zero",
        "add_zero_lemma",
        "MyNat",
        "myAx",
        "myOp",
        "even",
    ] {
        assert!(
            function_names(&analysis).contains(&want),
            "{want} must surface as a function, got {:?}",
            function_names(&analysis)
        );
    }
    let tree = parse_raw(source);
    let sexp = tree.root_node().to_sexp();
    for shape in [
        "(def ",
        "(theorem ",
        "(abbrev ",
        "(axiom ",
        "(opaque ",
        "(instance ",
        "(inductive ",
        "(ctor_alt ",
        "(structure ",
        "(field ",
        "(example ",
        "(constant ",
        "(mutual)",
        "(match_alt ",
        "(where_struct ",
    ] {
        assert!(
            sexp.contains(shape),
            "tree must contain {shape}, got {sexp}"
        );
    }
}

#[test]
fn control_and_match_terms_keep_their_shapes() {
    let source = "def f (x : Nat) : Nat :=\n  match x with\n  | 0 => 0\n  | n + 1 => n\ndef g (x : Nat) : Nat :=\n  if x = 0 then 1 else 2\ndef h : IO Unit := do\n  let mut n := 0\n  n := n + 1\ndef lam : Nat → Nat := fun x => x + 1\ndef useForall : Prop := ∀ x : Nat, x ≥ 0\ndef tac (h : Nat = 0) : Nat = 0 := by\n  induction h with\n  | refl => exact rfl\n";
    let analysis = run_clean("src/control.lean", source);
    for want in ["f", "g", "h", "lam", "useForall", "tac"] {
        assert!(
            function_names(&analysis).contains(&want),
            "{want} must surface as a function, got {:?}",
            function_names(&analysis)
        );
    }
    let tree = parse_raw(source);
    let sexp = tree.root_node().to_sexp();
    for shape in [
        "(match ",
        "(match_alt ",
        "(if_then_else ",
        "(do_block ",
        "(block_assign ",
        "(fun ",
        "(forall ",
        "(by ",
        "(induction ",
    ] {
        assert!(
            sexp.contains(shape),
            "tree must contain {shape}, got {sexp}"
        );
    }
    assert!(
        analysis.facts.calls.iter().any(|c| c.callee == "exact"),
        "the tactic head application must surface as a call, got {:?}",
        analysis
            .facts
            .calls
            .iter()
            .map(|c| c.callee)
            .collect::<Vec<_>>()
    );
}

#[test]
fn modules_imports_and_comments_parse_clean() {
    let source = "/-! module doc !-/\nimport Std.Data.HashMap\nopen Nat hiding Term in\nopen scoped BigOperators\nopen Nat renaming succ \u{2192} mySucc\nexport Nat (succ add)\nopen only Nat\n/- block -/\n-- line\n/-- doc -/\ndef s : String := \"hello\"\ndef t : String := s!\"value {1 + 2} end\"\n";
    let analysis = run_clean("src/module.lean", source);
    use ImportKind::{Named, Namespace, SideEffect, Wildcard};

    let imports: Vec<_> = analysis
        .facts
        .imports
        .iter()
        .map(|i| {
            (
                i.pos.line,
                i.module.as_ref(),
                i.kind,
                i.name,
                i.alias,
                i.is_reexport,
            )
        })
        .collect();
    assert_eq!(
        imports,
        [
            (2, "Std/Data/HashMap", Namespace, "HashMap", None, false),
            (3, "Nat", Wildcard, "", None, false),
            (4, "BigOperators", SideEffect, "", None, false),
            (5, "Nat", Named, "succ", Some("mySucc"), false),
            (6, "Nat", Named, "succ", None, true),
            (6, "Nat", Named, "add", None, true),
            (7, "only", Wildcard, "", None, false),
            (7, "Nat", Wildcard, "", None, false),
        ]
    );
    assert!(
        analysis
            .facts
            .imports
            .iter()
            .all(|i| i.external_root.is_none()),
        "open namespaces and stdlib imports carry no external root"
    );
    let tree = parse_raw(source);
    let sexp = tree.root_node().to_sexp();
    for shape in [
        "(import ",
        "(open ",
        "(block_comment)",
        "(line_comment)",
        "(module_doc_comment)",
        "(doc_comment)",
        "(str_lit)",
        "(interpolated_str ",
        "(interpolation ",
    ] {
        assert!(
            sexp.contains(shape),
            "tree must contain {shape}, got {sexp}"
        );
    }
}

#[test]
fn selective_opens_bind_only_listed_names_and_keep_alias_positions() {
    use ImportKind::{Named, SideEffect, Wildcard};

    let source = "namespace only\ndef abc := 1\nend only\nopen List hiding head tail in\nopen scoped Classical\nopen List (map reverse)\nopen Nat renaming succ /- gap -/ → advance, zero -> origin\nopen Nat only\nopen scoped List only\n";
    let analysis = run_clean("src/opens.lean", source);
    let imports: Vec<_> = analysis
        .facts
        .imports
        .iter()
        .map(|i| {
            assert!(!i.is_reexport && i.external_root.is_none());
            let local = i.alias.unwrap_or(i.name);
            let start = i.pos.byte as usize;
            if !local.is_empty() {
                assert!(source[start..].starts_with(local));
            }
            (i.module.as_ref(), i.kind, i.name, i.alias)
        })
        .collect();
    assert_eq!(
        imports,
        [
            ("List", Wildcard, "", None),
            ("Classical", SideEffect, "", None),
            ("List", Named, "map", None),
            ("List", Named, "reverse", None),
            ("Nat", Named, "succ", Some("advance")),
            ("Nat", Named, "zero", Some("origin")),
            ("Nat", Wildcard, "", None),
            ("only", Wildcard, "", None),
            ("List", SideEffect, "", None),
            ("only", SideEffect, "", None),
        ]
    );
}

/// `Init`, `Lean`, `Std`, and `Lake` ship with the toolchain; only a root
/// outside them names an external package for import fan-out.
#[test]
fn toolchain_roots_carry_no_external_root() {
    let source = "import Init.Data.Omega\nimport Lean.Data.Json\nimport Std.Data.HashMap\nimport Lake.DSL\nimport Mathlib.Data.List.Basic\n";
    let analysis = run_clean("src/roots.lean", source);
    let roots: Vec<Option<&str>> = analysis
        .facts
        .imports
        .iter()
        .map(|import| import.external_root)
        .collect();
    assert_eq!(
        roots,
        [None, None, None, None, Some("Mathlib")],
        "the four toolchain roots are not external packages"
    );
}

#[test]
fn hash_commands_parse_clean() {
    let source = "#lint\n#find _ + _ = _ + _\n#whnf Nat.add 1 2\n#guard_msgs in\n#eval \"hi\"\n#guard 1 + 1 = 2\n#print Nat\n#check fun x => x\n";
    let analysis = run_clean("src/hashcmd.lean", source);
    let tree = parse_raw(source);
    let sexp = tree.root_node().to_sexp();
    for shape in ["(hash_cmd ", "(hash_name)", "(eval ", "(app "] {
        assert!(
            sexp.contains(shape),
            "tree must contain {shape}, got {sexp}"
        );
    }
    assert!(
        analysis.parse_error.is_none(),
        "#-commands must not error, got {:?}",
        analysis.parse_error
    );
}

#[test]
fn capitalized_arguments_reach_call_facts_without_absorbing_the_next_command() {
    let source = "def M := StateT Nat IO\nWorld \"Lecture10\"\n#check List\n  String\ndef delayed : IO Unit := IO.sleep X\n";
    let analysis = run_clean("src/application.lean", source);
    let tree = parse_raw(source);
    assert_eq!(node_texts(&tree, source, "custom_command_head"), ["World"]);
    let state = analysis
        .facts
        .calls
        .iter()
        .find(|call| call.callee == "StateT" && call.args.len() == 2)
        .expect("StateT retains both type arguments");
    assert!(matches!(state.args[0].shape, ArgShape::Ident("Nat")));
    assert!(matches!(state.args[1].shape, ArgShape::Ident("IO")));
    assert!(analysis.facts.calls.iter().any(|call| {
        call.callee == "List"
            && call.args.len() == 1
            && matches!(call.args[0].shape, ArgShape::Ident("String"))
    }));
    let sleep_lines: Vec<u32> = analysis
        .facts
        .blocking_sleeps
        .iter()
        .map(|pos| pos.line)
        .collect();
    assert_eq!(sleep_lines, [5]);
}

#[test]
fn custom_command_heads_parse_clean() {
    let source = "World \"Lecture10\"\net.semantics.termination \"total\"\n";
    run_clean("src/customcmd.lean", source);
    let sexp = parse_raw(source).root_node().to_sexp();
    assert!(
        sexp.contains("(custom_command "),
        "custom command heads must parse, got {sexp}"
    );
}

#[test]
fn do_try_catch_finally_parse_clean() {
    // `def t4` after a newline-indented `finally` body pins the
    // multi-level-dedent scanner fix: the dedent must unwind both the
    // finally block and the do-block so the next declaration parses.
    let source = "def t2 : IO Unit := do\n  try\n    risky\n  catch\n    | e1 => pure ()\n    | e2 => pure ()\ndef t3 : IO Unit := do\n  try risky catch e => fallback finally done\ndef t1 : IO Unit := do\n  try\n    risky\n  catch e =>\n    pure ()\n  finally\n    cleanup\ndef t4 : Nat := 0\n";
    run_clean("src/dotry.lean", source);
    let sexp = parse_raw(source).root_node().to_sexp();
    for shape in ["(do_try ", "pattern:", "(do_block "] {
        assert!(
            sexp.contains(shape),
            "tree must contain {shape}, got {sexp}"
        );
    }
}

#[test]
fn do_if_without_else_keeps_the_next_statement_outside_the_branch() {
    run_clean(
        "src/do_if.lean",
        "def f : IO Unit := do if true then pure ()\n",
    );

    let source = "def f : IO Nat := do\n  if true then\n    pure ()\n  pure 42\n";
    let analysis = run_clean("src/do_if.lean", source);
    assert!(
        analysis
            .facts
            .calls
            .iter()
            .any(|call| call.callee == "pure" && call.pos.line == 4)
    );
    let tree = parse_raw(source);
    let start = source.find("if true").expect("conditional");
    let enclosing = tree
        .root_node()
        .named_descendant_for_byte_range(start, source.trim_end().len())
        .expect("common ancestor of the conditional and the final call");
    assert_eq!(enclosing.kind(), "do_block", "pure 42 must be a sibling");
}

#[track_caller]
fn assert_blocking_sleep_lines(path: &str, source: &str, expected: &[u32]) {
    let analysis = run_clean(path, source);
    let sleeps = &analysis.facts.blocking_sleeps;
    let lines = sleeps.iter().map(|pos| pos.line);
    assert!(
        lines.eq(expected.iter().copied()),
        "{path}: expected blocking sleeps on {expected:?}, got {sleeps:?}"
    );
}

#[test]
fn do_let_shadows_sleep_across_statements_but_a_nested_let_does_not() {
    assert_blocking_sleep_lines(
        "tests/scope.lean",
        "structure Clock where\n  sleep : UInt32 → IO Unit\ndef f (x : Clock) : IO Unit := do\n  let IO := x; IO.sleep 1\n  IO.sleep 2\n",
        &[],
    );
    assert_blocking_sleep_lines(
        "tests/nested.lean",
        "structure Clock where\n  sleep : UInt32 → IO Unit\ndef f (x : Clock) : IO Unit := do\n  (let IO := x; IO.sleep 1)\n  IO.sleep 2\n",
        &[5],
    );
}

#[test]
fn do_let_shadows_sleep_only_within_its_try_catch_or_finally_body() {
    assert_blocking_sleep_lines(
        "tests/regions.lean",
        "structure Clock where\n  sleep : String → IO Unit\ndef f (clock : Clock) : IO Unit := do\n  try\n    IO.sleep 1\n    let IO := clock\n    IO.sleep \"a\"\n  catch _ =>\n    IO.sleep 2\n  finally\n    IO.sleep 3\n    let IO := clock\n    IO.sleep \"b\"\n",
        &[5, 9, 11],
    );
}

#[test]
fn if_let_parenthesized_binding_shadows_sleep_but_nested_constructor_does_not() {
    assert_blocking_sleep_lines(
        "tests/ctorLocal.lean",
        "inductive W where\n  | IO (n : Nat)\nnamespace W\ndef test (v : Option W) : _root_.IO Unit := do\n  if let some (IO n) := v then IO.sleep 1 else pure ()\nend W\n",
        &[5],
    );
    assert_blocking_sleep_lines(
        "tests/parenthesized.lean",
        "structure Clock where\n  sleep : UInt32 → IO Unit\ndef f (clock : Option Clock) : IO Unit := do\n  if let some (IO) := clock then IO.sleep 1 else pure ()\n  IO.sleep 2\n",
        &[5],
    );
}

#[test]
fn if_let_shadows_sleep_only_in_the_success_branch() {
    assert_blocking_sleep_lines(
        "tests/guarded.lean",
        "structure Clock where\n  sleep : UInt32 → IO Unit\ndef f (clock : Option Clock) : IO Unit := do\n  if let some IO := clock then IO.sleep 1 else pure ()\n  IO.sleep 2\n",
        &[5],
    );
    assert_blocking_sleep_lines(
        "tests/failed_match.lean",
        "structure Clock where\n  sleep : UInt32 → IO Unit\ndef f (clocks : List Clock) : IO Unit := do\n  if let List.cons IO _rest := clocks then IO.sleep 1 else\n    IO.sleep 2\n  IO.sleep 3\n",
        &[5, 6],
    );
    assert_blocking_sleep_lines(
        "tests/no_else.lean",
        "structure Clock where\n  sleep : UInt32 → IO Unit\ndef f (clock : Option Clock) : IO Unit := do\n  if let some IO := clock then IO.sleep 1\n  if let some IO := clock then _root_.IO.sleep 2\n  IO.sleep 3\n",
        &[5, 6],
    );
}

#[test]
fn dependent_if_hyp_shadows_sleep_in_both_branches_but_not_condition_or_after() {
    assert_blocking_sleep_lines(
        "tests/bound.lean",
        "def Eq.sleep {a b : Bool} (_h : a = b) (_t : UInt32) : IO Unit := pure ()\ndef Not.sleep {p : Prop} (_h : Not p) (_t : UInt32) : IO Unit := pure ()\ndef check (b : Bool) : IO Unit := do\n  if IO : b = true then IO.sleep 1 else IO.sleep 2\n  IO.sleep 3\n",
        &[5],
    );
    assert_blocking_sleep_lines(
        "tests/bound_root.lean",
        "def Eq.sleep {a b : Bool} (_h : a = b) (_t : UInt32) : IO Unit := pure ()\ndef Not.sleep {p : Prop} (_h : Not p) (_t : UInt32) : IO Unit := pure ()\ndef check (b : Bool) : IO Unit := do\n  if IO : b = true then _root_.IO.sleep 1 else\n    _root_.IO.sleep 2\n  IO.sleep 3\n",
        &[4, 5, 6],
    );
    assert_blocking_sleep_lines(
        "tests/bound_cond.lean",
        "def check : IO Unit := do\n  if IO : IO.sleep 1 = pure () then IO.sleep 2 else IO.sleep 3\n  IO.sleep 4\n",
        &[2, 3],
    );
}

#[test]
fn nested_do_if_binds_else_to_the_inner_conditional() {
    let source = "def f : IO Unit := do if true then if false then pure () else IO.println 0";
    run_clean("src/nested_do_if.lean", source);
    let tree = parse_raw(source);
    let start = source.find("if false").expect("inner conditional");
    let inner = tree
        .root_node()
        .named_descendant_for_byte_range(start, source.len())
        .expect("inner conditional through the else branch");
    assert_eq!(
        inner.start_byte(),
        start,
        "else must not bind to the outer if"
    );
}

#[test]
fn do_if_does_not_allow_incomplete_terms_or_empty_else_branches() {
    for source in [
        "def f : IO Unit := if true then pure ()\n",
        "def f : IO Nat := do\n  let n := if true then 1\n  pure n\n",
        "def f : IO Unit := do if true then pure () else\n",
    ] {
        run_error("src/do_if.lean", source);
    }
}

#[test]
fn conditional_operands_keep_whole_if_and_bif_as_rhs() {
    fn field_text<'a>(node: tree_sitter::Node<'_>, source: &'a str, field: &str) -> &'a str {
        node.child_by_field_name(field)
            .expect("conditional field")
            .utf8_text(source.as_bytes())
            .expect("field text stays in bounds")
    }

    fn conditional_at<'tree>(
        tree: &'tree tree_sitter::Tree,
        source: &str,
        anchor: &str,
        prefix: &str,
    ) -> tree_sitter::Node<'tree> {
        let anchor_start = source.find(anchor).expect("anchor declaration");
        let start = source[anchor_start..]
            .find(prefix)
            .expect("conditional prefix")
            + anchor_start;
        let node = tree
            .root_node()
            .named_descendant_for_byte_range(start, start + prefix.len())
            .expect("node covering conditional");
        assert_eq!(node.kind(), "if_then_else", "{prefix}");
        assert_eq!(node.start_byte(), start, "{prefix}");
        node
    }

    let source = r"def simple (b : Bool) : Nat := if b then 1 else 0
def decideBool (b : Bool) : Nat := bif b then 1 else 0
def chooseSum (b : Bool) : Nat := 2 + if b then 3 else 1
def scale (b : Bool) : Nat := 2 * if b then 3 else 1
def alias (b : Bool) : Nat := 1 + bif b then 1 else 0
def appendIf (b : Bool) : List Nat := [1] ++ if b then [] else [2]
def wrap (b : Bool) : List Nat := 1 :: if b then [] else [2]
def dollar (b : Bool) : Nat := id $
  if b then 1 else 0
def commaIf (b : Bool) : List Nat :=
  [2] ++
    if b then [] else [3]
def direct (b : Bool) : Ordering :=
  Ordering.eq.then $
  if b then .eq else
  .gt
def comp (x : Nat) : Prop := x = if x == 0 then 0 else x
def plusHyp (x : Nat) : Nat := x + if h : x = 0 then 1 else x
def nestedCond (b c : Bool) : Nat := if b then bif c then 1 else 2 else 3
def consume : List Bool → Nat
  | [] => 0
  | b :: bs => bif b then 1 else consume bs
def runDo (b : Bool) : IO Unit := do
  if b then IO.println 1
  bif b then pure () else pure ()
  pure ()
def after : Nat := 0
";
    let analysis = run_clean("src/conditional_operands.lean", source);
    assert_eq!(
        function_names(&analysis),
        [
            "simple",
            "decideBool",
            "chooseSum",
            "scale",
            "alias",
            "appendIf",
            "wrap",
            "dollar",
            "commaIf",
            "direct",
            "comp",
            "plusHyp",
            "nestedCond",
            "consume",
            "runDo",
            "after",
        ]
    );
    assert!(
        analysis
            .facts
            .calls
            .iter()
            .all(|call| call.callee != "if" && call.callee != "bif"),
        "conditional heads must not surface as calls, got {:?}",
        analysis
            .facts
            .calls
            .iter()
            .map(|call| call.callee)
            .collect::<Vec<_>>()
    );
    let tree = parse_raw(source);
    for (anchor, prefix, cond, then_text, else_text, op) in [
        ("def simple", "if b then 1 else 0", "b", "1", "0", None),
        ("def decideBool", "bif b then 1 else 0", "b", "1", "0", None),
        (
            "def chooseSum",
            "if b then 3 else 1",
            "b",
            "3",
            "1",
            Some("+"),
        ),
        ("def scale", "if b then 3 else 1", "b", "3", "1", Some("*")),
        ("def alias", "bif b then 1 else 0", "b", "1", "0", Some("+")),
        (
            "def appendIf",
            "if b then [] else [2]",
            "b",
            "[]",
            "[2]",
            Some("++"),
        ),
        (
            "def wrap",
            "if b then [] else [2]",
            "b",
            "[]",
            "[2]",
            Some("::"),
        ),
        ("def dollar", "if b then 1 else 0", "b", "1", "0", Some("$")),
        (
            "def commaIf",
            "if b then [] else [3]",
            "b",
            "[]",
            "[3]",
            Some("++"),
        ),
        ("def direct", "if b then .eq", "b", ".eq", ".gt", Some("$")),
        (
            "def comp",
            "if x == 0 then 0 else x",
            "x == 0",
            "0",
            "x",
            Some("="),
        ),
        (
            "def plusHyp",
            "if h : x = 0 then 1 else x",
            "x = 0",
            "1",
            "x",
            Some("+"),
        ),
        (
            "def nestedCond",
            "if b then bif c then 1 else 2 else 3",
            "b",
            "bif c then 1 else 2",
            "3",
            None,
        ),
        (
            "def consume",
            "bif b then 1 else consume bs",
            "b",
            "1",
            "consume bs",
            None,
        ),
        (
            "def runDo",
            "bif b then pure () else pure ()",
            "b",
            "pure ()",
            "pure ()",
            None,
        ),
    ] {
        let node = conditional_at(&tree, source, anchor, prefix);
        assert_eq!(field_text(node, source, "cond"), cond, "{prefix} cond");
        assert_eq!(field_text(node, source, "then"), then_text, "{prefix} then");
        assert_eq!(field_text(node, source, "else"), else_text, "{prefix} else");
        if let Some(op) = op {
            let parent = node.parent().expect("conditional parent");
            assert_eq!(parent.kind(), "binary_op", "{prefix} parent");
            assert_eq!(parent.child_by_field_name("rhs"), Some(node), "{prefix}");
            assert_eq!(field_text(parent, source, "op"), op, "{prefix}");
        }
    }
    let short_do = conditional_at(&tree, source, "def runDo", "if b then IO.println 1");
    assert!(
        short_do.child_by_field_name("else").is_none(),
        "short do if keeps no else branch"
    );
    assert_eq!(field_text(short_do, source, "then"), "IO.println 1");
    let inner = conditional_at(&tree, source, "def nestedCond", "bif c then 1 else 2");
    let outer = inner.parent().expect("inner conditional parent");
    assert_eq!(
        outer.kind(),
        "if_then_else",
        "inner bif binds inside the outer then"
    );
    assert_eq!(outer.child_by_field_name("then"), Some(inner));
    let hyp_node = conditional_at(&tree, source, "def plusHyp", "if h : x = 0 then 1 else x");
    assert_eq!(field_text(hyp_node, source, "hyp"), "h");
}

#[test]
fn conditional_operands_reject_missing_else_and_incomplete_branches() {
    for source in [
        "def invalid (b : Bool) : Nat := if b then 4\n",
        "def incomplete (b : Bool) : Nat := 1 + if b then 4\n",
        "def badB (b : Bool) : Nat := bif b then 0\n",
        "def inspectBool (p : Bool) : IO Unit := do\n  bif p then pure ()\n  pure ()\n",
        "def incomplete (b : Bool) : Nat := 1 + if b then\n",
        "def empty (x : Nat) : Nat := x + if x == 0 then else 3\n",
    ] {
        run_error("src/conditional_operands.lean", source);
    }
}

#[test]
fn do_let_bar_distinguishes_pattern_bindings_from_local_functions() {
    for (source, name) in [
        (
            "def check (x : Option Nat) : IO Nat := do\n  let some n := x | return 0\n  return n\n",
            "n",
        ),
        (
            "def check (x : IO (Option Nat)) : IO Nat := do\n  let some n ← x | return 0\n  return n\n",
            "n",
        ),
        (
            "def main (args : List String) : IO Unit := do\n  let [dir] := args | throw <| IO.userError \"x\"\n  pure ()\n",
            "dir",
        ),
        (
            "def check : IO Nat := do\n  let bump n := n + 1\n  return (bump 0)\n",
            "bump",
        ),
    ] {
        let analysis = run_clean("src/do_let.lean", source);
        let names = analysis.facts.bindings.iter().map(|binding| binding.name);
        assert!(names.eq([name]), "wrong binding for:\n{source}");
    }
}

#[test]
fn do_let_rejects_empty_or_missing_pattern_fallbacks() {
    for source in [
        "def check (x : Option Nat) : IO Nat := do\n  let some n := x |\n",
        "def check (x : IO (Option Nat)) : IO Nat := do\n  let some n ← x |; return n\n",
        "def main (args : List String) : IO Unit := do\n  let [dir] := args |\n",
        "def main (args : List String) : IO Unit := do\n  let [dir] := args\n  pure ()\n",
    ] {
        run_error("src/do_let.lean", source);
    }
}

#[test]
fn destructured_declarations_bind_identifier_leaves_and_receive_writes() {
    let source = "def update (x : Nat) (p : Nat × Nat) : Id Nat := do\n  let mut (x, y) := (x, p.2)\n  x := x + y\n  return x\ndef evidence (p : Nat × Nat × Nat) : Nat :=\n  have ⟨x, ⟨_, z⟩⟩ := p; x + z\ntheorem projection (p : True ∧ True) : True := by\n  obtain ⟨proof, _⟩ := p\n  exact proof\n";
    let analysis = run_clean("src/destructure.lean", source);
    let bindings: Vec<_> = analysis
        .facts
        .bindings
        .iter()
        .map(|binding| {
            assert!(source[binding.pos.byte as usize..].starts_with(binding.name));
            (
                binding.name,
                binding.pos.line,
                binding.write_lines,
                binding.last_write_line,
            )
        })
        .collect();
    assert_eq!(
        bindings,
        [
            ("x", 2, 1, 3),
            ("y", 2, 0, 2),
            ("x", 6, 0, 6),
            ("z", 6, 0, 6),
            ("proof", 8, 0, 8),
        ]
    );
}

#[test]
fn do_block_assign_and_tactic_apps_parse() {
    // NOTE: `calc` chains and `first | …` alternation inside `by` blocks are
    // upstream-parity gaps (identical or worse ERRORs on the pinned grammar),
    // so they are omitted here.
    let source = "def h : IO Unit := do\n  let mut n := 0\n  n := n + 1\n  IO.println n\nexample : 1 = 1 := by\n  intro h\n  apply f\n  rw [h]\n  simp [a, b]\n  repeat exact h\n";
    run_clean("src/doblock.lean", source);
    let sexp = parse_raw(source).root_node().to_sexp();
    for shape in ["(block_assign ", "(app "] {
        assert!(
            sexp.contains(shape),
            "tree must contain {shape}, got {sexp}"
        );
    }
}

#[test]
fn variables_omit_elab_and_relative_imports_parse() {
    let source = "import Std.Basic\nimport .mm0\nimport ..rel\nvariable (x : Nat)\nvariables {α : Type} [Inhabited α]\nomit [Sort] in\ndef f : Nat := 0\nelab \"foo\" x:term : term => x\n";
    let analysis = run_clean("src/misc.lean", source);
    let modules: Vec<_> = analysis
        .facts
        .imports
        .iter()
        .map(|i| (i.module.as_ref(), i.name))
        .collect();
    assert_eq!(
        modules,
        [("Std/Basic", "Basic"), ("mm0", "mm0"), ("rel", "rel")]
    );
    let sexp = parse_raw(source).root_node().to_sexp();
    for shape in ["(import ", "(variable ", "(omit ", "(elab_cmd "] {
        assert!(
            sexp.contains(shape),
            "tree must contain {shape}, got {sexp}"
        );
    }
}

#[test]
fn nested_do_block_sibling_after_dedent() {
    // A `let x ← do` block dedented back to the parent's statement indent:
    // the newline that closed the inner block must still separate the outer
    // statements (regression: the dedent consumed it upstream).
    let source = "def h : IO Unit := do\n  let x ← do\n    pure 1\n  IO.println x\n";
    run_clean("src/nested.lean", source);
    let sexp = parse_raw(source).root_node().to_sexp();
    assert!(
        sexp.matches("stmt:").count() >= 2,
        "the sibling after a dedented inner block must be a stmt, got {sexp}"
    );
}

#[test]
fn first_problem_agrees_with_has_error() {
    let clean = parse_raw("def f (x : Nat) : Nat := x\n");
    assert!(!clean.root_node().has_error());
    assert!(first_problem(&clean).is_none());

    let broken = run_error("src/broken.lean", "def broken (x : Nat) :=\n");
    assert!(broken.root_node().has_error());
}

#[test]
fn tactic_vocabulary_keyword_tails_parse() {
    // rw/simp/refine with keyword tails (`at`, `+flag`) parse as term
    // applications — `at`/`only` are plain identifiers here and `+x` is a
    // unary-op argument; no dedicated tactic rule needed.
    for source in [
        "theorem t : True := by\n  rw [foo] at h\n  exact h\n",
        "theorem t : True := by\n  simp +arith [a] at h ⊢\n",
        "theorem t : True := by\n  refine ⟨h, ?_⟩ <;> simp [a]\n",
        "theorem t : True := by\n  intro s hs\n  constructor\n",
        "theorem t : True := by\n  induction n with\n  | zero => rfl\n  | succ n ih => simp [ih]\n",
    ] {
        run_clean("src/tactic.lean", source);
    }
}

#[test]
fn quantifier_comparison_binders_parse() {
    // `∀ᶠ` is upstream-parity broken (identical ERROR on the pinned grammar).
    run_clean(
        "src/quant.lean",
        "theorem t : ∀ ε > 0, ∃ N > 0, N = N := by sorry\n",
    );
}

#[test]
fn for_loop_and_have_forms_parse() {
    for source in [
        "def f : IO Unit := do\n  for x in xs do\n    IO.println x\n",
        "def f : IO Unit := do\n  for h : x in xs do\n    pure h\n",
        "def f : IO Unit := do\n  for x in xs, y in ys do\n    IO.println (x + y)\n",
        "theorem t : True := by\n  have h : True\n  · exact True.intro\n",
        "theorem t : True := by\n  have : True := True.intro\n  exact this\n",
    ] {
        run_clean("src/loops.lean", source);
    }
}

#[test]
fn attribute_erasure_and_option_dotnames_parse() {
    for source in [
        "attribute [-simp] Fintype.sum_sum_type\n",
        "set_option linter.verso.manual.headerTags false in\ntheorem t : True := True.intro\n",
        "open scoped Classical in\ndef f : Nat := 0\n",
    ] {
        run_clean("src/attrs.lean", source);
    }
}

#[test]
fn anonymous_let_and_instance_bindings_parse() {
    for source in [
        "def pick : Nat := let := 4; this\n",
        "def step : Nat := let : Nat := 2; this\n",
        "def nested : Nat := let : Nat := (1 + 2) * 2; this\n",
        "def tail : Nat := (let : Nat := 4; this) + 1\n",
        "def later : Nat := let : Nat := 3; this\n",
        "def doIt : IO Nat := do\n  let := 7\n  pure this\n",
        "example : True := by\n  let := True.intro\n  exact this\n",
        "example : True := by\n  let : True := True.intro; exact this\n",
        "def seed : Nat :=\n  let : Nat := 3 -- seed\n  this + 5\n",
        "def run : Nat :=\n  let : Nat :=\n    (2 + 3)\n  this + 1\n",
        "example : True := by\n  letI := (⟨1⟩ : Inhabited Nat)\n  exact True.intro\n",
        "example : True := by\n  letI := (⟨3⟩ : Inhabited Nat)\n  trivial\n",
        "def f : Nat := letI : Inhabited Nat := ⟨3⟩; default\n",
        "def f : Nat := (letI := (⟨1⟩ : Inhabited Nat); default)\n",
        "def f : IO Nat := do\n  let mut : Nat := 3\n  pure this\n",
        "def f : Nat :=\n  letI : Inhabited Nat := ⟨3⟩\n  have : True := True.intro\n  default\n",
        "def step : Nat :=\n  let : Nat := 2\n  let : Nat := this + 1\n  this\n",
        "def newlineBody : Nat :=\n  let := 3\n  this + 5\n",
    ] {
        let analysis = run("src/anon_let.lean", source);
        assert!(
            analysis.parse_error.is_none(),
            "anonymous binding must parse cleanly:\n{source}"
        );
    }
}

#[test]
fn anonymous_let_and_let_instance_bind_this_without_obtain() {
    for source in [
        "def pick : Nat := let := 4; this\n",
        "def step : Nat := let : Nat := 2; this\n",
        "def f : IO Nat := do\n  let := 7\n  pure this\n",
        "example : True := by\n  let := True.intro\n  exact this\n",
        "def f : Nat := letI : Inhabited Nat := ⟨3⟩; default\n",
    ] {
        let analysis = run("src/this_bind.lean", source);
        assert!(analysis.parse_error.is_none(), "{source}");
        assert!(
            analysis
                .facts
                .bindings
                .iter()
                .any(|binding| binding.name == "this"),
            "anonymous let/letI must bind this:\n{source}"
        );
    }
    let obtain = run(
        "src/obtain_anon.lean",
        "example : True := by\n  obtain : True := True.intro\n  trivial\n",
    );
    assert!(obtain.parse_error.is_none());
    assert!(
        obtain
            .facts
            .bindings
            .iter()
            .all(|binding| binding.name != "this"),
        "anonymous obtain does not bind this"
    );
}

#[test]
fn anonymous_let_and_instance_syntax_negatives_stay_errors() {
    for source in [
        "example (h : True) : True := by\n  obtain h | := h\n  exact h\n",
        "example (h : True) : True := by\n  obtain | h := h\n  exact h\n",
        "def f : IO Nat := do\n  let : Nat := 3 | return 0\n  pure this\n",
        "def f : IO Nat := do\n  let ← pure 2\n  pure this\n",
        "def f : Nat := let rec : Nat := 1; this\n",
        "def f : Nat := let : := 1; this\n",
        "def f : Nat := let := ; this\n",
        "def f : Nat := let : Nat := 1\n",
        "def value : Nat := letI := (⟨1⟩ : Inhabited Nat)\n",
        "def n : Nat := let := 1 this\n",
    ] {
        run_error("src/anon_negative.lean", source);
    }
}

#[test]
fn semantic_invalid_anonymous_forms_remain_syntax_clean() {
    for source in [
        "example : True := by\n  letI : Inhabited Nat :=\n  trivial\n",
        "example : True := by\n  obtain : True := True.intro\n  exact this\n",
    ] {
        let analysis = run("src/anon_semantic.lean", source);
        assert!(
            analysis.parse_error.is_none(),
            "compiler-semantic failure is still syntax-valid:\n{source}"
        );
    }
}

#[test]
fn obtain_alternatives_preserve_patterns_without_tactic_calls() {
    let source =
        "example (h : True ∨ True) : True := by\n  obtain a | b := h\n  · exact a\n  · exact b\n";
    let analysis = run("src/obtain_alt.lean", source);
    assert!(analysis.parse_error.is_none());
    let names: Vec<_> = analysis
        .facts
        .bindings
        .iter()
        .map(|binding| binding.name)
        .collect();
    assert!(names.contains(&"a"), "{names:?}");
    assert!(names.contains(&"b"), "{names:?}");
    assert!(
        analysis
            .facts
            .calls
            .iter()
            .all(|call| call.callee != "obtain" && call.callee != "·"),
        "tactic head/bullet must not become a call: {:?}",
        analysis
            .facts
            .calls
            .iter()
            .map(|call| call.callee)
            .collect::<Vec<_>>()
    );

    let nested = run(
        "src/obtain_pattern.lean",
        "example (h : (True ∧ True) ∨ True) : True := by\n  obtain ⟨x, _⟩ | x := h\n  · exact x\n  · exact x\n",
    );
    assert!(nested.parse_error.is_none());
    assert!(
        nested
            .facts
            .bindings
            .iter()
            .any(|binding| binding.name == "x")
    );

    let tactic = run(
        "src/obtain_tactic.lean",
        "example (h : True) : True := by\n  obtain h' := h\n  exact h'\n",
    );
    assert!(tactic.parse_error.is_none());
    assert!(tactic.facts.calls.iter().any(|call| call.callee == "exact"));
}

#[test]
fn lean_anonymous_and_obtain_review_controls() {
    let nested = run(
        "src/obtain_nested.lean",
        "example (h : (True ∨ True) ∧ True) : True := by\n  obtain ⟨a | b, _⟩ := h\n  · exact a\n  · exact b\n",
    );
    assert!(nested.parse_error.is_none());
    for name in ["a", "b"] {
        assert!(
            nested
                .facts
                .bindings
                .iter()
                .any(|binding| binding.name == name)
        );
    }

    let typed = run(
        "src/obtain_typed.lean",
        "example (h : True ∨ True) : True := by\n  obtain a | b : True ∨ True := h\n  · exact a\n  · exact b\n",
    );
    assert!(typed.parse_error.is_none());
    for name in ["a", "b"] {
        assert!(
            typed
                .facts
                .bindings
                .iter()
                .any(|binding| binding.name == name)
        );
    }

    let type_only = run(
        "src/obtain_type_only.lean",
        "example : True := by\n  obtain a | b : True ∨ True\n  · trivial\n  · trivial\n",
    );
    assert!(type_only.parse_error.is_some());

    let explicit = run(
        "src/obtain_explicit.lean",
        "example (h : (True ∧ True) ∨ True) : True := by\n  obtain a | (b : True) := h\n  · exact a\n  · exact b\n",
    );
    assert!(explicit.parse_error.is_none());
    assert!(
        explicit
            .facts
            .bindings
            .iter()
            .any(|binding| binding.name == "b")
    );
    assert!(
        explicit
            .facts
            .bindings
            .iter()
            .all(|binding| binding.name != "True")
    );

    let cdot = run(
        "src/cdot.lean",
        "def applyOne : (Nat → Nat) → Nat := (· 1)\n",
    );
    assert!(cdot.parse_error.is_none());
    assert!(cdot.facts.calls.iter().any(|call| call.callee == "·"));

    for source in [
        "def f : IO Nat := do\n  let : Nat ← pure 2\n  pure this\n",
        "def f : Nat :=\n  let : Nat :=\n    1\n",
        "example (h : True) : True := by\n  obtain /- c -/ | h := h\n  exact h\n",
        "def f : Nat := let a | b := 1; this\n",
        "def f : Nat :=\n  let : Nat := (1 +\n    2)\n",
        "def f : Nat :=\n  let := (1 +\n    2)\n",
    ] {
        run_error("src/anon_review_negative.lean", source);
    }
}
