//! Representative Quint shapes the adapter reads, pinned through `analyze`
//! plus a raw-tree check.
//!
//! The vendored grammar (`vendor/tree-sitter-quint` at `f3b26e6`, npm
//! `0.33.0`) is verbatim upstream: there is no published-grammar failure
//! fixed here, so every case below must parse cleanly. The controls pin the
//! facts the Quint adapter reads, so a node-shape regression shows up as a
//! changed fact and not only as a new error. `first_error_pos` cannot see
//! hidden MISSING recovery nodes, so each case also asserts a healthy raw
//! tree (`has_error() == false`, no `MISSING`/`ERROR` in the s-expression).

use std::sync::LazyLock;

use sloplint_core::facts::{AmbientKind, ImportKind, MutBinding, Visibility};
use sloplint_core::lang::Lang;
use sloplint_core::role::CodeRole;
use sloplint_syntax::{Analysis, CustomRules, FileInput, Parsers, analyze};

static NO_CUSTOM: LazyLock<CustomRules> =
    LazyLock::new(|| CustomRules::compile(&[]).expect("empty custom rules compile"));

fn run(source: &str) -> Analysis<'_> {
    let input = FileInput {
        lang: Lang::Quint,
        path: "gap.qnt",
        source,
        role: CodeRole::Library,
    };
    analyze(&mut Parsers::new(), &input, &NO_CUSTOM)
}

fn assert_raw_clean(source: &str) {
    let language: tree_sitter::Language = tree_sitter_quint::LANGUAGE.into();
    let mut parser = tree_sitter::Parser::new();
    parser
        .set_language(&language)
        .expect("quint language loads");
    let tree = parser.parse(source, None).expect("parser returns a tree");
    let root = tree.root_node();
    let sexp = root.to_sexp();
    assert!(
        !root.has_error() && !sexp.contains("MISSING") && !sexp.contains("ERROR"),
        "raw tree must be error-free, sexp: {sexp}"
    );
}

fn run_clean(source: &str) -> Analysis<'_> {
    assert_raw_clean(source);
    let analysis = run(source);
    assert!(
        analysis.parse_error.is_none(),
        "valid Quint must parse cleanly, first error at {:?} in:\n{source}",
        analysis.parse_error
    );
    analysis
}

#[test]
fn operator_qualifiers_and_typed_params() {
    let source = "module M {\n  pure def add(a: int, b: int): int = a + b\n  action step = all { x' = 1 }\n  temporal prop = true\n  run r = all { step }\n}\n";
    let analysis = run_clean(source);
    let names: Vec<&str> = analysis.facts.functions.iter().map(|f| f.name).collect();
    assert_eq!(names, ["add", "step", "prop", "r"]);
    let add = &analysis.facts.functions[0];
    let params: Vec<&str> = add.params.iter().map(|p| p.name).collect();
    assert_eq!(params, ["a", "b"]);
    assert_eq!(add.return_type, Some("int"));
}

#[test]
fn val_and_lambda_params() {
    let source = "module M {\n  val inc = x => x + 1\n  val apply = (f, v) => f(v)\n}\n";
    let analysis = run_clean(source);
    let mut names: Vec<&str> = analysis.facts.functions.iter().map(|f| f.name).collect();
    names.retain(|name| !name.is_empty());
    assert_eq!(names, ["inc", "apply"]);
    let closures: Vec<Vec<&str>> = analysis
        .facts
        .functions
        .iter()
        .filter(|f| f.name.is_empty())
        .map(|f| f.params.iter().map(|p| p.name).collect())
        .collect();
    assert_eq!(closures, [vec!["x"], vec!["f", "v"]]);
    let callees: Vec<&str> = analysis.facts.calls.iter().map(|c| c.callee).collect();
    assert!(
        callees.contains(&"f"),
        "lambda body call recorded: {callees:?}"
    );
}
#[test]
fn match_arms_report_wildcards() {
    let source = "module M {\n  type T = A(int) | B | C\n  pure def f(v: T): int = match v { A(x) => x | B => 0 | _ => 1 }\n}\n";
    let analysis = run_clean(source);
    assert_eq!(analysis.facts.wildcard_arms.len(), 1);
    let arm = &analysis.facts.wildcard_arms[0];
    assert!(arm.enum_like, "two constructor siblings make it enum-like");
    assert_eq!(arm.variant_count, 2);
}

#[test]
fn match_without_wildcard_stays_silent() {
    let source = "module M {\n  type T = A(int) | B\n  pure def f(v: T): int = match v { A(x) => x | B => 0 }\n}\n";
    let analysis = run_clean(source);
    assert!(analysis.facts.wildcard_arms.is_empty());
}

#[test]
fn if_and_branching_blocks_nest() {
    let source = "module M {\n  var x: int\n  action step = all { any { x' = 1, x' = 2 }, if (x > 0) x' = x + 1 else x' = 0 }\n}\n";
    let analysis = run_clean(source);
    assert!(analysis.facts.functions.iter().any(|f| f.max_depth >= 2));
}

#[test]
fn imports_exports_and_instances() {
    let source = "module Lib {\n  pure val value = 1\n  pure val other = 2\n}\nmodule Use {\n  import Lib.value\n  import Lib.*\n  export Lib.other\n}\n";
    let analysis = run_clean(source);
    let named = analysis
        .facts
        .imports
        .iter()
        .find(|import| import.kind == ImportKind::Named && !import.is_reexport)
        .expect("named import recorded");
    assert_eq!((named.module.as_ref(), named.name), ("Lib", "value"));
    assert!(
        analysis
            .facts
            .imports
            .iter()
            .any(|import| import.kind == ImportKind::Wildcard && !import.is_reexport),
        "wildcard import recorded"
    );
    assert!(
        analysis
            .facts
            .imports
            .iter()
            .any(|import| import.is_reexport && import.name == "other"),
        "re-export recorded"
    );
}

#[test]
fn record_copy_tracks_single_source() {
    let source = "module M {\n  pure def f(r: { a: int, b: int, c: int }): int = r.a + { a: r.a, b: r.b, c: r.c }.a\n}\n";
    let analysis = run_clean(source);
    assert_eq!(analysis.facts.field_copies.len(), 1);
    let copy = &analysis.facts.field_copies[0];
    assert_eq!((copy.fields, copy.source), (3, Some("r")));
}

#[test]
fn state_var_is_global_mutable_state() {
    let source =
        "module M {\n  var balance: int\n  action deposit = all { balance' = balance + 1 }\n}\n";
    let analysis = run_clean(source);
    let sites: Vec<(AmbientKind, &str, u32)> = analysis
        .facts
        .ambient
        .iter()
        .map(|site| (site.kind, site.name, site.pos.line))
        .collect();
    assert_eq!(
        sites,
        [
            (AmbientKind::GlobalMutable, "balance", 2),
            (AmbientKind::GlobalWrite, "balance", 3),
        ],
        "module var is global mutable state and its unshadowed primed assignment a global write"
    );
    assert!(
        analysis.facts.bindings.is_empty(),
        "module state is never a function-scoped binding: {:?}",
        analysis.facts.bindings
    );
}

#[test]
fn doc_comments_attach() {
    let source =
        "module M {\n  /// Adds two numbers.\n  pure def add(a: int, b: int): int = a + b\n}\n";
    let analysis = run_clean(source);
    let add = analysis
        .facts
        .functions
        .iter()
        .find(|f| f.name == "add")
        .expect("operator recorded");
    assert!(!add.doc.is_empty(), "doc comment attached");
}

#[test]
fn type_aliases_are_typedefs() {
    let source = "module M {\n  type Pair = (int, str)\n  type Hidden\n}\n";
    let analysis = run_clean(source);
    let names: Vec<&str> = analysis.facts.types.iter().map(|t| t.name).collect();
    assert_eq!(names, ["Pair", "Hidden"]);
}

#[test]
fn record_copy_requires_matching_field_names_and_direct_source() {
    let repeated = "module M {\n  pure def f(r: Rec): int = { a: r.a, b: r.a, c: r.a, d: r.a }.a\n  type Rec = { a: int, b: int, c: int, d: int }\n}\n";
    assert!(
        run_clean(repeated).facts.field_copies.is_empty(),
        "one source field repeated under four names is a transformation"
    );
    let nested = "module M {\n  pure def f(r: Rec): int = { a: r.left.a, b: r.left.b, c: r.right.c, d: r.right.d }.a\n  type Rec = { left: Rec, right: Rec }\n}\n";
    assert!(
        run_clean(nested).facts.field_copies.is_empty(),
        "record flattening reads nested members, not the record itself"
    );
    let renamed = "module M {\n  pure def f(r: Rec): int = { a: r.b, b: r.a, c: r.c }.a\n  type Rec = { a: int, b: int, c: int }\n}\n";
    assert!(
        run_clean(renamed).facts.field_copies.is_empty(),
        "a renamed field is a transformation"
    );
}

#[test]
fn nondet_bindings_declare_without_writes() {
    let source = "module M {\n  var total: int\n  action step = any {\n    { nondet v = Set(1).oneOf()\n      total' = v },\n    { nondet v = Set(2).oneOf()\n      total' = v },\n    { nondet v = Set(3).oneOf()\n      total' = v }\n  }\n}\n";
    let analysis = run_clean(source);
    let v: Vec<&MutBinding> = analysis
        .facts
        .bindings
        .iter()
        .filter(|binding| binding.name == "v")
        .collect();
    assert_eq!(v.len(), 3, "each sibling block binds its own `v`: {v:?}");
    assert!(
        v.iter().all(|binding| binding.write_lines == 0),
        "Quint `nondet` names are immutable locals: {v:?}"
    );
}

#[test]
fn nondet_shadowing_a_state_var_takes_no_primed_writes() {
    let source = "module M {\n  var total: int\n  action init = total' = 0\n  action step = {\n    nondet total = Set(1, 2).oneOf()\n    any {\n      total' = total + 1,\n      total' = total + 2\n    }\n  }\n}\n";
    let analysis = run_clean(source);
    let total: Vec<&MutBinding> = analysis
        .facts
        .bindings
        .iter()
        .filter(|binding| binding.name == "total")
        .collect();
    assert_eq!(
        total.len(),
        1,
        "only the nondet declares a local `total`: {total:?}"
    );
    assert_eq!(
        (total[0].pos.line, total[0].write_lines),
        (5, 0),
        "the nondet keeps its declaration, and primed targets that resolve to it are not writes: {total:?}"
    );
    assert!(
        analysis
            .facts
            .ambient
            .iter()
            .any(|site| site.kind == AmbientKind::GlobalWrite
                && site.name == "total"
                && site.pos.line == 3),
        "the unshadowed state assignment stays a global write"
    );
}

#[test]
fn nested_definitions_and_closures_are_private() {
    let source = "module M {\n  pure def api(x) = x + 1\n  pure def outer(x) = {\n    pure def helper(y) = y + 1\n    helper(x)\n  }\n  pure val lam = (y) => y + 1\n}\n";
    let analysis = run_clean(source);
    let visibility = |name: &str| {
        analysis
            .facts
            .functions
            .iter()
            .find(|function| function.name == name)
            .unwrap_or_else(|| panic!("function {name} recorded"))
            .visibility
    };
    assert_eq!(visibility("api"), Visibility::Exported);
    assert_eq!(visibility("outer"), Visibility::Exported);
    assert_eq!(
        visibility("helper"),
        Visibility::Private,
        "a nested definition is a local of the enclosing body"
    );
    assert_eq!(visibility("lam"), Visibility::Exported);
    let closures: Vec<Visibility> = analysis
        .facts
        .functions
        .iter()
        .filter(|function| function.name.is_empty())
        .map(|function| function.visibility)
        .collect();
    assert_eq!(
        closures,
        [Visibility::Private],
        "an anonymous closure stays private"
    );
}

#[test]
fn anonymous_instance_imports_are_wildcards() {
    let source = "module M {\n  import Bar(c = 0).*\n  import Baz(d = 1).*\n}\n";
    let analysis = run_clean(source);
    let wildcards: Vec<(&str, &str, Option<&str>)> = analysis
        .facts
        .imports
        .iter()
        .filter(|import| import.kind == ImportKind::Wildcard && !import.is_reexport)
        .map(|import| (import.module.as_ref(), import.name, import.external_root))
        .collect();
    assert_eq!(
        wildcards,
        [("Bar", "*", Some("Bar")), ("Baz", "*", Some("Baz"))],
        "a parameterized wildcard import keeps its module and external root"
    );
}

#[test]
fn call_initializes_only_named_local_values() {
    let source = "module M {\n  pure def f = {\n    val count = length([1, 2, 3])\n    count\n  }\n  pure def g = length([1, 2, 3])\n  pure def h = {\n    val total = double(length([1, 2, 3]))\n    total\n  }\n  action choose = {\n    nondet picked = Set(1, 2).oneOf()\n    picked > 0\n  }\n}\n";
    let analysis = run_clean(source);
    let calls: Vec<(&str, bool)> = analysis
        .facts
        .calls
        .iter()
        .map(|call| (call.callee, call.initializes_binding))
        .collect();
    assert_eq!(
        calls,
        [
            ("length", true),
            ("length", false),
            ("double", true),
            ("length", false),
            ("oneOf", true),
            ("Set", false),
        ],
        "only a call that is the whole value of a named local initializes a binding"
    );
}

#[test]
fn parenthesized_call_still_initializes_its_local() {
    let source = "module M {\n  pure def f = {\n    val count = (length([1, 2, 3]))\n    count\n  }\n  pure def g = {\n    val total = ((double([1, 2, 3])))\n    total\n  }\n}\n";
    let analysis = run_clean(source);
    let calls: Vec<(&str, bool)> = analysis
        .facts
        .calls
        .iter()
        .map(|call| (call.callee, call.initializes_binding))
        .collect();
    assert_eq!(
        calls,
        [("length", true), ("double", true)],
        "parentheses around the whole value keep the call as the binding initializer"
    );
}
