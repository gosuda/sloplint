//! Valid Swift that the pinned tree-sitter-swift 0.7.4 grammar rejects.
//!
//! Every repro here is valid input for `swiftc -parse` (Swift 6.4.1). The vendored
//! grammar under `vendor/tree-sitter-swift` accepts it; the published crate reported
//! a parse error for each one (proven by swapping the dependency to the registry
//! version). The control tests at the bottom pin inputs that stay errors and inputs
//! that already parsed, so the grammar cannot drift toward accepting invalid code
//! or regress existing behavior.

use std::sync::LazyLock;

use sloplint_core::facts::{AmbientKind, ArgShape, ImportKind};
use sloplint_core::lang::Lang;
use sloplint_core::role::CodeRole;
use sloplint_syntax::{Analysis, CustomRules, FileInput, Parsers, analyze};

static NO_CUSTOM: LazyLock<CustomRules> =
    LazyLock::new(|| CustomRules::compile(&[]).expect("empty custom rules compile"));

fn run<'s>(path: &'s str, source: &'s str) -> Analysis<'s> {
    let input = FileInput {
        lang: Lang::Swift,
        path,
        source,
        role: CodeRole::Library,
    };
    analyze(&mut Parsers::new(), &input, &NO_CUSTOM)
}

fn parse_raw(source: &str) -> tree_sitter::Tree {
    let mut parser = tree_sitter::Parser::new();
    parser
        .set_language(&tree_sitter_swift::LANGUAGE.into())
        .expect("swift language loads");
    parser.parse(source, None).expect("source parses to a tree")
}

fn run_clean<'s>(path: &'s str, source: &'s str) -> Analysis<'s> {
    // Raw-tree verdict first: recovery can insert MISSING nodes that are invisible to
    // cursor walks, so an `analyze`-only check would pass them as clean (false green).
    // An error-to-hidden-MISSING swap is not a fix.
    let tree = parse_raw(source);
    assert!(
        !tree.root_node().has_error(),
        "{path} must parse cleanly on the raw tree"
    );
    assert!(
        !tree.root_node().to_sexp().contains("MISSING"),
        "{path} raw tree must not hide recovery nodes"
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
fn run_error(path: &str, source: &str) {
    let analysis = run(path, source);
    assert!(!analysis.timed_out, "{path}: parse timed out:\n{source}");
    assert!(
        parse_raw(source).root_node().has_error(),
        "{path}: expected a raw recovery node:\n{source}"
    );
    assert!(
        analysis.parse_error.is_some(),
        "{path}: expected a parse error:\n{source}"
    );
}

fn function_names<'s>(analysis: &Analysis<'s>) -> Vec<&'s str> {
    analysis.facts.functions.iter().map(|f| f.name).collect()
}

fn callees<'a>(analysis: &Analysis<'a>) -> Vec<&'a str> {
    analysis.facts.calls.iter().map(|c| c.callee).collect()
}

#[test]
fn swift_operator_imports_are_named_selections() {
    let analysis = run_clean(
        "operators.swift",
        "import /* origin */ Swift\nimport func Swift.min\nimport func Swift . *\nimport func Swift . /* op */ &+\n",
    );
    let kinds: Vec<_> = analysis.facts.imports.iter().map(|i| i.kind).collect();
    assert_eq!(
        kinds,
        [
            ImportKind::Namespace,
            ImportKind::Named,
            ImportKind::Named,
            ImportKind::Named,
        ]
    );
    let names: Vec<_> = analysis
        .facts
        .imports
        .iter()
        .map(|i| (i.external_root, i.name))
        .collect();
    assert_eq!(
        names,
        [
            (Some("Swift"), "Swift"),
            (Some("Swift"), "min"),
            (Some("Swift"), "*"),
            (Some("Swift"), "&+"),
        ]
    );
}

#[test]
fn swift_operator_imports_require_a_qualified_function() {
    for source in [
        "import *",
        "import Swift.*",
        "import Swift . *",
        "import func *",
        "import struct Swift . *",
        "import func Swift.*",
        "import func Swift. *",
        "import func Swift . =",
    ] {
        run_error("invalid_import.swift", source);
    }
}

// SW-VOID: `()` as a value expression.
#[test]
fn void_unit_values_parse() {
    run_clean("void_let.swift", "let x = ()\n");
    let a = run_clean("void_ret.swift", "func f() -> () {\n  return ()\n}\n");
    assert!(
        function_names(&a).contains(&"f"),
        "function f recorded: {:?}",
        function_names(&a)
    );
    let b = run_clean(
        "void_call.swift",
        "func g(_ x: ()) {}\nfunc f() {\n  g(())\n}\n",
    );
    assert!(
        function_names(&b).contains(&"f"),
        "function f recorded: {:?}",
        function_names(&b)
    );
    assert!(
        callees(&b).contains(&"g"),
        "void call records callee g: {:?}",
        callees(&b)
    );
    run_clean(
        "void_case.swift",
        "enum E {\n  case a\n}\nfunc f(_ e: E) {\n  switch e {\n  case .a:\n    ()\n  default:\n    break\n  }\n}\n",
    );
    run_clean("void_map.swift", "let y = [1].map { _ in () }\n");
}

#[test]
fn leading_subscripts_belong_to_key_paths() {
    let analysis = run_clean(
        "key_path_subscripts.swift",
        "func apply() {\n  read(\\.[index], \\[Int].[0], \\.[id: key]!)\n}\n",
    );
    assert_eq!(callees(&analysis), ["read"]);
    run_error("member_subscript.swift", "let path = object.[index]");
}

// SW-LIFETIME: `@_lifetime` compiler attributes.
#[test]
fn lifetime_attributes_parse() {
    let a = run_clean(
        "life_borrow.swift",
        "struct S {\n  @_lifetime(borrow self)\n  func f() {}\n}\n",
    );
    assert!(
        function_names(&a).contains(&"f"),
        "function f recorded: {:?}",
        function_names(&a)
    );
    run_clean(
        "life_copy.swift",
        "struct S {\n  @_lifetime(self: copy self)\n  func f() {}\n}\n",
    );
    run_clean(
        "life_dep.swift",
        "struct S {\n  @_lifetime(dependent: borrow source)\n  func f(_ source: Int) {}\n}\n",
    );
}

// SW-OWN: legacy `__consuming`/`__owned`/`__shared` ownership modifiers.
#[test]
fn legacy_ownership_modifiers_parse() {
    run_clean(
        "own_consuming.swift",
        "struct S {\n  __consuming func f() {}\n}\n",
    );
    run_clean(
        "own_owned.swift",
        "struct S {\n  func f(_ x: __owned some Collection<Int>) {}\n}\n",
    );
    run_clean(
        "own_shared.swift",
        "struct S {\n  init(_ r: __shared S) {}\n}\n",
    );
}

// SW-RUNTIME: `_runtime(...)` inside a compound `#if` condition.
#[test]
fn runtime_condition_parses() {
    run_clean(
        "runtime.swift",
        "#if (compiler(<6.1) && !os(WASI)) || (compiler(>=6.1) && _runtime(_multithreaded))\nlet x = 1\n#endif\n",
    );
}

#[test]
fn compilation_conditions_preserve_members_and_require_one_identifier() {
    let source = "struct S {\n#if !hasFeature(Embedded) && _pointerBitWidth(_64)\n  func inspect() {}\n#endif\n}\n";
    let analysis = run_clean("conditions.swift", source);
    assert_eq!(function_names(&analysis), ["inspect"]);
    let atomics = run_clean(
        "atomics.swift",
        "#if (_pointerBitWidth(_32) && _hasAtomicBitWidth(_64)) || _pointerBitWidth(_64)\nfunc f() {}\n#endif",
    );
    assert_eq!(function_names(&atomics), ["f"]);
    assert!(atomics.facts.calls.is_empty());
    for condition in [
        "hasFeature(Embedded",
        "_pointerBitWidth(_32",
        "hasFeature(Embedded) &&",
        "customCheck(Foo)",
        "objectFormat()",
        "objectFormat(123)",
        "objectFormat(MachO",
        "_runtime()",
        "_runtime(123)",
        "_runtime(_multithreaded",
        "hasFeature(123)",
        "_pointerBitWidth()",
        "hasFeature()",
        "_pointerBitWidth(64)",
        "_hasAtomicBitWidth()",
        "_hasAtomicBitWidth(64)",
        "_hasAtomicBitWidth(_64",
    ] {
        run_error(
            "broken.swift",
            &format!("struct S {{\n#if {condition}\n  func inspect() {{}}\n#endif\n}}\n"),
        );
    }
}

#[test]
fn object_format_conditions_keep_ordinary_identifiers_in_scope() {
    let analysis = run_clean(
        "format.swift",
        concat!(
            "#if objectFormat(MachO)\nfunc native() {}\n#endif\n",
            "#if compiler(>=6.3) && !objectFormat(Wasm)\nfunc other() {}\n#endif\n",
            "let hasFeature = 1\nlet _pointerBitWidth = 64\n",
            "func check(_ hasFeature: Int, _pointerBitWidth: Int) -> Int {\n",
            "  let objectFormat = hasFeature\n  let _runtime = _pointerBitWidth\n",
            "  return objectFormat + _runtime\n}\n",
        ),
    );
    assert_eq!(function_names(&analysis), ["native", "other", "check"]);
    assert!(analysis.facts.calls.is_empty());
}

#[test]
fn unsafe_binary_conditions_keep_their_bodies_out_of_call_facts() {
    let analysis = run_clean(
        "unsafe_conditions.swift",
        concat!(
            "func f(_ a: Int, _ b: Int) -> Bool {\n",
            "  if unsafe a == b {\n    return true\n  }\n",
            "  while unsafe a < b { break }\n",
            "  if ready(), unsafe a == b { accept() } else { reject() }\n",
            "  while unsafe a < b, more() { step() }\n",
            "  return false\n}\n",
        ),
    );
    assert_eq!(function_names(&analysis), ["f"]);
    assert_eq!(
        callees(&analysis),
        ["ready", "accept", "reject", "more", "step"]
    );

    let closure = run_clean(
        "unsafe_closure.swift",
        "func f() { if unsafe a + b { 1 } { return } }",
    );
    assert_eq!(function_names(&closure), ["f", ""]);
}

#[test]
fn unsafe_binary_conditions_include_trailing_closures_but_not_statement_bodies() {
    let check = |source: &str, kind: &str, conditions: &[(&str, &str)], bodies: &[&str]| {
        let tree = parse_raw(source);
        let root = tree.root_node();
        assert!(!root.has_error(), "{source}: {}", root.to_sexp());
        let statement = root.named_child(0).expect("if or while statement");
        assert_eq!(statement.kind(), kind, "{source}");
        assert_eq!(statement.byte_range(), 0..source.len(), "{source}");

        let mut cursor = statement.walk();
        let actual = statement
            .children_by_field_name("condition", &mut cursor)
            .map(|node| {
                let text = &source[node.byte_range()];
                let Some(operand) = text.strip_prefix("unsafe ") else {
                    return (node.kind(), text);
                };
                assert_eq!(node.kind(), "unsafe_expression", "{source}");
                let expr = node.child_by_field_name("expr").expect("unsafe operand");
                assert_eq!(&source[expr.byte_range()], operand, "{source}");
                (expr.kind(), text)
            });
        assert!(actual.eq(conditions.iter().copied()), "{source}");
        let blocks = statement
            .named_children(&mut cursor)
            .filter(|node| node.kind() == "statements")
            .map(|node| &source[node.byte_range()]);
        assert!(blocks.eq(bodies.iter().copied()), "{source}");
    };
    let equal = ("equality_expression", "unsafe a == b");
    let less = ("comparison_expression", "unsafe a < b");
    check(
        "if unsafe a == b { return true }",
        "if_statement",
        &[equal],
        &["return true"],
    );
    check(
        "while unsafe a < b { break }",
        "while_statement",
        &[less],
        &["break"],
    );
    check(
        "if ready(), unsafe a == b { accept() } else { reject() }",
        "if_statement",
        &[("call_expression", "ready()"), equal],
        &["accept()", "reject()"],
    );
    check(
        "while unsafe a < b, more() { step() }",
        "while_statement",
        &[less, ("call_expression", "more()")],
        &["step()"],
    );
    check(
        "if unsafe a + b { 1 } { return }",
        "if_statement",
        &[("call_expression", "unsafe a + b { 1 }")],
        &["return"],
    );
}

#[test]
fn unsafe_binary_conditions_require_a_right_operand_and_a_body() {
    for source in [
        "func f() { if unsafe a == { return true } }",
        "func f() { while unsafe a < { break } }",
        "func f() { if unsafe a == b }",
        "func f() { while unsafe a < b }",
    ] {
        run_error("unsafe_incomplete.swift", source);
    }
}

// SW-ASSOCWHERE: `where` on typealiases, multi-bound associatedtypes, multiline
// dotted equality constraints.
#[test]
fn associatedtype_requirements_parse() {
    run_clean(
        "assoc_where.swift",
        "public typealias RangeType<Bound> = Range<Bound> where Bound: Strideable, Bound.Stride: SignedInteger\n",
    );
    run_clean(
        "assoc_multi.swift",
        "protocol P {\n  associatedtype I: Equatable, Comparable, Hashable\n}\n",
    );
    run_clean(
        "where_multi.swift",
        "protocol P {\n  associatedtype A: Sendable\n  associatedtype B: Sendable\n  where\n    A.C == B,\n    A.D == B\n}\n",
    );
}

// SW-ATTRCLASS: attributes wrapped around `#if` blocks.
#[test]
fn attributes_around_directives_parse() {
    run_clean(
        "attr_if.swift",
        "#if !DEBUG\n@exclusivity(unchecked)\n#endif\n@usableFromInline var _capacity: Int = 0\n",
    );
    let a = run_clean(
        "attr_wrap.swift",
        "@available(macOS 10.15, *)\n#if compiler(>=6.2)\n@available(*, deprecated)\n#endif\n@inlinable\nfunc f() {}\n",
    );
    assert!(
        function_names(&a).contains(&"f"),
        "function f recorded: {:?}",
        function_names(&a)
    );
}

#[test]
fn local_protocol_requirements_are_not_function_bodies() {
    let analysis = run_clean(
        "local.swift",
        "func outer() {\n  protocol Client {\n    func request(\n      // 1. server name\n      host: String,\n      // 2. request timeout\n      timeout: Int\n    )\n  }\n  flush()\n}\n",
    );
    assert_eq!(function_names(&analysis), ["outer"]);
    assert!(
        analysis
            .facts
            .calls
            .iter()
            .any(|call| call.callee == "flush")
    );
    run_error("broken.swift", "func outer() { protocol { func send() } }");
}

// SW-ATTRCLASS: `nonisolated(unsafe)` in function bodies.
#[test]
fn local_nonisolated_parses() {
    let a = run_clean(
        "noniso_local.swift",
        "func testF() {\n  nonisolated(unsafe) var x = 1\n  print(x)\n}\n",
    );
    assert!(
        function_names(&a).contains(&"testF"),
        "function testF recorded: {:?}",
        function_names(&a)
    );
}

#[test]
fn case_pattern_ranges_distinguish_implicit_members_from_parenthesized_bounds() {
    let paren = run_clean(
        "range_paren.swift",
        "func f(_ n: Int) {\n  switch n {\n  case (1 + 2)...10:\n    break\n  default:\n    break\n  }\n}\n",
    );
    assert_eq!(function_names(&paren), ["f"]);
    assert!(paren.facts.calls.is_empty());
    let bounded = run_clean(
        "range_callback.swift",
        "func inspect(_ n: Int) {\n  switch n {\n  case (lower() + 1)..<upper(): take(n)\n  case (upper() + 1)...: later(n)\n  default: skip(n)\n  }\n}\n",
    );
    assert_eq!(
        callees(&bounded),
        ["lower", "upper", "take", "upper", "later", "skip"]
    );
    let nested = run_clean(
        "range_nested.swift",
        "func f(_ n: Int) {\n  switch n {\n  case ((n + 1))...10:\n    hit()\n  default:\n    miss()\n  }\n}\n",
    );
    assert_eq!(function_names(&nested), ["f"]);
    assert_eq!(callees(&nested), ["hit", "miss"]);
    let paren_binding = run_clean(
        "case_let_paren.swift",
        "func f(_ n: Int) {\n  switch n {\n  case (let x): take(x)\n  default:\n    break\n  }\n}\n",
    );
    assert_eq!(function_names(&paren_binding), ["f"]);
    assert_eq!(callees(&paren_binding), ["take"]);
    for bound in ["(let x)...10", "(var x)..<10", "(_)...10", "(let x)..."] {
        run_error(
            "pattern_bound.swift",
            &format!("switch n {{ case {bound}: break; default: break }}\n"),
        );
    }
    run_error(
        "range_missing.swift",
        "switch n { case (1 + 2)...10 where: break }\n",
    );
    let analysis = run_clean(
        "range_dotmin.swift",
        "func f(_ n: Int) {\n  switch n {\n  case .min..<0:\n    insideRange(n)\n  default:\n    outsideRange(n)\n  }\n}\n",
    );
    assert_eq!(function_names(&analysis), ["f"]);
    assert_eq!(callees(&analysis), ["insideRange", "outsideRange"]);
}

#[test]
fn function_metatypes_leave_prefix_expressions_intact() {
    let source = concat!(
        "let closure = ((Int) -> String).self\n",
        "let callback = (@convention(c) (Int32) -> Int32).self\n",
        "func bits(_ x: Int) -> Int { return (~x).leadingZeroBitCount }\n",
        "func mask(_ x: Int, _ y: Int) -> Int { return ((~x) & y) | ((~y &+ 1) & 63) }\n",
        "func checked<T: ~Copyable>(_ x: borrowing T) {}\n",
    );
    let analysis = run_clean("metatypes.swift", source);
    assert_eq!(function_names(&analysis), ["bits", "mask", "checked"]);
    assert!(analysis.facts.calls.is_empty());
    let tree = parse_raw(source);
    let root = tree.root_node();
    for (start, tilde) in source.match_indices("~x").chain(source.match_indices("~y")) {
        let node = root
            .named_descendant_for_byte_range(start, start + tilde.len())
            .expect("complete unary expression");
        assert_eq!(node.kind(), "prefix_expression", "{tilde} at {start}");
    }
    for part in ["(Int) -> String", "(Int32) -> Int32"] {
        let start = source.find(part).expect("present in source");
        let node = root
            .named_descendant_for_byte_range(start, start + part.len())
            .expect("expression node");
        assert_eq!(node.kind(), "function_type", "{part}");
    }
}

#[test]
fn sending_results_on_declarations_and_function_types() {
    let analysis = run_clean(
        "sending.swift",
        concat!(
            "func f() async throws -> sending Int { return 1 }\n",
            "func apply(_ body: () async throws -> sending Int) {}\n",
            "typealias Factory<T> = () -> sending T?\n",
            "typealias Nested = () -> sending () -> sending Int\n",
            "func sending(_ sending: Int) -> Int { sending }\n",
        ),
    );
    assert_eq!(function_names(&analysis), ["f", "apply", "sending"]);
    assert_eq!(
        analysis.facts.functions[1].params[0].ty,
        Some("() async throws -> sending Int")
    );
    for source in [
        "func f(_ body: () -> sending sending Int) {}\n",
        "typealias F = () -> sending sending\nInt\n",
        "func f(_ body: () -> inout Int) {}\n",
    ] {
        run_error("bad_result.swift", source);
    }
}

#[test]
fn blank_label_callback_parameters_parse() {
    let returned = run_clean(
        "returned.swift",
        "func completion() -> (_: String, _: Int?) -> Void { return { _, _ in } }\nfunc afterReturned() {}\n",
    );
    assert_eq!(
        function_names(&returned),
        ["completion", "", "afterReturned"]
    );

    let property = run_clean(
        "property.swift",
        "struct Printer { let add: (_: String, _: Int) -> Void }\nfunc afterProperty() {}\n",
    );
    assert_eq!(function_names(&property), ["afterProperty"]);

    let param = run_clean(
        "param.swift",
        "func invoke(_ completion: ((_: String?, _: Error?) -> Void)?) { completion?(nil, nil) }\n",
    );
    assert_eq!(function_names(&param), ["invoke"]);

    run_clean(
        "named.swift",
        "struct Printer { let add: (_ label: String, _ count: Int) -> Void }\n",
    );
    run_clean(
        "bare.swift",
        "struct Printer { let add: (String, Int) -> Void }\n",
    );
}

#[test]
fn attributed_callback_parameters_parse() {
    let mixed = run_clean(
        "mixedAttrib.swift",
        "func task(@_inheritActorContext @_implicitSelfCapture _ body: sending @escaping @Sendable () async -> Void) {}\n",
    );
    assert_eq!(function_names(&mixed), ["task"]);

    let convention = run_clean(
        "convention.swift",
        "func convert(_ f: @convention(c) (Int32) -> Int32) {}\n",
    );
    assert_eq!(function_names(&convention), ["convert"]);
}

#[test]
fn contextual_keyword_names_final_and_weak_parse() {
    let final_name = run_clean(
        "finalName.swift",
        "func choose(_ n: Int) -> Int { var final: Int; final = n; return final }\n",
    );
    assert_eq!(function_names(&final_name), ["choose"]);

    let weak_call = run_clean(
        "weakCall.swift",
        concat!(
            "func apply(_ f: () -> Int) -> Int { return f() }\n",
            "func call(_ weak: Int) -> Int { apply { weak + 1 } }\n",
        ),
    );
    assert_eq!(function_names(&weak_call), ["apply", "call", ""]);
    assert_eq!(callees(&weak_call), ["f", "apply"]);
}

#[test]
fn blank_label_callback_negatives_still_error() {
    for (path, source) in [
        (
            "negativeArrow.swift",
            "typealias Invalid = (_: String, _: Int) ->\n",
        ),
        (
            "negativeLabel.swift",
            "typealias Invalid = (_: , Int) -> Void\n",
        ),
        (
            "negativePair.swift",
            "typealias Invalid = (_ name: String, _ count: ) -> Void\n",
        ),
        (
            "negativeType.swift",
            "typealias Invalid = (_: String, _: ) -> Void\n",
        ),
    ] {
        run_error(path, source);
    }
}

#[test]
fn extern_functions_can_omit_bodies_without_swallowing_definitions() {
    let analysis = run_clean(
        "extern.swift",
        concat!(
            "@_extern(c, \"f\") func f(_: UnsafeMutableRawPointer) -> Int\n",
            "@usableFromInline\n@_extern(c, \"g\")\ninternal func g(_ x: Int) -> Int\n",
            "@usableFromInline func wrapper(_ x: Int) -> Int { g(x) }\n",
            "protocol P { func requirement(_ x: Int) -> Int }\n",
        ),
    );
    assert_eq!(function_names(&analysis), ["wrapper"]);
    assert_eq!(callees(&analysis), ["g"]);
}

#[test]
fn silgen_imports_leave_only_the_following_definition_and_its_call() {
    let analysis = run_clean(
        "silgen.swift",
        concat!(
            "@_silgen_name(\"some_symbol\")\n",
            "func linked(_ x: Int) -> Int\n",
            "func g(_ x: Int) -> Int { linked(x) }",
        ),
    );
    assert_eq!(function_names(&analysis), ["g"]);
    assert_eq!(callees(&analysis), ["linked"]);
}

#[test]
fn silgen_imports_preserve_globals_computed_properties_and_initializers() {
    for (path, source) in [
        (
            "silgen_members.swift",
            concat!(
                "@_silgen_name(\"global\") var count: Int = 2\n",
                "@usableFromInline @_silgen_name(\"read\") internal func readCount(_ x: Int) -> Int\n",
                "struct Counter {\n",
                "  @usableFromInline @_silgen_name(\"prop\") internal var value: Int { readCount(count) }\n",
                "  @_silgen_name(\"create\") init(value: Int) { record(value) }\n",
                "}\n",
            ),
        ),
        (
            "silgen_raw_members.swift",
            concat!(
                "@_silgen_name(raw: \"global\") var count: Int\n",
                "@_silgen_name(raw: \"read\") @usableFromInline internal func readCount(_ x: Int) -> Int\n",
                "struct Counter {\n",
                "  @_silgen_name(raw: \"prop\") @usableFromInline internal var value: Int { readCount(count) }\n",
                "  @inlinable @_silgen_name(raw: \"create\") internal init(value: Int) { record(value) }\n",
                "}\n",
            ),
        ),
    ] {
        let analysis = run_clean(path, source);
        let ambient = &analysis.facts.ambient;
        assert_eq!(ambient.len(), 1, "{path}");
        assert_eq!(ambient[0].kind, AmbientKind::GlobalMutable, "{path}");
        assert_eq!(ambient[0].name, "count", "{path}");
        assert_eq!(function_names(&analysis), ["init"], "{path}");
        let params = &analysis.facts.functions[0].params;
        assert_eq!(params.len(), 1, "{path}");
        assert_eq!(params[0].name, "value", "{path}");
        assert_eq!(params[0].ty, Some("Int"), "{path}");
        assert_eq!(callees(&analysis), ["readCount", "record"], "{path}");
    }
}

#[test]
fn silgen_getters_with_and_without_bodies_preserve_the_following_method() {
    for (path, source) in [
        (
            "silgen_getter.swift",
            concat!(
                "struct S {\n",
                "  static var zero: Int {\n",
                "    @_silgen_name(\"test_zero\")\n",
                "    get { return 0 }\n",
                "  }\n",
                "  func inspect() { print(S.zero) }\n",
                "}\n",
            ),
        ),
        (
            "silgen_getter_reference.swift",
            concat!(
                "extension String {\n",
                "  static var path: Int {\n",
                "    @_silgen_name(\"test_path\") get\n",
                "  }\n",
                "  func inspect() { print(String.path) }\n",
                "}\n",
            ),
        ),
    ] {
        let analysis = run_clean(path, source);
        assert_eq!(function_names(&analysis), ["inspect"], "{path}");
        assert_eq!(callees(&analysis), ["print"], "{path}");
    }
}

#[test]
fn compiler_attributes_do_not_introduce_definitions_or_calls() {
    for (path, source, name) in [
        (
            "abi.swift",
            "@abi(func oldName(_ x: Int) -> Int)\nfunc newName(_ x: Int) -> Int { x }",
            "newName",
        ),
        (
            "effects.swift",
            "@_effects(notEscaping x.value**)\nfunc f(_ x: Int) {}",
            "f",
        ),
        (
            "specialize.swift",
            "@_specialize(availability: SwiftStdlib 5.9, *; where T == Int)\nfunc f<T>(_ t: T) {}",
            "f",
        ),
    ] {
        let analysis = run_clean(path, source);
        assert_eq!(function_names(&analysis), [name], "{path}");
        assert!(analysis.facts.calls.is_empty(), "{path}");
    }
}

#[test]
fn abi_signature_types_and_parameters_do_not_reclassify_the_definition() {
    let analysis = run_clean(
        "abi_signature.swift",
        concat!(
            "@abi(func oldName(_ legacy: Int) -> Test)\n",
            "public func newName(_ current: Int) -> Test { make(current) }",
        ),
    );
    assert_eq!(function_names(&analysis), ["newName"]);
    assert_eq!(callees(&analysis), ["make"]);
    let function = &analysis.facts.functions[0];
    assert!(function.exported());
    assert!(!function.in_test);
    assert_eq!(analysis.facts.role_at(2), CodeRole::Library);
    assert_eq!(function.params.len(), 1);
    assert_eq!(function.params[0].name, "current");
}

#[test]
fn ordinary_functions_still_require_bodies() {
    for source in [
        "func f(_ x: Int) -> Int\n",
        "@usableFromInline func f(_ x: Int) -> Int\n",
        "@available(*, deprecated) func f() -> Int\n",
        "@someOther(\"g\") func f(_ x: Int) -> Int\n",
        "@someOther(raw: \"g\") func f(_ x: Int) -> Int\n",
        "@_external(c, \"f\") func f(_ x: Int) -> Int\n",
        "@_extern(c, \"f\") func f() -> Int\nfunc g() -> Int\n",
        "@_silgen_name(\"some_symbol\")\nfunc linked(_ x: Int) -> Int\nfunc g(_ x: Int) -> Int\n",
        "@abi(func oldName(_ x: Int) -> Int)\nfunc newName(_ x: Int) -> Int\n",
    ] {
        run_error("missing_body.swift", source);
    }
}

// Space before an explicit semicolon.
#[test]
fn spaced_semicolons_parse() {
    run_clean(
        "semi_space.swift",
        "func f() {\n  let x = 4 ; let y = 5\n  print(x, y)\n}\n",
    );
}

// Legacy addressor accessors.
#[test]
fn addressor_accessors_parse() {
    run_clean(
        "unsafe_addr.swift",
        "struct S {\n  var p: Int = 0\n  var x: Int {\n    unsafeAddress {\n      return p\n    }\n    nonmutating unsafeMutableAddress {\n      return p\n    }\n  }\n}\n",
    );
}

#[test]
fn ownership_getters_keep_the_following_member() {
    for modifier in ["borrowing", "consuming", "mutating", "nonmutating"] {
        let source = format!(
            "struct S {{\n var value: Int {{\n  {modifier} get {{ 1 }}\n }}\n func inspect() {{}}\n}}\n"
        );
        let analysis = run_clean("getter.swift", &source);
        assert_eq!(function_names(&analysis), ["inspect"]);
        assert!(analysis.facts.calls.is_empty());
    }
    run_clean(
        "requirement.swift",
        "protocol P {\n var x: Int { borrowing get }\n var y: Int { consuming get }\n}\n",
    );
    run_clean(
        "subscript.swift",
        "struct S {\n subscript(i: Int) -> Int {\n  borrowing get { i }\n }\n}\n",
    );
    for modifier in [
        "sending",
        "borrowing consuming",
        "borrowing mutating",
        "consuming consuming",
    ] {
        run_error(
            "invalid.swift",
            &format!(
                "struct S {{\n var value: Int {{\n  {modifier} get {{ 1 }}\n }}\n func inspect() {{}}\n}}\n"
            ),
        );
    }
}

#[test]
fn swift_identifiers_operators_and_literals_do_not_create_calls() {
    for (path, source) in [
        ("await.swift", "enum E { case `await` }\nlet e: E = .await"),
        ("try.swift", "enum E { case `try` }\nlet e: E = .try"),
        ("dollar.swift", "struct S { var x$y: Int }"),
        ("enum.swift", "enum E { case a(_: Int) }"),
        ("custom.swift", "infix operator ..\nlet y = (a .. b)"),
        ("operator.swift", "infix operator <<<: AdditionPrecedence"),
        ("postfix.swift", "postfix operator ..."),
        ("nested.swift", r##"let a = #"x\#( #"y"# )"#"##),
    ] {
        let analysis = run_clean(path, source);
        assert!(analysis.facts.calls.is_empty(), "{path}");
    }
}

#[test]
fn swift_declaration_modifiers_and_macros_preserve_functions() {
    let wrapped = run_clean("macro.swift", "struct S {\n #wrap {\n func f() {}\n }\n}");
    let [closure, inner] = wrapped.facts.functions.as_slice() else {
        panic!("expected the macro's trailing closure and its inner function");
    };
    assert_eq!(
        (closure.name, closure.pos.line, closure.end_line),
        ("", 2, 4)
    );
    assert_eq!((inner.name, inner.pos.line, inner.end_line), ("f", 3, 3));

    for (path, source, name) in [
        (
            "nonsending.swift",
            "func f(_ x: nonisolated(nonsending) (Int) async -> Void) {}",
            "f",
        ),
        (
            "specialize.swift",
            "@_specialize(where T == Int)\nfunc identity<T>(_ value: T) -> T { value }",
            "identity",
        ),
    ] {
        let analysis = run_clean(path, source);
        assert_eq!(function_names(&analysis), [name], "{path}");
    }
    run_clean("rethrows.swift", "@rethrows protocol P {}");
}

#[test]
fn override_class_var_is_ambient_but_instance_var_is_not() {
    let class = run_clean(
        "classvar.swift",
        "class C { public override class var n: Int { 1 } }",
    );
    let ambient = &class.facts.ambient;
    assert_eq!(ambient.len(), 1);
    assert_eq!(ambient[0].kind, AmbientKind::GlobalMutable);
    assert_eq!(ambient[0].name, "n");
    let instance = run_clean(
        "instance.swift",
        "class C { public override var n: Int { 1 } }",
    );
    assert!(instance.facts.ambient.is_empty());
}

#[test]
fn consuming_switches_keep_their_arms_and_calls() {
    let direct = run_clean(
        "consume.swift",
        "func f(_ x: consuming Bool) { switch consume x { case true: break; case false: break } }",
    );
    assert_eq!(function_names(&direct), ["f"]);
    assert!(direct.facts.calls.is_empty());

    let branches = run_clean(
        "consume_branches.swift",
        concat!(
            "func dispatch(_ x: consuming E) { switch consume x {\n",
            "#if A\ncase .a: first()\n#else\ncase .b: second()\n#endif\n",
            "default: other()\n} }",
        ),
    );
    assert_eq!(callees(&branches), ["first", "second", "other"]);
    assert_eq!(branches.facts.wildcard_arms.len(), 1);
    assert_eq!(branches.facts.wildcard_arms[0].variant_count, 2);
}

#[test]
fn swift_directives_preserve_switch_arms_across_branches() {
    run_clean(
        "canImport.swift",
        "#if canImport(Foo, _version: 8.0.85)\nstruct A {}\n#endif",
    );
    run_clean("directive.swift", "class A {\n#warning(\"x\")\n}");
    let numbers = run_clean(
        "switch.swift",
        "func f(_ v: Int) { switch v {\n#if A\ncase 0: return\n#else\ncase 1: return\n#endif\ndefault: return\n} }",
    );
    assert_eq!(numbers.facts.wildcard_arms.len(), 1);
    let variants = run_clean(
        "switch_variants.swift",
        "func f(_ v: E) { switch v {\n#if A\ncase .a: first()\n#else\ncase .b: second()\n#endif\ndefault: other()\n} }",
    );
    assert_eq!(callees(&variants), ["first", "second", "other"]);
    let arms = &variants.facts.wildcard_arms;
    assert_eq!(arms.len(), 1);
    assert_eq!(arms[0].variant_count, 2);
    assert!(arms[0].enum_like);
}

#[test]
fn swift_directives_inside_statements_keep_both_branches_and_the_next_arm() {
    let direct = run_clean(
        "direct.swift",
        "func f() {\n#if DEBUG\nf()\n#else\ng()\n#endif\n}",
    );
    assert_eq!(callees(&direct), ["f", "g"]);

    for (path, source, expected) in [
        (
            "switch.swift",
            "func run(_ value: Int) { switch value { case 0:\n#if DEBUG\nreturn f()\n#else\nreturn g()\n#endif\ndefault: break\n}}",
            ["f", "g"],
        ),
        (
            "directive.swift",
            "func f(_ x: Int) {\n switch x { case 1:\n h()\n #if FLAG\n h()\n #endif\n default: break }\n}",
            ["h", "h"],
        ),
    ] {
        let analysis = run_clean(path, source);
        assert_eq!(callees(&analysis), expected, "{path}");
        assert_eq!(analysis.facts.wildcard_arms.len(), 1, "{path}");
    }
}

#[test]
fn closure_self_binds_a_parameter_not_a_type() {
    for (args, name, ty) in [
        ("(self: Box)", "self", Some("Box")),
        ("(_ self: Int)", "self", Some("Int")),
        ("(self)", "self", None),
        ("value", "value", None),
        ("each", "each", None),
        ("(_: Int)", "_", Some("Int")),
    ] {
        let source = format!("let action = {{ {args} in record() }}\n");
        let analysis = run_clean("action.swift", &source);
        let [closure] = analysis.facts.functions.as_slice() else {
            panic!("expected one closure for {args}");
        };
        let [param] = closure.params.as_slice() else {
            panic!("expected one parameter for {args}");
        };
        assert_eq!((param.name, param.ty), (name, ty), "{args}");
        assert_eq!(callees(&analysis), ["record"]);
    }
    for source in [
        "let f = { self in record() }",
        "let f = { value, self in record() }",
        "let f = { (with self: Int) in record() }",
        "let f = { (self: Int) record() }",
        "let f = { (self:) in record() }",
    ] {
        run_error("invalid.swift", source);
    }
    let discard = run_clean("discard.swift", "let f = { (_ = record()) }");
    assert_eq!(callees(&discard), ["record"]);
    assert!(discard.facts.functions[0].params.is_empty());
}

#[test]
fn closure_labels_leave_selectors_and_tuple_discards_intact() {
    for source in [
        "let callback = router.handle(_:source:)",
        "let target = #selector(Receiver.didTap(_:))",
        "let make = { (item: _) in item }",
        "let map = { (_ /* label */ input: Int) in input }",
    ] {
        run_clean("labels.swift", source);
    }
    let discard = run_clean("tuple.swift", "func read() { (value, _) = getBounds() }");
    assert_eq!(callees(&discard), ["getBounds"]);
}

#[test]
fn attributed_macros_are_declarations_not_initializers() {
    for source in [
        "@available(iOS 17, *)\n@MainActor\n#Preview { Text(\"hi\") }\nfunc after() {}",
        "struct S {\n@available(iOS 17, *)\n#Preview { Text(\"hi\") }\nfunc after() {}\n}",
        "func after() {\n@available(iOS 17, *)\n#Preview { Text(\"hi\") }\n}",
    ] {
        let analysis = run_clean("preview.swift", source);
        assert_eq!(callees(&analysis), ["Text"]);
        assert!(function_names(&analysis).contains(&"after"));
    }
    run_error(
        "broken.swift",
        "@available(iOS 17, *)\n#Preview { Text(\"hi\")",
    );
    run_error(
        "invalid.swift",
        "let p = @available(iOS 17, *) #Preview { Text(\"hi\") }",
    );
}

#[test]
fn swift_newline_macros_stay_separate_from_calls_and_bindings() {
    let arm = run_clean(
        "cond.swift",
        "func f(_ x: Int) {\n switch x { case 1:\n h()\n #expect(x == 1)\n default: break }\n}",
    );
    assert_eq!(callees(&arm), ["h"]);
    assert_eq!(arm.facts.wildcard_arms.len(), 1);

    let binding = run_clean(
        "macro.swift",
        "func f(_ x: Int) {\n let a = x\n #expect(a == 1)\n}",
    );
    assert_eq!(function_names(&binding), ["f"]);
    assert!(binding.facts.calls.is_empty());
}

#[test]
fn swift_block_comments_preserve_initializers_and_instance_property_scope() {
    for (path, source) in [
        ("init.swift", "struct S {\n /*a*/init(x: Int) {}\n}"),
        (
            "before.swift",
            "struct S {\n var x: Int\n /*a*/init(x: Int) {self.x = x}\n}",
        ),
    ] {
        let analysis = run_clean(path, source);
        assert_eq!(function_names(&analysis), ["init"], "{path}");
        assert_eq!(
            analysis.facts.functions[0].params[0].ty,
            Some("Int"),
            "{path}"
        );
        assert!(analysis.facts.calls.is_empty(), "{path}");
    }

    let property = run_clean(
        "range.swift",
        "struct A {\n/*v*/ private var value: Int = 1\n}",
    );
    assert!(property.facts.ambient.is_empty());
}

#[test]
fn swift_comments_and_unsafe_bindings_keep_calls_separate() {
    let comments = run_clean("comments.swift", "func f() {\n a()\n /*c*/b()\n}");
    assert_eq!(callees(&comments), ["a", "b"]);
    let binding = run_clean(
        "unsafe.swift",
        "func f(_ pointer: Int?) {\n if let x = unsafe pointer { print(x) } else { print(0) }\n}",
    );
    assert_eq!(callees(&binding), ["print", "print"]);
    assert!(matches!(
        binding.facts.calls[0].args[0].shape,
        ArgShape::Ident("x")
    ));
}

#[test]
fn labelled_trailing_closures_on_new_lines_belong_to_one_call() {
    let analysis = run_clean("trailing.swift", "f { 1 }\nmore: { 2 }");
    assert_eq!(callees(&analysis), ["f"]);
    let args = &analysis.facts.calls[0].args;
    assert_eq!(args.len(), 2);
    assert_eq!((args[0].start_line, args[1].start_line), (1, 2));
    assert!(
        args.iter()
            .all(|arg| matches!(arg.shape, ArgShape::CodeBody))
    );
}

#[test]
fn trailing_closure_labels_may_be_projected_names() {
    for source in ["f { 1 }\n$x: { 2 }", "f { 1 }\n$21abc: { 2 }"] {
        let analysis = run_clean("projected.swift", source);
        assert_eq!(callees(&analysis), ["f"]);
        assert_eq!(analysis.facts.calls[0].args.len(), 2);
    }
    for source in ["f { 1 } $1: { 2 }", "f { 1 }\n$1: { 2 }"] {
        run_error("position.swift", source);
    }
    run_clean("implicit.swift", "let second = { $1 }");
}

#[test]
fn swift_extended_syntax_still_requires_operands_and_delimiters() {
    for source in [
        "enum E { case a(_:) }",
        "enum E { case a(_: Int }",
        "func f(_ x: consuming Bool) { switch consume x { case : break } }",
        "@_silgen_name(\"some_symbol\"\nfunc linked(_ x: Int) -> Int",
        "@abi(func oldName(_ x: Int) -> )\nfunc newName(_ x: Int) -> Int { x }",
        "@_effects(notEscaping x.value**\nfunc f(_ x: Int) {}",
        "@_specialize(availability: SwiftStdlib 5.9, *; where T == Int\nfunc f<T>(_ t: T) {}",
        "infix operator <<<:",
        "class C { public override class var : Int { 1 } }",
        "func f(_ x: nonisolated(nonsending) (Int) async -> ) {}",
        "#if canImport(Foo, _version: )\nstruct A {}\n#endif",
        "func f(_ v: Int) { switch v {\n#if A\ncase : return\n#endif\ndefault: return\n} }",
        "f { 1 }\nmore: { 2",
        r##"let a = #"x\#( #"y"# )""##,
    ] {
        run_error("incomplete.swift", source);
    }
}

#[test]
fn swift_regex_delimiters_keep_operators_and_macros_separate() {
    for source in [
        "struct P {\n  private let regex = /^]: (\\d+)$/\n}\n",
        r"let expression = /#\//",
        "func f(id: String) {\n #expect(id.wholeMatch(of: /#[0-9a-f]{8}/) != nil)\n}",
        r"let escaped = /~\ /",
        "let pair = ##/a/#b/##",
        "let triple = ###/a/##b/###",
    ] {
        run_clean("regex.swift", source);
    }
}

#[test]
fn swift_comment_markers_in_strings_do_not_swallow_calls() {
    let analysis = run_clean(
        "markers.swift",
        "func f(s: String) { if s.hasPrefix(\"/*\") { while !s.hasPrefix(\"*/\") { break } } }",
    );
    assert_eq!(function_names(&analysis), ["f"]);
    assert_eq!(callees(&analysis), ["s.hasPrefix", "s.hasPrefix"]);
}

#[test]
fn swift_unclosed_bare_slash_hash_regex_still_errors() {
    run_error(
        "hash_regex_open.swift",
        "func f(id: String) {\n #expect(id ~= /#[0-9a-f]{8})\n}",
    );
    run_error("mismatched.swift", "let r = ###/a/##");
}

#[test]
fn invalid_input_still_errors() {
    run_error(
        "where_trailing.swift",
        "protocol P {\n  associatedtype B where A == B,\n}\n",
    );
    run_error("regex.swift", "let r = / leading/");
}

// Existing behavior: inputs the published grammar already accepted.
#[test]
fn existing_behavior_keeps_parsing() {
    run_clean(
        "tilde.swift",
        "func f(_ x: Int) -> Int {\n  return (~x).leadingZeroBitCount\n}\n",
    );
    run_clean("package.swift", "package func f() {}\n");
}

#[test]
fn void_values_in_collections_types_and_ternaries_parse() {
    let collections = run_clean(
        "void_collections.swift",
        "func f() {\n  use([()])\n  use([[()]])\n}\n",
    );
    assert_eq!(function_names(&collections), ["f"]);
    assert_eq!(callees(&collections), ["use", "use"]);

    let types = run_clean(
        "void_collection_types.swift",
        concat!(
            "func f(handlers: [() -> Void], values: [()]) -> [()] {\n  return values\n}\n",
            "let handlers: [() -> Void] = []\n",
            "let values: [()] = [()]\n",
        ),
    );
    assert_eq!(function_names(&types), ["f"]);

    let ternary = run_clean(
        "void_ternary.swift",
        "func f(show: Bool) {\n  use(values: show ? [()] : [])\n}\n",
    );
    assert_eq!(function_names(&ternary), ["f"]);
    assert_eq!(callees(&ternary), ["use"]);
}

#[test]
fn nonisolated_inheritance_reports_implementation_refs() {
    let a = run_clean(
        "nonisolated_struct.swift",
        "struct S: nonisolated P, Q {}\n",
    );
    let a_names: Vec<_> = a.facts.impls.iter().map(|i| i.name).collect();
    assert_eq!(a_names, ["P", "Q"]);

    let b = run_clean(
        "nonisolated_first_extension.swift",
        "extension S: nonisolated P {}\n",
    );
    let b_names: Vec<_> = b.facts.impls.iter().map(|i| i.name).collect();
    assert_eq!(b_names, ["P"]);
    assert!(b.facts.types.is_empty());

    let ordinary = run_clean(
        "ordinary_extension.swift",
        "struct S {}\nextension S: P {}\n",
    );
    assert_eq!(ordinary.facts.types.len(), 1);
    assert_eq!(
        ordinary
            .facts
            .impls
            .iter()
            .map(|item| item.name)
            .collect::<Vec<_>>(),
        ["P"]
    );

    let c = run_clean(
        "nonisolated_second_extension.swift",
        "extension S: P, nonisolated Q {}\n",
    );
    let c_names: Vec<_> = c.facts.impls.iter().map(|i| i.name).collect();
    assert_eq!(c_names, ["P", "Q"]);

    let control = run_clean(
        "nonisolated_control.swift",
        "func f() {\n  let nonisolated = 1\n  use(nonisolated)\n}\n",
    );
    assert_eq!(function_names(&control), ["f"]);
    assert_eq!(callees(&control), ["use"]);
}

#[test]
fn self_case_and_multiple_catch_patterns_preserve_handlers() {
    let switched = run_clean(
        "self_case.swift",
        concat!(
            "func dispatch(_ value: Value) {\n",
            "  switch value {\n",
            "  case .self(let syntax):\n",
            "    handle(syntax)\n",
            "  default:\n",
            "    break\n",
            "  }\n",
            "}\n",
        ),
    );
    assert_eq!(function_names(&switched), ["dispatch"]);
    assert_eq!(callees(&switched), ["handle"]);

    let caught = run_clean(
        "catch_patterns.swift",
        concat!(
            "func f() {\n",
            "  do {\n",
            "    try risky()\n",
            "  } catch let error as FooError, let error as BarError where error.isRecoverable {\n",
            "    handleRecoverable(error)\n",
            "  } catch let error as BazError where error.isBaz {\n",
            "    handleBaz(error)\n",
            "  } catch {\n",
            "    handleFallback()\n",
            "  }\n",
            "}\n",
        ),
    );
    assert_eq!(function_names(&caught), ["f"]);
    assert_eq!(
        callees(&caught),
        ["risky", "handleRecoverable", "handleBaz", "handleFallback"]
    );
    assert_eq!(caught.facts.handlers.len(), 3);
    let guarded = run_clean(
        "implicit_catch.swift",
        "func f() throws { do { try step() } catch where ready(error) { recover(error) } }\n",
    );
    assert_eq!(guarded.facts.handlers.len(), 1);
    assert_eq!(callees(&guarded), ["step", "ready", "recover"]);
    assert!(caught.facts.handlers.iter().all(|h| h.stmts.len() == 1));
}

#[test]
fn pack_expansion_member_types_in_typealiases_parse() {
    let analysis = run_clean(
        "pack_member.swift",
        concat!(
            "typealias Boxed<each T> = Box<repeat (each T).Element, Int>\n",
            "func f() { use(1) }\n",
        ),
    );
    assert!(analysis.facts.types.iter().any(|t| t.name == "Boxed"));
    assert_eq!(function_names(&analysis), ["f"]);
    assert_eq!(callees(&analysis), ["use"]);
    run_error(
        "pack_member_missing.swift",
        "typealias Boxed<each T> = Box<repeat (each T)., Int>\n",
    );
    run_clean(
        "plain_pack.swift",
        "func take<each T>(_ values: repeat (each T)?) {}\ntypealias Actions<each T> = (repeat (each T) -> ())\n",
    );
}

#[test]
fn abi_init_mutating_func_and_var_signatures_preserve_real_members() {
    let analysis = run_clean(
        "abi_members.swift",
        concat!(
            "struct S {\n",
            "  @abi(init(fastCheckElements elements: some Sequence<UInt8>))\n",
            "  init(elements: some Sequence<UInt8>) { check() }\n",
            "  @abi(mutating func old(_ count: Int))\n",
            "  mutating func rename(_ count: Int) { bump() }\n",
            "  @abi(var old: Int)\n",
            "  var renamed: Int = 0\n",
            "}\n",
        ),
    );
    assert_eq!(function_names(&analysis), ["init", "rename"]);
    assert_eq!(callees(&analysis), ["check", "bump"]);
}

#[test]
fn malformed_new_forms_still_error() {
    run_error("unclosed.swift", "struct S {\n  func f() {}\n");
    run_error(
        "catch_trailing_comma.swift",
        concat!(
            "func f() {\n",
            "  do {\n",
            "    try risky()\n",
            "  } catch let error as FooError, {\n",
            "    handle(error)\n",
            "  }\n",
            "}\n",
        ),
    );
    run_error(
        "bodyless_adjacent.swift",
        "func missing(_ x: Int) -> Int\nfunc present(_ x: Int) -> Int { helper(x) }\n",
    );
    run_error(
        "abi_property.swift",
        "struct S { @abi(var old: Int { get }) var value: Int { 1 } }",
    );
    run_error(
        "abi_untyped.swift",
        "struct S { @abi(var old) var value: Int = 0 }",
    );
    run_error(
        "nonisolated_extension.swift",
        "extension S: nonisolated {}\n",
    );
}

#[test]
fn swift_raw_delimiters_survive_interpolation_and_partial_quotes() {
    for source in [
        "let text = ##\"\"\"\ntext \"## more\n\"\"\"##\nemit(text)",
        "let text = #\"\"\"\ntext \"\"# more\n\"\"\"#\nemit(text)",
        "let text = ##\"\"\"\n\\##(value) \"## more\n\"\"\"##\nemit(text)",
    ] {
        let analysis = run_clean("quotes.swift", source);
        assert_eq!(callees(&analysis), ["emit"]);
    }
    run_error(
        "extra_hash.swift",
        "let value = #\"\"\"\ntext \"\"\"## more\n\"\"\"#",
    );
}

#[test]
fn swift_operators_preserve_postfix_and_infix_roles() {
    for expression in ["x ++ y", "x--y", "x /* gap */&+ y", "x\n  * y"] {
        let source = format!("let result = {expression}\nemit(result)");
        let analysis = run_clean("binary.swift", &source);
        assert_eq!(callees(&analysis), ["emit"], "{expression}");
    }
    for source in ["let table = [x++: 1]", "let value = x--.member"] {
        let tree = parse_raw(source);
        assert!(!tree.root_node().has_error(), "{source}");
        let expression = tree.root_node().to_sexp();
        assert!(expression.contains("(postfix_expression"), "{expression}");
        assert!(!expression.contains("(infix_expression"), "{expression}");
    }
    run_error("missing.swift", "let result = left ++ +");
}

#[test]
fn swift_specialization_targets_and_diagnostics_are_not_calls() {
    for options in [
        "target: supplied(_:), availability: macOS 50, *;",
        "availability: macOS 50, *; target: supplied(_:),",
    ] {
        let source =
            format!("@_specialize({options} where T == Int)\nfunc use<T>(_ x: T) {{ keep(x) }}");
        let analysis = run_clean("attribute.swift", &source);
        assert_eq!(function_names(&analysis), ["use"]);
        assert_eq!(callees(&analysis), ["keep"]);
    }
    let source = "#warning(\n\"older interface\"\n)\nfunc next() { keep() }";
    let analysis = run_clean("warning.swift", source);
    assert_eq!(function_names(&analysis), ["next"]);
    assert_eq!(callees(&analysis), ["keep"]);
    run_error("warning.swift", "#warning(\n\"\\(hidden())\"\n)");
    run_error(
        "target.swift",
        "@_specialize(availability: macOS 50, *; target: run(1), where T == Int)\nfunc f<T>(_ x: T) { keep() }",
    );
}

#[test]
fn swift_inline_counts_and_callback_arrays_keep_distinct_parameter_types() {
    for ty in [
        "[(count) of UInt16]",
        "[(Int) async throws -> Void]",
        "[(Int) -> ()]",
    ] {
        let source = format!("func send(_ input: {ty}) {{ ship(input) }}");
        let analysis = run_clean("buffer.swift", &source);
        assert_eq!(analysis.facts.functions[0].params[0].ty, Some(ty));
        assert_eq!(callees(&analysis), ["ship"]);
    }
    run_error("missing_element.swift", "typealias Buffer = [(count) of ]");
    run_error("missing_return.swift", "typealias Hooks = [(Int) -> ]");
}

#[test]
fn swift_condition_braces_and_range_loops_do_not_introduce_closures() {
    for statement in [
        "if unsafe ready { check() }",
        "if unsafe !context.done { check() }",
        "if unsafe a &+ 1 < b && a == 0 { check() }",
        "while unsafe items.count + 1 < limit { check() }",
        "if let item = try await source.value { check() }",
        "while let item = await source.value { check() }",
        "for item in try source.values { check() }",
        "for n in start... { check() }",
        "switch await state { case .success(): check(); default: break }",
        "switch n { case ((n / 2) + 1)..<end: check(); default: break }",
    ] {
        let source = format!("func run() async throws {{ {statement} }}");
        let analysis = run_clean("run.swift", &source);
        assert_eq!(function_names(&analysis), ["run"], "{statement}");
        assert_eq!(callees(&analysis), ["check"], "{statement}");
    }
    run_error("match.swift", "func f() { if case \"x\" { } }");
}

#[test]
fn swift_case_attributes_do_not_consume_local_declarations() {
    let analysis = run_clean(
        "switch.swift",
        concat!(
            "func run(_ x: Int) {\n var prefix = 0\n switch x {\n",
            " case 1: finish()\n prefix = 1\n @Sendable func local() { go() }\n local()\n",
            " case 2:\n#if DEBUG\n fallthrough\n#else\n warn()\n#endif\n",
            " @unknown default: stop()\n }\n}",
        ),
    );
    assert_eq!(function_names(&analysis), ["run", "local"]);
    assert_eq!(
        callees(&analysis),
        ["finish", "go", "local", "warn", "stop"]
    );
}

#[test]
fn swift_typed_macro_arguments_preserve_runtime_calls() {
    for ty in [
        "Wrapper<Int>",
        "Outer.Inner<Int>",
        "[String: [Int]]",
        "Swift::Int",
    ] {
        let source = format!("func f() {{ let value = #emit<{ty}> {{ check($0) }} }}");
        let analysis = run_clean("macro.swift", &source);
        assert_eq!(callees(&analysis), ["check"], "{ty}");
    }
    run_error("macro.swift", "let value = #emit<Wrapper<Int>> { check($0)");
}

#[test]
fn swift_module_qualification_selects_the_import_despite_local_names() {
    use sloplint_core::facts::PrimitiveKind;

    let analysis = run_clean(
        "qualified.swift",
        concat!(
            "import Foundation\nenum Foundation {}\n",
            "func run(_ flag: Swift::Bool) {\n",
            " Foundation::Thread.sleep(forTimeInterval: 1)\n",
            " Foundation.Thread.sleep(forTimeInterval: 2)\n",
            " Foundation::Thread.sleep(forTimeInterval: 0)\n}\n",
        ),
    );
    assert_eq!(
        analysis.facts.functions[0].params[0].primitive_kind,
        PrimitiveKind::Bool
    );
    let sites: Vec<_> = analysis
        .facts
        .blocking_sleeps
        .iter()
        .map(|pos| pos.line)
        .collect();
    assert_eq!(sites, [4]);
}

#[test]
fn swift_nested_case_bindings_shadow_only_in_the_loop() {
    let analysis = run_clean(
        "tuple.swift",
        concat!(
            "final class Box { var count = 0 }\nvar state = Box()\n",
            "func update(_ pairs: [(Box, Int)]) {\n",
            " for case (let state, 0) in pairs { state.count += 1 }\n",
            " state.count += 1\n}\n",
        ),
    );
    let writes: Vec<_> = analysis
        .facts
        .ambient
        .iter()
        .filter(|item| item.kind == AmbientKind::GlobalWrite)
        .map(|item| (item.name, item.pos.line))
        .collect();
    assert_eq!(writes, [("state", 5)]);
}
