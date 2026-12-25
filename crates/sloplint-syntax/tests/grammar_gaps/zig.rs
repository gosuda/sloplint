//! Zig source that the published tree-sitter-zig 1.1.2 grammar rejected.
//!
//! The vendored grammar under `vendor/tree-sitter-zig` accepts each repro
//! below. The published crate reports a parse error for each repro. The
//! controls and the invalid literals are the same against both grammars, so
//! a change in them shows up as a regression. Shapes that the 0.14 compiler
//! rejects but the master stdlib uses are accepted on purpose; SLOPLINT.md
//! documents that over-acceptance.

use std::sync::LazyLock;

use sloplint_core::lang::Lang;
use sloplint_core::role::CodeRole;
use sloplint_core::{Confidence, CustomRuleSpec, Severity};
use sloplint_syntax::{Analysis, CustomRules, FileInput, Parsers, analyze};

static NO_CUSTOM: LazyLock<CustomRules> =
    LazyLock::new(|| CustomRules::compile(&[]).expect("empty custom rules compile"));

fn run(source: &str) -> Analysis<'_> {
    let input = FileInput {
        lang: Lang::Zig,
        path: "gap.zig",
        source,
        role: CodeRole::Library,
    };
    analyze(&mut Parsers::new(), &input, &NO_CUSTOM)
}

fn parse_raw(source: &str) -> tree_sitter::Tree {
    let language: tree_sitter::Language = tree_sitter_zig::LANGUAGE.into();
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&language).expect("zig language loads");
    parser.parse(source, None).expect("parser returns a tree")
}

/// first_error_pos cannot see hidden MISSING recovery nodes, so a clean
/// `parse_error` alone could false-green; the raw tree must be healthy too.
fn assert_raw_clean(source: &str) {
    let tree = parse_raw(source);
    let root = tree.root_node();
    assert!(
        !root.has_error() && !root.to_sexp().contains("MISSING"),
        "raw tree must be error-free, sexp: {}",
        root.to_sexp()
    );
}

fn run_clean(source: &str) -> Analysis<'_> {
    assert_raw_clean(source);
    let analysis = run(source);
    assert!(
        analysis.parse_error.is_none(),
        "valid Zig must parse cleanly, first error at {:?} in:\n{source}",
        analysis.parse_error
    );
    analysis
}

fn run_error(source: &str) {
    let analysis = run(source);
    assert!(!analysis.timed_out, "Zig parse timed out:\n{source}");
    assert!(
        parse_raw(source).root_node().has_error(),
        "invalid Zig must leave an error on the raw tree:\n{source}"
    );
    assert!(
        analysis.parse_error.is_some(),
        "invalid Zig must still report a parse error:\n{source}"
    );
}

fn function_names<'a>(analysis: &Analysis<'a>) -> Vec<&'a str> {
    analysis.facts.functions.iter().map(|f| f.name).collect()
}

#[test]
fn empty_containers_leave_following_functions_analyzable() {
    let analysis = run_clean(concat!(
        "pub const App = struct {};\n",
        "pub const Feature = enum {};\n",
        "pub const Handle = opaque {};\n",
        "pub const EmptyUnion = union {};\n",
        "pub const OnlyComments = struct { // Later\n",
        "};\n",
        "pub fn make() App { return .{}; }\n",
    ));
    assert_eq!(function_names(&analysis), ["make"]);
}

#[test]
fn labeled_slice_endpoints_preserve_the_sentinel() {
    for (endpoint, kind) in [
        ("blk: { break :blk n; }", "labeled_type_expression"),
        (
            "blk: switch (n) { else => break :blk 1 }",
            "switch_expression",
        ),
        ("n", "identifier"),
    ] {
        let source =
            format!("pub fn read(a: [*:0]u8, n: usize) void {{ _ = a[0..{endpoint} :0]; }}\n");
        let analysis = run_clean(&source);
        assert_eq!(function_names(&analysis), ["read"]);
        let tree = parse_raw(&source);
        let bracket = source.find("a[").expect("slice");
        let end = source.find("];").expect("closing bracket") + 1;
        let slice = tree
            .root_node()
            .named_descendant_for_byte_range(bracket, end)
            .expect("index expression");
        let range = slice.child_by_field_name("index").expect("range");
        let right = range.child_by_field_name("right").expect("endpoint");
        assert_eq!(right.kind(), kind);
        assert_eq!(&source[right.byte_range()], endpoint);
        let sentinel = slice.child_by_field_name("sentinel").expect("sentinel");
        assert_eq!(&source[sentinel.byte_range()], "0");
    }
    run_error("fn read(a: [*:0]u8) void { _ = a[0..blk: { break :blk 1; } :0 :0]; }\n");
}

#[test]
fn incomplete_container_members_still_error() {
    run_error("const T = struct { field: };\n");
    run_error("const T = enum { , };\n");
}

// --- Bare error set as a container field (Zig 0.14 accepts) -------------------

#[test]
fn bare_error_set_container_field_parses() {
    let analysis = run_clean("const S = struct { error{foo} };\n");
    assert!(
        analysis.facts.functions.is_empty(),
        "bare error set field records no functions: {:?}",
        analysis.facts.functions
    );
}

#[test]
fn bare_error_set_field_in_a_comptime_call_parses() {
    run_clean(concat!(
        "test \"type checks\" {\n",
        "    try std.testing.expect(!comptime canParseType(struct { error{foo} }));\n",
        "}\n",
    ));
}

#[test]
fn bare_error_set_field_before_a_named_field_parses() {
    run_clean("const T = struct { error{foo, bar}, x: u8 };\n");
}

#[test]
fn typed_error_set_fields_leave_following_functions_analyzable() {
    let analysis = run_clean(concat!(
        "const T = struct { x: error{bar}, y: u8 };\n",
        "pub fn enabled(t: T) bool { return t.y != 0; }\n",
    ));
    assert_eq!(function_names(&analysis), ["enabled"]);
    run_error("const T = struct { x: error{foo bar}, y: u8 };\n");
}

// --- Struct-literal asm clobbers (master Zig accepts) -------------------------

#[test]
fn asm_struct_literal_clobbers_parse() {
    let source = concat!(
        "pub fn syscall0(number: u64) u64 {\n",
        "    return asm volatile (\"syscall\"\n",
        "        : [ret] \"={rax}\" (-> u64),\n",
        "        : [number] \"{rax}\" (number),\n",
        "        : .{ .rcx = true, .r11 = true, .memory = true });\n",
        "}\n",
    );
    let analysis = run_clean(source);
    assert_eq!(function_names(&analysis), ["syscall0"]);
}

#[test]
fn asm_triple_colon_struct_clobber_parses() {
    let analysis = run_clean(
        "pub fn flush() void {\n    asm volatile (\"flushw\" ::: .{ .memory = true });\n}\n",
    );
    assert_eq!(function_names(&analysis), ["flush"]);
}

// --- async and await as identifiers (master Zig accepts) ----------------------

#[test]
fn async_as_enum_tag_parses() {
    run_clean(
        "const UwTable = enum(u32) {\n    none,\n    sync,\n    async,\n    pub const default = UwTable.async;\n};\n",
    );
}

#[test]
fn async_and_await_as_container_field_names_parse() {
    run_clean(concat!(
        "const Io = struct {\n",
        "    async: *const fn (userdata: ?*anyopaque) void,\n",
        "    await: *const fn (userdata: ?*anyopaque) void,\n",
        "};\n",
    ));
}

#[test]
fn async_and_await_as_field_values_parse() {
    run_clean(concat!(
        "const vtable = .{\n",
        "    .async = async,\n",
        "    .await = await,\n",
        "};\n",
    ));
}

// --- bitpack containers (zig 0.18 alias for packed) ---------------------------

#[test]
fn bitpack_struct_with_backing_type_parses() {
    run_clean(concat!(
        "pub const Id = bitpack struct(u32) {\n",
        "    index: enum(u31) { unused = 0, _ },\n",
        "    alias: bool = false,\n",
        "};\n",
    ));
}

#[test]
fn bitpack_union_enum_and_opaque_parse() {
    run_clean(concat!(
        "const U = bitpack union(enum) { a: u32, b: u8 };\n",
        "const E = bitpack enum(u2) { x, y, _ };\n",
        "const O = bitpack opaque { p: *anyopaque };\n",
    ));
}

#[test]
fn bitpack_stays_usable_as_an_identifier() {
    run_clean(concat!(
        "const bitpack = 1;\n",
        "fn bitpack(x: u32) u32 { return x; }\n",
        "const z = bitpack(3);\n",
    ));
}

// --- Custom call queries follow the upstream `arguments` wrapper -------------

fn custom_call_rules(query: &str) -> CustomRules {
    CustomRules::compile(&[CustomRuleSpec {
        id: "custom/zig-call-shape".to_string(),
        language: "zig".to_string(),
        grammar: None,
        severity: Severity::Minor,
        confidence: Confidence::Medium,
        message: "call hit".to_string(),
        why: "test why".to_string(),
        fix: "test fix".to_string(),
        query: query.to_string(),
        include: Vec::new(),
        exclude: Vec::new(),
    }])
    .expect("custom call query compiles")
}

fn run_with_custom<'a>(source: &'a str, rules: &'a CustomRules) -> Analysis<'a> {
    let input = FileInput {
        lang: Lang::Zig,
        path: "call.zig",
        source,
        role: CodeRole::Library,
    };
    analyze(&mut Parsers::new(), &input, rules)
}

#[test]
fn custom_call_query_uses_the_arguments_wrapper() {
    let source = "const _ = log(\"hello\");\n";
    assert_raw_clean(source);
    let migrated_rules = custom_call_rules(
        "(call_expression function: (identifier) @callee arguments: (arguments (string) @match))",
    );
    let migrated = run_with_custom(source, &migrated_rules);
    assert_eq!(
        migrated.custom_hits.len(),
        1,
        "the documented arguments shape matches the call"
    );
    let legacy_rules =
        custom_call_rules("(call_expression function: (identifier) @callee (string) @match)");
    let legacy = run_with_custom(source, &legacy_rules);
    assert!(
        legacy.custom_hits.is_empty(),
        "the pre-rebase direct-child shape still compiles but matches nothing"
    );
}

#[test]
fn negation_preserves_the_callee_but_not_direct_initialization() {
    let source = concat!(
        "fn f(a: bool) bool { return a; }\n",
        "const y = false;\n",
        "const x = !y;\n",
        "const z = !f(y);\n",
        "const plain = f(y);\n",
        "fn inferred() !bool { return z; }\n",
        "fn explicit() error{Bad}!bool { return x; }\n",
    );
    let analysis = run_clean(source);
    let calls: Vec<_> = analysis
        .facts
        .calls
        .iter()
        .map(|call| (call.callee, call.is_simple_path, call.initializes_binding))
        .collect();
    assert_eq!(calls, [("f", true, false), ("f", true, true)]);
    let negations = custom_call_rules("(unary_expression) @match");
    assert_eq!(run_with_custom(source, &negations).custom_hits.len(), 2);
}

// --- Controls that already parsed and must keep parsing -----------------------

#[test]
fn asm_return_type_output_without_clobbers_still_parses() {
    let analysis = run_clean(concat!(
        "pub fn syscall0(number: u64) u64 {\n",
        "    return asm volatile (\"ecall\"\n",
        "        : [ret] \"={x10}\" (-> u64),\n",
        "        : [number] \"{x17}\" (number),\n",
        "    );\n",
        "}\n",
    ));
    assert_eq!(function_names(&analysis), ["syscall0"]);
}

#[test]
fn asm_underscore_output_name_still_parses() {
    run_clean(
        "pub fn read() usize {\n    return asm volatile (\"nop\"\n        : [_] \"={r3}\" (-> usize),\n    );\n}\n",
    );
}

#[test]
fn asm_multiline_template_with_string_clobber_still_parses() {
    run_clean(concat!(
        "pub fn xor() void {\n",
        "    asm volatile (\n",
        "        \\\\ xor %%ecx, %%ecx\n",
        "        \\\\ ret\n",
        "        ::: \"memory\");\n",
        "}\n",
    ));
}

// --- Invalid input that must keep failing --------------------------------------

#[test]
fn float_literal_with_a_suffix_still_errors() {
    run_error("const x = 1e1f;\n");
}

#[test]
fn other_invalid_literals_still_error() {
    run_error("const x = 1e1x;\n");
    run_error("const x = 0b102;\n");
    run_error("const x = 0o8;\n");
    run_error("const x = 1__0;\n");
    run_error("const x = 1.0e;\n");
}

#[test]
fn bare_braced_asm_clobber_with_no_field_still_errors() {
    run_error("pub fn f() void {\n    asm volatile (\"nop\"\n        :: .{ foo });\n}\n");
}
