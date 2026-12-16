//! Odin source that the published tree-sitter-odin 1.3.0 grammar rejected.
//!
//! The vendored grammar under `vendor/tree-sitter-odin` accepts each repro
//! below. The published crate reports a parse error for each repro. The
//! controls and the invalid literals are the same against both grammars, so
//! a change in them shows up as a regression.

use std::sync::LazyLock;

use sloplint_core::lang::Lang;
use sloplint_core::role::CodeRole;
use sloplint_syntax::{Analysis, CustomRules, FileInput, Parsers, analyze};

static NO_CUSTOM: LazyLock<CustomRules> =
    LazyLock::new(|| CustomRules::compile(&[]).expect("empty custom rules compile"));

fn run(source: &str) -> Analysis<'_> {
    let input = FileInput {
        lang: Lang::Odin,
        path: "gap.odin",
        source,
        role: CodeRole::Library,
    };
    analyze(&mut Parsers::new(), &input, &NO_CUSTOM)
}

/// first_error_pos cannot see hidden MISSING recovery nodes, so a clean
/// `parse_error` alone could false-green; the raw tree must be healthy too.
fn assert_raw_clean(source: &str) {
    let language: tree_sitter::Language = tree_sitter_odin::LANGUAGE.into();
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&language).expect("odin language loads");
    let tree = parser.parse(source, None).expect("parser returns a tree");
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
        "valid Odin must parse cleanly, first error at {:?} in:\n{source}",
        analysis.parse_error
    );
    analysis
}

fn run_error(source: &str) {
    let analysis = run(source);
    assert!(
        analysis.parse_error.is_some(),
        "invalid Odin must still report a parse error:\n{source}"
    );
}

fn function_names<'a>(analysis: &Analysis<'a>) -> Vec<&'a str> {
    analysis.facts.functions.iter().map(|f| f.name).collect()
}

// --- `do` consequence followed by `;` before else (newport, odinfmt) ----------

#[test]
fn if_do_semicolon_else_parses() {
    let analysis = run_clean(concat!(
        "f :: proc(a: bool) {\n",
        "    if a do g(); else do h()\n",
        "}\n",
    ));
    assert_eq!(function_names(&analysis), ["f"]);
}

#[test]
fn if_do_else_if_do_chain_parses() {
    run_clean(concat!(
        "f :: proc(a, b: bool) {\n",
        "    if a do g()\n",
        "    else if b do h(); else do i()\n",
        "}\n",
    ));
}

#[test]
fn when_do_else_when_do_chain_parses() {
    run_clean(concat!(
        "current_platform_string :: proc() -> string {\n",
        "    when ODIN_OS == .Darwin do return \"darwin\"\n",
        "    else when ODIN_OS == .Linux do return \"linux\"\n",
        "    else do return \"unknown\"\n",
        "}\n",
    ));
}

#[test]
fn if_do_without_semicolon_still_parses() {
    run_clean("f :: proc(a: bool) {\n    if a do g()\n    else do h()\n}\n");
}

// --- for loop with initializer and `in` iterator (karl2d) ---------------------

#[test]
fn for_init_in_iterator_parses() {
    let analysis = run_clean(concat!(
        "walk :: proc() {\n",
        "    for it := iter_make(&c); vo, _ in iterate(&it) {\n",
        "        use(vo)\n",
        "    }\n",
        "}\n",
    ));
    assert_eq!(function_names(&analysis), ["walk"]);
}

#[test]
fn for_condition_in_expression_still_parses() {
    // `a in b` as a C-style condition must not be eaten by the iterator form.
    run_clean("f :: proc(a, b: int) {\n    for a in b {\n    }\n}\n");
}

// --- Anonymous container literal in call args (gjallarhorn) -------------------

#[test]
fn anonymous_struct_literal_in_call_parses() {
    run_clean(concat!(
        "f :: proc() {\n",
        "    push(struct { a: int }{1})\n",
        "    push(union { a: int, b: f32 }{a = 1})\n",
        "}\n",
    ));
}

// --- `#soa` collection types (speedrun, odin-wasm, sds) ------------------------

#[test]
fn soa_types_parse() {
    run_clean(concat!(
        "A :: #soa[]Particle\n",
        "B :: #soa[64]Particle\n",
        "C :: #soa^Particle\n",
    ));
}

// --- Struct member defaults (struct `x: T = v`) -------------------------------

#[test]
fn struct_member_default_parses() {
    run_clean("Cfg :: struct {\n    retries: int = 3,\n    name: string,\n}\n");
}

// --- `@(a, b = v,)` attribute list trailing comma (darwodin) -------------------

#[test]
fn attribute_list_trailing_comma_parses() {
    run_clean(concat!(
        "@(private, objc_implement, objc_class = \"X\", objc_superclass = NS.Object,)\n",
        "MacOSAppDelegate :: struct {\n    using _: NS.Object,\n}\n",
    ));
}

// --- `#partial switch` after a label (hybrid-type-aware-linting) --------------

#[test]
fn label_partial_switch_parses() {
    run_clean(concat!(
        "visit :: proc(node: ^Node) {\n",
        "    visitors: #partial switch node.kind {\n",
        "    case .Binary:\n",
        "        handle(node)\n",
        "    }\n",
        "}\n",
    ));
}

// --- `auto_cast`/`no_alias` on a defaulted parameter (newport) -----------------

#[test]
fn auto_cast_default_parameter_parses() {
    let analysis = run_clean(concat!(
        "draw :: proc(using ctx: ^Context, auto_cast vertex_count: int, auto_cast first_vertex := 0) {\n",
        "    vk.CmdDraw(command_buffer, u32(vertex_count), 1, u32(first_vertex), 0)\n",
        "}\n",
    ));
    assert_eq!(function_names(&analysis), ["draw"]);
}

// --- `#force_inline` directive leading a call operand (odin-wasm) --------------
//
// The directive-led call parses at statement level and with a plain callee.
// Known gap: `#tag` followed by a member call inside call ARGUMENTS
// (`f(#force_inline gl.g())`) and a `tag` continuing into a binary operator in
// parens/args still error — see SLOPLINT.md in the vendored grammar.

#[test]
fn force_inline_call_operand_parses() {
    run_clean(concat!(
        "attribute_location_int :: proc(program: u32, name: string) -> i32 {\n",
        "    loc := #force_inline gl.GetAttribLocation(program, name)\n",
        "    fast := i32(#force_inline get_loc(program, name))\n",
        "    return loc + fast\n",
        "}\n",
    ));
}

// --- Directive tag as an expression operand (ols `spall.trace`) -----------------

#[test]
fn directive_tag_in_binary_parses() {
    run_clean(concat!(
        "record :: proc(name: string) {\n",
        "    x := #procedure + \" expr\"\n",
        "    log.info(x)\n",
        "}\n",
    ));
}

#[test]
fn value_directives_stay_inside_their_argument() {
    for (source, arity) in [
        ("trace(#procedure + \" expr\", name)", 2),
        ("trace((#procedure + \" suffix\"))", 1),
        ("trace(#file + \"a\" + \"b\")", 1),
        ("trace(#line + 2 * #line)", 1),
        ("log.trace(#procedure + \" suffix\")", 1),
    ] {
        let input = format!("package p\nf :: proc(name: string) {{ {source} }}\n");
        let analysis = run_clean(&input);
        let calls = &analysis.facts.calls;
        assert_eq!(calls.len(), 1, "{source}");
        assert_eq!(calls[0].args.len(), arity, "{source}");
    }
}

#[test]
fn procedure_tag_binary_missing_operand_still_errors() {
    run_error(concat!(
        "f :: proc(name: string) {\n",
        "    trace(#procedure + )\n",
        "}\n",
    ));
}

// --- Typed bit_set literals --------------------------------------------------

#[test]
fn bit_set_literals_allow_an_optional_trailing_comma() {
    let analysis = run_clean(concat!(
        "package p\n",
        "Mode :: enum { A, B }\n",
        "values := bit_set[Mode]{\n",
        "    .A,\n",
        "    .B,\n",
        "}\n",
        "single := bit_set[Mode]{.A,}\n",
        "both := bit_set[Mode]{.A, .B}\n",
        "typed := bit_set[Mode; u8]{Mode.A, /* tail */}\n",
        "empty := bit_set[Mode]{}\n",
    ));
    assert!(analysis.facts.functions.is_empty());
}

#[test]
fn trailing_comma_in_bit_set_preserves_element_calls_without_phantom_functions() {
    let analysis = run_clean(concat!(
        "package p\n",
        "Mode :: enum { A, B }\n",
        "collect :: proc(first, last: proc() -> Mode) {\n",
        "    _ = bit_set[Mode; u8]{first(), last(),}\n",
        "}\n",
    ));
    assert_eq!(function_names(&analysis), ["collect"]);
    let calls = &analysis.facts.calls;
    assert_eq!(calls.len(), 2);
    assert!(calls.iter().any(|call| call.callee == "first"));
    assert!(calls.iter().any(|call| call.callee == "last"));
}

#[test]
fn bit_set_literals_reject_missing_elements() {
    run_error("package p\nMode :: enum { A, B }\nvalues := bit_set[Mode]{,}\n");
    run_error("package p\nMode :: enum { A, B }\nvalues := bit_set[Mode]{.A,, .B}\n");
    run_error("package p\nMode :: enum { A, B }\nvalues := bit_set[Mode]{.A,,}\n");
    run_error(concat!(
        "package p\n",
        "Mode :: enum { A, B }\n",
        "typed := bit_set[Mode; u8]{Mode.A, /* tail */ ,}\n",
    ));
}

#[test]
fn bit_set_type_is_one_size_of_argument() {
    let analysis = run_clean(concat!(
        "package q\n",
        "Mode :: enum { A, B }\n",
        "n :: size_of(bit_set[Mode; u8])\n",
        "a :: align_of(Mode)\n",
    ));
    let calls = &analysis.facts.calls;
    assert_eq!(calls.len(), 2);
    for callee in ["size_of", "align_of"] {
        let call = calls.iter().find(|call| call.callee == callee).unwrap();
        assert_eq!(call.args.len(), 1, "{callee}");
    }
}

#[test]
fn bit_set_type_and_literal_preserve_outer_arguments_and_following_call() {
    let analysis = run_clean(concat!(
        "package q\n",
        "Mode :: enum { A, B }\n",
        "measure :: proc($T: typeid, x: int) -> int { return int(size_of(T)) + x }\n",
        "f :: proc(x: bit_set[Mode], i: int) {}\n",
        "finish :: proc(x: int) -> int { return x }\n",
        "run :: proc() -> int {\n",
        "    x := measure(bit_set[Mode; u8], 2)\n",
        "    f(bit_set[Mode]{.A,}, 2)\n",
        "    return finish(x)\n",
        "}\n",
    ));
    let calls = &analysis.facts.calls;
    for (callee, arity) in [("measure", 2), ("f", 2), ("finish", 1)] {
        let call = calls.iter().find(|call| call.callee == callee).unwrap();
        assert_eq!(call.args.len(), arity, "{callee}");
    }
}

#[test]
fn bit_set_type_argument_requires_a_type_after_the_semicolon() {
    run_error("package q\nMode :: enum { A, B }\nn :: size_of(bit_set[Mode;])\n");
}

#[test]
fn anonymous_enum_bit_set_types_preserve_neighbouring_calls() {
    let analysis = run_clean(concat!(
        "package q\n",
        "Flags :: bit_set[enum {Read, Write}]\n",
        "Modes :: bit_set[enum {On = 0, Off = 1}; u8]\n",
        "Empty :: bit_set[enum {}; u8]\n",
        "value := bit_set[enum u8 {Read, Write}; u8]{.Read}\n",
        "items := bit_set[enum {Read, Write}]{.Read, .Write,}\n",
        "State :: struct { flags: bit_set[enum {On, Off,}] }\n",
        "measure :: proc() -> int {\n",
        "    n := size_of(bit_set[enum {Read, Write}])\n",
        "    m := size_of(bit_set[enum {On, Off}; u8])\n",
        "    return n + m\n",
        "}\n",
    ));
    assert_eq!(function_names(&analysis), ["measure"]);
    let calls: Vec<_> = analysis
        .facts
        .calls
        .iter()
        .map(|call| (call.callee, call.args.len()))
        .collect();
    assert_eq!(calls, [("size_of", 1), ("size_of", 1)]);
    run_error("package q\nFlags :: bit_set[enum {,}; u8]\n");
    run_error("package q\nvalue := bit_set[enum {Read, Write};]{.Read}\n");
    run_error("package q\nFlags :: bit_set[enum {Read, Write};]\n");
    run_error("package demo\n\nFlags :: bit_set[enum {Read, Write}\n\nmain :: proc() {}\n");
    run_error("package demo\n\nFlags :: bit_set[]\n");
}

// --- Matrix literal with keyed elements (odinfmt) ------------------------------

#[test]
fn matrix_keyed_literal_parses() {
    run_clean(concat!(
        "main :: proc() {\n",
        "    foo := #row_major matrix[4, 4]int{4 ..< 8 = 1, 1 ..< 2 = 2}\n",
        "}\n",
    ));
}

// --- `union` tag operand (`union #align(16) {..}`) ----------------------------

#[test]
fn union_declaration_tag_operand_parses() {
    run_clean("U :: union #align(16) {\n    u64,\n    f64,\n}\n");
}

// --- Bare-identifier result types (upstream d2ca8ef regresses them) ----------

#[test]
fn bare_identifier_result_types_still_parse() {
    run_clean(concat!(
        "f :: proc() -> (int, bool) {\n",
        "    return 1, true\n",
        "}\n",
        "S :: struct {\n",
        "    cb: proc(x: int) -> int,\n",
        "}\n",
    ));
}

#[test]
fn procedure_fields_require_a_type_after_variadic_dots() {
    let analysis = run_clean("package p\nf :: proc(xs: ..int) {}\n");
    assert_eq!(function_names(&analysis), ["f"]);
    let params = &analysis.facts.functions[0].params;
    assert_eq!(params.len(), 1);
    let xs = &params[0];
    assert_eq!(
        (xs.name, xs.ty, xs.is_variadic),
        ("xs", Some("..int"), true)
    );
    run_error("package p\nf :: proc(..) {}\n");
    run_error("package p\nf :: proc(x: int, ..) {}\n");
    run_error("package p\nS :: struct {\n    cb: proc() -> (int, ..),\n}\n");
}

#[test]
fn only_the_typed_variadic_parameter_is_marked_variadic() {
    let analysis = run_clean("package p\ncheck :: proc(enabled: bool, flags: ..bool) {}\n");
    assert_eq!(function_names(&analysis), ["check"]);
    let params = &analysis.facts.functions[0].params;
    assert_eq!(params.len(), 2);
    let enabled = &params[0];
    let flags = &params[1];
    assert_eq!(
        (enabled.name, enabled.ty, enabled.is_variadic),
        ("enabled", Some("bool"), false)
    );
    assert_eq!(
        (flags.name, flags.ty, flags.is_variadic),
        ("flags", Some("..bool"), true)
    );
}

#[test]
fn binding_annotation_is_not_doc_comment() {
    let analysis = run_clean(concat!(
        "package example\n",
        "// +method(ExampleClass) do_thing\n",
        "example_class_do_thing :: proc() {}\n",
    ));
    let function = &analysis.facts.functions[0];
    assert_eq!(function.name, "example_class_do_thing");
    assert!(function.doc.is_empty(), "{:?}", function.doc);
    assert_eq!(function.doc_pos, None);
}

#[test]
fn prose_above_binding_annotation_stays_doc() {
    let analysis = run_clean(concat!(
        "package example\n",
        "/* +export */\n",
        "// Runs the thing.\n",
        "// +method(Owner) run_thing\n",
        "run_thing :: proc() {}\n",
    ));
    let function = &analysis.facts.functions[0];
    assert_eq!(function.doc, ["// Runs the thing."]);
    assert_eq!(function.doc_pos.map(|pos| pos.line), Some(3));
}

#[test]
fn prose_with_plus_after_first_word_stays_doc() {
    let analysis = run_clean(concat!(
        "package example\n",
        "// one + two\n",
        "one_two :: proc() {}\n",
    ));
    let function = &analysis.facts.functions[0];
    assert_eq!(function.doc, ["// one + two"]);
}

// --- Controls: still invalid ---------------------------------------------------

#[test]
fn unclosed_block_still_errors() {
    run_error("f :: proc() {\n");
}

#[test]
fn unterminated_paren_still_errors() {
    run_error("f :: proc( {\n}\n");
}
