//! Valid C that the pinned tree-sitter-c 0.24.2 grammar rejected.
//!
//! Every repro here is valid input for `gcc -fsyntax-only -std=gnu2x`
//! (checked 2026-10-20; the `#embed` case needs the named file to exist,
//! and the failure without it is a missing file, not a syntax error).
//! The vendored grammar under `vendor/tree-sitter-c` accepts each one;
//! the published crate reported a parse error for each one. The control
//! tests read facts from the parsed tree, so a node-shape regression
//! shows up as a changed fact and not only as a new error.

use std::sync::LazyLock;

use sloplint_core::facts::ArgShape;
use sloplint_core::lang::Lang;
use sloplint_core::role::CodeRole;
use sloplint_syntax::{Analysis, CustomRules, FileInput, Parsers, analyze};

static NO_CUSTOM: LazyLock<CustomRules> =
    LazyLock::new(|| CustomRules::compile(&[]).expect("empty custom rules compile"));

fn run(source: &str) -> Analysis<'_> {
    let input = FileInput {
        lang: Lang::C,
        path: "gap.c",
        source,
        role: CodeRole::Library,
    };
    analyze(&mut Parsers::new(), &input, &NO_CUSTOM)
}

/// first_error_pos cannot see hidden MISSING recovery nodes, so a clean
/// `parse_error` alone could false-green; the raw tree must be healthy too.
fn parse_clean(source: &str) -> tree_sitter::Tree {
    let language: tree_sitter::Language = tree_sitter_c::LANGUAGE.into();
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&language).expect("c language loads");
    let tree = parser.parse(source, None).expect("parser returns a tree");
    let root = tree.root_node();
    assert!(
        !root.has_error() && !root.to_sexp().contains("MISSING"),
        "raw tree must be error-free, sexp: {}",
        root.to_sexp()
    );
    tree
}

fn run_clean(source: &str) -> Analysis<'_> {
    parse_clean(source);
    let analysis = run(source);
    assert!(
        analysis.parse_error.is_none(),
        "valid C must parse cleanly, first error at {:?} in:\n{source}",
        analysis.parse_error
    );
    analysis
}

fn function_names<'a>(analysis: &Analysis<'a>) -> Vec<&'a str> {
    analysis.facts.functions.iter().map(|f| f.name).collect()
}

fn type_names<'a>(analysis: &Analysis<'a>) -> Vec<&'a str> {
    analysis.facts.types.iter().map(|t| t.name).collect()
}

#[test]
fn guarded_else_follows_the_statement_inside_a_label_or_attribute() {
    for prefix in ["done: ", "[[likely]] ", "while (x) done: ", ""] {
        let source = format!(
            "int f(int x) {{ {prefix}if (x > 2) return 1;\n#\n#if ACTIVE\nelse return 2;\n#endif\nreturn 0; }}"
        );
        let analysis = run_clean(&source);
        assert_eq!(function_names(&analysis), ["f"]);
    }
    let broken = run("int f(int x) { done: x++;\n#if ACTIVE\nelse return 2;\n#endif\nreturn 0; }");
    assert!(broken.parse_error.is_some() && !broken.timed_out);
}

#[test]
fn guarded_else_requires_a_preceding_runtime_if() {
    for arm in [
        "else { return 1; }",
        "else if(x) return 2;",
        "else return 3;",
    ] {
        for prefix in ["", "x++;", "if(x) return 0; else return 4;"] {
            let source =
                format!("int f(int x) {{ {prefix}\n#if ACTIVE\n{arm}\n#endif\nreturn 0; }}");
            let analysis = run(&source);
            assert!(
                !analysis.timed_out && analysis.parse_error.is_some(),
                "{source}"
            );
        }
        for prefix in [
            "if (x) return 1;",
            "if (x) return 1; /* note */",
            "#if A\nif(x) return 1;\n#else\nif(!x) return 3;\n#endif",
        ] {
            let source =
                format!("int f(int x) {{\n{prefix}\n#if ACTIVE\n{arm}\n#endif\nreturn 0; }}");
            let analysis = run_clean(&source);
            assert_eq!(function_names(&analysis), ["f"]);
        }
    }
    let nested = "int f(int x){if(x) return 3;\n#if ACTIVE\n#if INNER\nelse {return 1;}\n#endif\n#endif\nreturn 0;}";
    assert_eq!(function_names(&run_clean(nested)), ["f"]);
}

#[test]
fn a_guard_can_select_between_a_runtime_branch_and_a_statement() {
    for alternate in [
        "#else\nreturn c();",
        "#elif LIGHT\nreturn c();",
        "#else\nelse return c();",
    ] {
        let source = format!(
            "int a(void); int b(void); int c(void); int d(void);\nint f(int n) {{ if (n>3) return a();\n#if FAST\nelse if (n==3) return b();\n{alternate}\n#endif\nreturn d(); }}"
        );
        let analysis = run_clean(&source);
        let calls: Vec<_> = analysis
            .facts
            .calls
            .iter()
            .map(|call| call.callee)
            .collect();
        assert_eq!(calls, ["a", "b", "c", "d"], "{alternate}");
        assert_eq!(analysis.facts.functions[0].max_depth, 1);
    }
}

#[test]
fn conditional_alternatives_preserve_fallthrough_and_each_branch_call() {
    let head = "int a(void); int b(void); int c(void); int d(void);\nint f(int n) { if (n > 3) return a();\n";
    for (group, calls) in [
        (
            "#if FAST\nelse if(n==3) return b();\n#endif\n",
            &["a", "b", "d"][..],
        ),
        (
            "#if FAST\nelse if(n==3) return b();\n#endif\n#ifdef REST\nelse\n#endif\n",
            &["a", "b", "d"][..],
        ),
        (
            "#if FAST\nelse if(n==3) return b();\n#else\nelse if(n==2) return c();\n#endif\nelse ",
            &["a", "b", "c", "d"][..],
        ),
        (
            "#if FAST\nelse if(n==3) return b();\n#elif SMALL\nelse if(n==2) return c();\n#else\nelse if(n==1) return a();\n#endif\n",
            &["a", "b", "c", "a", "d"][..],
        ),
    ] {
        let source = format!("{head}{group}return d(); }}");
        let analysis = run_clean(&source);
        let found: Vec<_> = analysis
            .facts
            .calls
            .iter()
            .map(|call| call.callee)
            .collect();
        assert_eq!(found, calls, "{source}");
        assert_eq!(analysis.facts.functions[0].max_depth, 1);
    }
    let broken = format!(
        "{head}#if FAST\nelse if(n==3) return b();\n#else\nelse if() return c();\n#endif\nreturn d(); }}"
    );
    assert!(run(&broken).parse_error.is_some());
}

#[test]
fn shared_else_binds_to_the_nearest_unbraced_if() {
    for (inner, depth) in [("if (z) return 2;", 3), ("{ if (z) return 2; }", 2)] {
        let source = format!(
            "int f(int y, int z) {{ if(y>3) return 1;\n#if FAST\nelse if(y==3) {inner}\n#endif\nelse while(z) {{ return 3; }}\nreturn 0; }}"
        );
        let analysis = run_clean(&source);
        assert_eq!(analysis.facts.functions[0].max_depth, depth, "{source}");
    }
}

#[test]
fn chained_guarded_branches_are_alternatives_not_nested_conditions() {
    let source = concat!(
        "int a(void); int b(void); int c(void); int d(void); int e(void);\n",
        "int f(int n) { if (n > 3) return a();\n",
        "#if FAST\nelse if (n == 3) return b();\n#endif\n",
        "#ifdef FAST\nelse if (n == 2) return c();\n#endif\n",
        "#ifndef FAST\nelse if (n == 1) return d();\n#endif\n",
        "else return e(); }\n",
    );
    let analysis = run_clean(source);
    let calls: Vec<_> = analysis
        .facts
        .calls
        .iter()
        .map(|call| call.callee)
        .collect();
    assert_eq!(calls, ["a", "b", "c", "d", "e"]);
    assert_eq!(analysis.facts.functions[0].max_depth, 1);
    assert!(analysis.facts.redundant_elses.is_empty());
}

#[test]
fn guarded_else_if_keeps_conditions_and_the_shared_tail() {
    for guard in ["#if FAST", "#ifdef FAST", "#ifndef FAST"] {
        let source = format!(
            "int a(void); int b(void); int c(void);\n\
             int choose(int n) {{\n if (n > 1) {{ return a(); }}\n{guard}\n\
             else if (n == 1) {{ return b(); }}\n#endif\n else {{ return c(); }}\n}}\n"
        );
        let analysis = run_clean(&source);
        assert_eq!(function_names(&analysis), ["choose"]);
        let calls: Vec<_> = analysis
            .facts
            .calls
            .iter()
            .map(|call| call.callee)
            .collect();
        assert_eq!(calls, ["a", "b", "c"], "{guard}");
        let tree = parse_clean(&source);
        let offset = source.find("n == 1").expect("second predicate");
        let mut current = tree
            .root_node()
            .descendant_for_byte_range(offset, offset + 1)
            .expect("operand");
        while current.kind() != "if_statement" {
            current = current.parent().expect("predicate owner");
        }
        let test = current
            .child_by_field_name("condition")
            .expect("runtime guard");
        assert_eq!(&source[test.byte_range()], "(n == 1)");
    }
    for branch in ["else if () return 2;", "else if (x)"] {
        let source = format!(
            "int f(int x) {{ if (x) return 1;\n#if FAST\n{branch}\n#endif\nelse return 3; }}"
        );
        let analysis = run(&source);
        assert!(
            analysis.parse_error.is_some() && !analysis.timed_out,
            "{source}"
        );
    }
}

#[test]
fn complex_spellings_parse() {
    let source = concat!(
        "double complex z;\n",
        "float complex w;\n",
        "long double complex q;\n",
        "double _Complex dz;\n",
        "_Complex double zd;\n",
        "complex double cd;\n",
        "double complex f(double complex x) { return x; }\n",
    );
    let analysis = run_clean(source);
    assert_eq!(function_names(&analysis), ["f"]);
}

#[test]
fn complex_typedef_and_sizeof_parse() {
    let source = concat!(
        "typedef double complex c;\n",
        "int n = sizeof(double complex);\n",
        "int main(void) { c v = 0; return (int)v; }\n",
    );
    let analysis = run_clean(source);
    assert_eq!(function_names(&analysis), ["main"]);
    assert!(
        type_names(&analysis).contains(&"c"),
        "the `c` typedef is still recorded: {:?}",
        analysis.facts.types
    );
}

#[test]
fn thread_local_parses() {
    let source = concat!(
        "_Thread_local int x;\n",
        "static _Thread_local int y;\n",
        "extern _Thread_local int z;\n",
        "int main(void) { return x + y + z; }\n",
    );
    let analysis = run_clean(source);
    assert_eq!(function_names(&analysis), ["main"]);
}

#[test]
fn atomic_functional_form_parses() {
    let source = concat!(
        "typedef _Atomic(int) t;\n",
        "_Atomic(int) a;\n",
        "struct S { _Atomic(unsigned) u; };\n",
        "void f(_Atomic(int) *p) { *p = 1; }\n",
    );
    let analysis = run_clean(source);
    assert_eq!(function_names(&analysis), ["f"]);
    let names = type_names(&analysis);
    assert!(names.contains(&"t"), "typedef `t`: {names:?}");
    assert!(names.contains(&"S"), "struct `S`: {names:?}");
}

#[test]
fn atomic_qualifier_form_still_parses() {
    let analysis =
        run_clean("_Atomic int b;\nstatic _Atomic int c;\nint main(void) { return b + c; }\n");
    assert_eq!(function_names(&analysis), ["main"]);
}

#[test]
fn embed_as_initializer_element_parses() {
    let source = "char d[]={\n#embed \"x\" limit(5)\n};\nint main(void) { return (int)d[0]; }\n";
    let analysis = run_clean(source);
    assert_eq!(function_names(&analysis), ["main"]);
}

#[test]
fn embed_between_elements_parses() {
    let analysis = run_clean("char d[]={1,\n#embed <x>\n, 2};\n");
    assert!(
        analysis.facts.functions.is_empty(),
        "embed between elements records no functions: {:?}",
        analysis.facts.functions
    );
}

#[test]
fn embed_as_expression_operand_parses() {
    let source = concat!(
        "const int x = 1 +\n",
        "#embed \"b\"\n",
        ";\n",
        "const int y =\n",
        "#embed <c> limit(4)\n",
        "+ 2;\n",
        "int main(void) { return x + y; }\n",
    );
    let analysis = run_clean(source);
    assert_eq!(function_names(&analysis), ["main"]);
}

#[test]
fn plain_initializer_lists_still_parse() {
    let analysis = run_clean("int a[] = {1, 2, 3};\nstruct P p = {.x = 1, .y = 2};\n");
    assert!(
        analysis.facts.functions.is_empty(),
        "plain initializer lists record no functions: {:?}",
        analysis.facts.functions
    );
}

#[test]
fn has_include_in_if_parses() {
    let source = concat!(
        "#if __has_include(<endian.h>)\n",
        "#endif\n",
        "#if __has_include(\"x.h\")\n",
        "#endif\n",
        "#if defined(__has_include) && __has_include(<x.h>)\n",
        "#endif\n",
    );
    let analysis = run_clean(source);
    assert!(
        analysis.facts.functions.is_empty(),
        "has_include in if records no functions: {:?}",
        analysis.facts.functions
    );
}

#[test]
fn has_include_next_and_embed_checks_parse() {
    let source = concat!(
        "#if __has_include_next(<x.h>)\n",
        "#endif\n",
        "#if __has_embed(\"x\") == 1\n",
        "#endif\n",
    );
    run_clean(source);
}

#[test]
fn enum_with_underlying_type_parses() {
    let source = "enum : unsigned short {A=2};\nenum E : unsigned short {B=2};\n";
    let analysis = run_clean(source);
    assert!(
        type_names(&analysis).contains(&"E"),
        "named enum `E` is still a type: {:?}",
        analysis.facts.types
    );
}

#[test]
fn plain_enums_still_parse() {
    let analysis = run_clean("enum E : int {C=1};\nenum F {D};\nenum {G};\n");
    let names = type_names(&analysis);
    assert!(names.contains(&"E"), "{names:?}");
    assert!(names.contains(&"F"), "{names:?}");
}

#[test]
fn unnamed_bitfields_parse() {
    let source = concat!(
        "struct S{unsigned:0; int x;};\n",
        "struct T{int a:3, :4, b:2;};\n",
        "int main(void) { struct S s = {0}; return s.x; }\n",
    );
    let analysis = run_clean(source);
    let names = type_names(&analysis);
    assert!(names.contains(&"S"), "{names:?}");
    assert!(names.contains(&"T"), "{names:?}");
    assert_eq!(function_names(&analysis), ["main"]);
}

#[test]
fn named_bitfields_still_parse() {
    let analysis = run_clean("struct S{unsigned a:0; int x;};\n");
    assert!(
        type_names(&analysis).contains(&"S"),
        "named bitfield struct S recorded: {:?}",
        type_names(&analysis)
    );
}

#[test]
fn register_asm_initializer_parses() {
    let source = concat!(
        "long f(long n) {\n",
        "  register long a7 __asm__(\"a7\") = n;\n",
        "  return a7;\n",
        "}\n",
    );
    let analysis = run_clean(source);
    assert_eq!(function_names(&analysis), ["f"]);
}

#[test]
fn signed_spellings_parse() {
    let analysis = run_clean("typedef __signed char i8;\n__signed int x;\n__signed__ int y;\n");
    assert!(
        type_names(&analysis).contains(&"i8"),
        "signed spelling typedef i8 recorded: {:?}",
        type_names(&analysis)
    );
}

#[test]
fn a_missing_function_body_brace_still_reports_a_parse_error() {
    let analysis = run("int main(void) {\n  return 0;\n");
    assert!(
        analysis.parse_error.is_some(),
        "a missing closing brace must not parse"
    );
}

#[test]
fn a_broken_declaration_still_reports_a_parse_error() {
    let analysis = run("int x = ;\n");
    assert!(analysis.parse_error.is_some(), "`int x = ;` must not parse");
}

#[test]
fn an_unterminated_struct_still_reports_a_parse_error() {
    let analysis = run("struct S{unsigned:0;\n");
    assert!(
        analysis.parse_error.is_some(),
        "a missing struct closing must not parse"
    );
}

/// Adjacent `NAME(args)` lines must not merge into one
/// `concatenated_string`: upstream intent requires a string literal in
/// the first pair, and the call-call arm turned consecutive macro table
/// rows into phantom calls.
#[test]
fn adjacent_macro_lines_do_not_concatenate() {
    let analysis = run_clean(concat!(
        "MUNIT_TEST_DECL(first_case)\n",
        "MUNIT_TEST_DECL(second_case)\n",
        "MUNIT_TEST_DECL(third_case)\n",
    ));
    assert!(
        analysis.facts.calls.is_empty(),
        "table-macro lines record no call facts: {:?}",
        analysis.facts.calls
    );
}

/// Stringification macros still concatenate through a real literal.
#[test]
fn call_literal_concatenation_still_parses() {
    run_clean(concat!(
        "#define XSTR_(x) #x\n",
        "#define XSTR(x) XSTR_(x)\n",
        "const char *v = XSTR(1) \".\" XSTR(2);\n",
    ));
}

/// Two calls leading a literal concatenate: `STR(a) STR(b) "x"` must not
/// regress to a parse error (Devin Review, PR #25).
#[test]
fn two_calls_leading_a_literal_concatenate() {
    run_clean(concat!(
        "#define STR_(x) #x\n",
        "#define STR(x) STR_(x)\n",
        "void f(const char *s);\n",
        "void g(void) { f(STR(a) STR(b) \"\\n\"); }\n",
    ));
}

#[test]
fn literal_runs_preserve_macro_boundaries_and_call_arguments() {
    let source = concat!(
        "#define NAME \"name\"\n",
        "#define XSTR(x) #x\n",
        "#define STR_1(x) #x\n",
        "#define CAT(a,b) a##b\n",
        "const char *s = \"a\" NAME \"b\" XSTR(c) \"d\" NAME \"e\" XSTR(f) \"g\" NAME;\n",
        "const char *t = \"p\" CAT(STR_, 1)(x) \"q\";\n",
        "void print(const char *);\n",
        "void f(void) { print(\"a\" \"b\" \"c\" \"d\" \"e\" \"f\" \"g\" \"h\" \"i\"); }\n",
    );
    let tree = parse_clean(source);
    for pieces in [
        &[
            "\"a\"", "NAME", "\"b\"", "XSTR(c)", "\"d\"", "NAME", "\"e\"", "XSTR(f)", "\"g\"",
            "NAME",
        ][..],
        &["\"p\"", "CAT(STR_, 1)(x)", "\"q\""],
        &[
            "\"a\"", "\"b\"", "\"c\"", "\"d\"", "\"e\"", "\"f\"", "\"g\"", "\"h\"", "\"i\"",
        ],
    ] {
        let text = pieces.join(" ");
        let start = source.find(&text).expect("run in source");
        let run = tree
            .root_node()
            .named_descendant_for_byte_range(start, start + text.len())
            .expect("one node spans the run");
        assert_eq!(run.kind(), "concatenated_string");
        let mut cursor = run.walk();
        let actual: Vec<_> = run
            .named_children(&mut cursor)
            .map(|piece| {
                let text = &source[piece.byte_range()];
                let kind = match text {
                    "NAME" => "identifier",
                    "XSTR(c)" | "XSTR(f)" | "CAT(STR_, 1)(x)" => "call_expression",
                    _ => "string_literal",
                };
                assert_eq!(piece.kind(), kind, "{text}");
                text
            })
            .collect();
        assert_eq!(actual, pieces);
    }
    let analysis = run(source);
    assert!(analysis.parse_error.is_none() && !analysis.timed_out);
    assert_eq!(function_names(&analysis), ["f"]);
    let print = analysis
        .facts
        .calls
        .iter()
        .find(|call| call.callee == "print")
        .expect("print call");
    assert_eq!(print.args.len(), 1);
    assert_eq!(print.args[0].shape, ArgShape::Str { longest_static: 9 });
}

#[test]
fn conditional_case_bodies_count_only_labels_owned_by_each_switch() {
    let source = concat!(
        "enum Tag { Outer, Alternative, Inner, Second, Third };\n",
        "void f(enum Tag t) {\n  switch (t) {\n  case Outer:\n#ifdef A\n",
        "    switch (t) {\n    case Inner: break;\n    case Second: break;\n",
        "    case Third: break;\n    default: break;\n    }\n    break;\n",
        "#else\n  case Alternative: break;\n#endif\n  default: break;\n  }\n}\n",
    );
    let analysis = run_clean(source);
    let [inner, outer] = analysis.facts.wildcard_arms.as_slice() else {
        panic!("each switch has a default");
    };
    assert_eq!((inner.variant_count, outer.variant_count), (3, 2));
    for malformed in [
        source.replace("Alternative:", "Alternative"),
        source.replace("#endif", ""),
    ] {
        let result = run(&malformed);
        assert!(
            !result.timed_out && result.parse_error.is_some(),
            "{malformed}"
        );
    }
}

#[test]
fn call_operand_beside_signed_number_parses() {
    // `f(1)-1` and `s + sdslen(s) - 1` lexed `-1` as a signed literal when
    // merged macro_argument_list states accepted a bare number after an
    // operand. number_literal is unsigned; the `-` must survive as the
    // binary operator.
    let analysis = run_clean(concat!(
        "int f(int);\n",
        "int sdslen(char *);\n",
        "int h(void) {\n",
        "  int x = f(1) - 1;\n",
        "  int y = f(1)-1;\n",
        "  char *s;\n",
        "  char *ep = s + sdslen(s) - 1;\n",
        "  int z = f(-1);\n",
        "  int w = x - 1;\n",
        "  return f(1) + 1;\n",
        "}\n",
    ));
    assert_eq!(function_names(&analysis), ["h"]);
}

#[test]
fn storage_class_prefixed_macro_declarations_parse() {
    let source = concat!(
        "#define TABLE(kind, name) const struct kind name\n",
        "struct entry { int key; };\n",
        "static TABLE(entry, first) = { .key = 1 };\n",
        "TABLE(entry, other) = { .key = 2 };\n",
        "#define DEFINE_SLOTS(name, count) int name[count]\n",
        "static DEFINE_SLOTS(slots, 9);\n",
        "#define DECLARE(type, name) type name\n",
        "static _Thread_local DECLARE(int, delta);\n",
        "static DECLARE(int, weights)[2] = { 1, 2 }, offset;\n",
        "extern DECLARE(int, fetch)(int index);\n",
        "int consume(int value);\n",
        "int use_slots(void) { const static DECLARE(int, index) = 0; slots[index] = first.key; return consume(slots[index] + delta); }\n",
    );
    let analysis = run_clean(source);
    assert_eq!(function_names(&analysis), ["use_slots"]);
    let [call] = analysis.facts.calls.as_slice() else {
        panic!("expected just the consume call: {:?}", analysis.facts.calls);
    };
    assert_eq!(call.callee, "consume");
    for malformed in [
        "int read(void) { static DECLARE(int, amount) = ; return amount; }\n",
        concat!(
            "#define TABLE(kind, name) const struct kind name\n",
            "struct entry { int key; };\n",
            "static TABLE(entry, first) = ;\n",
        ),
        concat!(
            "#define DEFINE_SLOTS(name, count) int name[count]\n",
            "static DEFINE_SLOTS(slots, 9;\n",
        ),
        "TABLE(entry, broken) = ;\n",
        "static DECLARE(int, slots)[3 = {1};\n",
    ] {
        let result = run(malformed);
        assert!(
            !result.timed_out && result.parse_error.is_some(),
            "malformed source must not parse:\n{malformed}"
        );
    }
}

#[test]
fn packed_and_aligned_aggregate_forms_parse() {
    let analysis = run_clean(concat!(
        "#define __packed __attribute__((packed))\n",
        "#define __aligned(x) __attribute__((aligned(x)))\n",
        "struct Header { int value; } __packed;\n",
        "union Payload { int value; } __packed object;\n",
        "__packed struct Prefix { int id; };\n",
        "typedef struct { int key; } __packed Identifier;\n",
        "struct Fields { int x[4] __aligned(8); int a __aligned(4), b __aligned(8); };\n",
        "int read_id(void) { return object.value; }\n",
    ));
    assert_eq!(function_names(&analysis), ["read_id"]);
    let names = type_names(&analysis);
    for name in ["Header", "Payload", "Prefix", "Identifier", "Fields"] {
        assert!(names.contains(&name), "type `{name}` recorded: {names:?}");
    }
    assert!(
        analysis.facts.calls.is_empty(),
        "attribute names record no call facts: {:?}",
        analysis.facts.calls
    );
    let named = run_clean("int __packed = 0;\nvoid bump(void) { __packed++; }\n");
    assert!(named.facts.ambient.iter().any(|a| a.name == "__packed"));
    let pair = run_clean("struct Data { int n; } __packed, other;\n");
    let objects: Vec<_> = pair.facts.ambient.iter().map(|a| a.name).collect();
    assert_eq!(objects, ["__packed", "other"]);
    for malformed in [
        "struct S { int x[4] ordinary; };\n",
        "struct S { int x };\n",
        "struct S { int x __aligned(8; };\n",
        "int f(int x) { switch (x) { case 0: __attribute__((fallthrough); break; default: break; } return x; }\n",
    ] {
        let result = run(malformed);
        assert!(
            !result.timed_out && result.parse_error.is_some(),
            "malformed source must not parse:\n{malformed}"
        );
    }
}

#[test]
fn fallthrough_attributes_are_not_calls() {
    for attribute in ["__attribute__((fallthrough))", "[[fallthrough]]"] {
        let source = format!(
            "int f(int x) {{ switch(x) {{ case 1: x++; {attribute}; default: return x; }} }}\n"
        );
        let analysis = run_clean(&source);
        assert_eq!(function_names(&analysis), ["f"]);
        assert!(
            analysis.facts.calls.is_empty(),
            "fallthrough attribute records no call facts: {:?}",
            analysis.facts.calls
        );
    }
}

#[test]
fn sal_annotations_on_definition_are_not_calls() {
    let source = concat!(
        "#define _In_reads_bytes_(n)\n",
        "#define _Out_writes_bytes_(n)\n",
        "#define WINAPI\n",
        "typedef int WINAPI Handler(int);\n",
        "Handler handler;\n",
        "int real(int n);\n",
        "int process(_In_reads_bytes_(bound(n)) char *input, _Out_writes_bytes_(n) char *output, int n) { return real(n) + (input != 0) + (output != 0); }\n",
    );
    let analysis = run_clean(source);
    assert_eq!(function_names(&analysis), ["process"]);
    assert!(
        type_names(&analysis).contains(&"Handler"),
        "type `Handler` recorded: {:?}",
        type_names(&analysis)
    );
    let [call] = analysis.facts.calls.as_slice() else {
        panic!("expected just the real call: {:?}", analysis.facts.calls);
    };
    assert_eq!(call.callee, "real");
    let malformed = source.replace("_In_reads_bytes_(bound(n))", "_In_reads_bytes_(bound(n)");
    let result = run(&malformed);
    assert!(
        !result.timed_out && result.parse_error.is_some(),
        "malformed source must not parse:\n{malformed}"
    );
}

#[test]
fn calling_convention_identifiers_stay_ordinary_names() {
    let source = concat!(
        "struct Payload { int CALLBACK; int (*WINAPI)(int); };\n",
        "int WINAPI(int v) { return v; }\n",
        "int use(int CALLBACK) { return CALLBACK; }\n",
    );
    let ordinary = run_clean(source);
    assert_eq!(function_names(&ordinary), ["WINAPI", "use"]);
    assert_eq!(ordinary.facts.functions[1].params[0].name, "CALLBACK");
    let tree = parse_clean(source);
    for name in ["CALLBACK", "WINAPI"] {
        let start = source.find(name).expect("field name in source");
        let node = tree
            .root_node()
            .named_descendant_for_byte_range(start, start + name.len())
            .expect("one node spans the field name");
        assert_eq!(node.kind(), "field_identifier", "{name}");
    }
    let typedefs = run_clean(concat!(
        "#define WINAPI\n",
        "typedef int CALLBACK;\n",
        "typedef int (WINAPI Handler)(int);\n",
    ));
    assert_eq!(type_names(&typedefs), ["CALLBACK", "Handler"]);
}

#[test]
fn traditional_pointer_definitions_bind_the_identifier_list_in_call_order() {
    let analysis = run_clean(concat!(
        "#define EXPORTED\n",
        "typedef struct Packet Packet;\n",
        "EXPORTED Packet *attach(source, name, count, flags)\n",
        "int flags, count;\n",
        "Packet *source;\n",
        "char *name;\n",
        "{ return source; }\n",
    ));
    assert_eq!(function_names(&analysis), ["attach"]);
    let function = &analysis.facts.functions[0];
    assert_eq!(function.return_type, Some("Packet *"));
    assert_eq!(
        function
            .params
            .iter()
            .map(|p| (p.name, p.ty))
            .collect::<Vec<_>>(),
        [
            ("source", Some("Packet *")),
            ("name", Some("char *")),
            ("count", Some("int")),
            ("flags", Some("int"))
        ],
    );
    assert!(analysis.facts.calls.is_empty());
    let mixed = run_clean("int update(n, value) int n, *value; {return *value + n;}\n");
    let params = &mixed.facts.functions[0].params;
    assert_eq!((params[0].name, params[0].ty), ("n", Some("int")));
    assert_eq!((params[1].name, params[1].ty), ("value", Some("int *")));
    let bad = run(
        "#define EXPORTED\ntypedef struct Packet Packet;\nEXPORTED Packet *attach(source, name, count)\nPacket *source;\nchar *name;\nint count;\n{ return source;\n",
    );
    assert!(bad.parse_error.is_some() && !bad.timed_out);
}

#[test]
fn opaque_qualifiers_preserve_a_concrete_function_name_and_its_calls() {
    let analysis = run_clean(concat!(
        "#define ABI\n#define DECORATE(x)\n#define __maybe_unused\n",
        "int transform(int);\n",
        "static int ABI simple(int x) { return transform(x); }\n",
        "int DECORATE(cold) complex_name(int y) { return transform(y); }\n",
        "static void ignored(int *v __maybe_unused) {}\n",
        "#define SUITE(x) int test_##x(void)\n",
        "SUITE(sizeof) { return 1; }\n",
        "#define TYPE int\n#define ROUTINE run(void)\n",
        "TYPE ROUTINE { return 2; }\n",
    ));
    assert_eq!(
        function_names(&analysis),
        ["simple", "complex_name", "ignored"]
    );
    let [a, b, c] = analysis.facts.functions.as_slice() else {
        panic!("unexpanded macros cannot supply a concrete name");
    };
    assert_eq!(
        [a.params[0].name, b.params[0].name, c.params[0].name],
        ["x", "y", "v"]
    );
    assert_eq!(
        analysis
            .facts
            .calls
            .iter()
            .map(|call| call.callee)
            .collect::<Vec<_>>(),
        ["transform", "transform"]
    );
    for invalid in [
        "void (void) { }",
        "int value { return 1; }",
        "int () { return 1; }",
    ] {
        let bad = run(invalid);
        assert!(bad.parse_error.is_some() && !bad.timed_out, "{invalid}");
    }
}

#[test]
fn function_modifiers_preserve_nested_operands_without_stealing_the_name() {
    let analysis = run_clean(concat!(
        "#define TAG(v)\n#define FLAVOR(v) v\n#define LIMIT(v)\n",
        "int TAG(FLAVOR(cold)) LIMIT(1 + 2) width(int n) { return read_width(n); }\n",
        "int LIMIT((1 + 3)) height(int n) { return n; }\n",
    ));
    assert_eq!(function_names(&analysis), ["width", "height"]);
    let calls: Vec<_> = analysis
        .facts
        .calls
        .iter()
        .map(|call| call.callee)
        .collect();
    assert_eq!(calls, ["read_width"]);
}

#[test]
fn an_object_macro_before_a_parenthesized_name_is_not_the_function() {
    let analysis = run_clean(concat!(
        "void consume(int);\n",
        "#define API_MARK\nstatic void API_MARK (deliver)(int value) { consume(value); }\n",
        "#define DECLARE(slot) void generated_##slot\nDECLARE(token)(int x) { consume(x); }\n",
    ));
    assert_eq!(function_names(&analysis), ["deliver"]);
    let declared = &analysis.facts.functions[0];
    assert_eq!(declared.params[0].name, "value");
    assert!(!declared.exported());
    assert_eq!(
        analysis
            .facts
            .calls
            .iter()
            .map(|c| c.callee)
            .collect::<Vec<_>>(),
        ["consume", "consume"]
    );
    let redefined = run_clean(
        "#define API_MARK\n#undef API_MARK\n#define API_MARK(fn) void replacement_##fn\nAPI_MARK(other)(int y) { return; }\n",
    );
    assert!(function_names(&redefined).is_empty());
}

#[test]
fn modifiers_on_either_side_of_a_prototype_keep_its_internal_linkage() {
    let analysis = run_clean(concat!(
        "#define ABI\n#define LIMIT(x)\n#define TAG\n",
        "static int ABI process(int);\nint process(int x) { return x; }\n",
        "static int LIMIT(TAG) handle(int);\nint handle(int x) { return x; }\n",
        "static int check(int v) /* attribute */ LIMIT(v);\n",
        "int check(int v) { return v; }\n",
        "static int LIMIT((2 + 3)) volume(int);\nint volume(int x) { return x; }\n",
        "static int *ABI lookup(int *);\nint *lookup(int *p) { return p; }\n",
        "extern int ABI send(int);\nint send(int value) { return value; }\n",
    ));
    assert_eq!(
        function_names(&analysis),
        ["process", "handle", "check", "volume", "lookup", "send"]
    );
    let signatures = &analysis.facts.functions;
    assert!(signatures[..5].iter().all(|f| !f.exported()));
    assert!(signatures[5].exported());
    assert_eq!(signatures[1].params[0].name, "x");
}

#[test]
fn modified_prototypes_select_only_concrete_function_names() {
    let analysis = run_clean(concat!(
        "#define MARK\n#define WRAP(x) x\n#define ATTR(x) __attribute__((unused))\n",
        "static const int MARK read(int);\nconst int read(int v) { return v; }\n",
        "static inline int MARK get(int);\nint get(int v) { return v; }\n",
        "static int MARK(WRAP(deliver))(int);\nint deliver(int x) { return x; }\n",
        "static int process(int v) ATTR(v);\nint process(int v) { return v; }\n",
        "#undef WRAP\n#define WRAP(x) other\n",
        "static int MARK(WRAP(send))(int);\nint send(int x) { return x; }\n",
    ));
    assert_eq!(
        function_names(&analysis),
        ["read", "get", "deliver", "process", "send"]
    );
    let signatures = &analysis.facts.functions;
    assert!(signatures[..4].iter().all(|f| !f.exported()));
    assert!(signatures[4].exported());
}

#[test]
fn only_transparent_macros_expose_the_parenthesized_function_name() {
    let analysis = run_clean(concat!(
        "#define MARK\n#define WRAP(x) x\n",
        "static int MARK(WRAP(deliver))(int v) { return v; }\n",
        "#undef WRAP\n#define WRAP(x) actual\n",
        "static int MARK(WRAP(hidden))(int p) { return p; }\n",
    ));
    assert_eq!(function_names(&analysis), ["deliver"]);
    let head = &analysis.facts.functions[0];
    assert!(!head.exported());
    assert_eq!(head.params[0].name, "v");
}

#[test]
fn parenthesized_macro_qualifiers_require_one_name_across_all_branches() {
    let same = concat!(
        "#define MARK\nvoid consume(int);\n",
        "static void MARK(\n#if FLAG\ndeliver\n#else\ndeliver\n#endif\n)",
        "(int value){consume(value);}\n",
    );
    let analysis = run_clean(same);
    assert_eq!(function_names(&analysis), ["deliver"]);
    assert_eq!(analysis.facts.functions[0].params[0].name, "value");
    let different = same.replacen("deliver", "alternate", 1);
    let ambiguous = run_clean(&different);
    assert!(function_names(&ambiguous).is_empty());
    assert_eq!(ambiguous.facts.calls[0].callee, "consume");
    let alias = run_clean("typedef int Number; Number (count)(int n){return n;}");
    assert_eq!(function_names(&alias), ["count"]);
    let mixed =
        run_clean("#if FLAG\nstatic void run(int x)\n#else\nvoid run(int x)\n#endif\n{(void)x;}");
    assert!(!mixed.facts.functions[0].exported());
}

#[test]
fn conditional_signatures_keep_a_single_shared_body() {
    let analysis = run_clean(concat!(
        "int notify(int);\n",
        "#if FLAG\nstatic int send(int x)\n#else\nstatic int send(int x, int y)\n#endif\n",
        "{ return notify(x); }\n",
        "#if FLAG\nint *pick(int *p)\n#else\nint *pick(int *p)\n#endif\n",
        "{ return p; }\n",
    ));
    assert_eq!(function_names(&analysis), ["send", "pick"]);
    let [send, pick] = analysis.facts.functions.as_slice() else {
        panic!("one body per guarded declaration");
    };
    assert!(send.signature_forced && !send.exported());
    assert_eq!(send.params[0].name, "x");
    assert!(pick.actionable_api());
    assert_eq!(pick.params[0].name, "p");
    assert_eq!(analysis.facts.calls.len(), 1);
    assert_eq!(analysis.facts.calls[0].callee, "notify");
    assert_eq!(send.sole_call, Some(0));
}

#[test]
fn conditional_tails_keep_the_common_parameters_and_guard_the_variable_api() {
    let analysis = run_clean(concat!(
        "int load(int a,\n#if FLAG\nint b, int c)\n#else\nlong b, int c)\n#endif\n{ return a + c; }\n",
        "int check(int k\n#if FLAG\n, int slot)\n#else\n, int slot)\n#endif\n{ return k + slot; }\n",
        "#if FLAG\nlong\n#else\nint\n#endif\nreadable(int k) {return k;}\n",
        "int\n#ifdef FLAG\nfirst\n#else\nsecond\n#endif\n(int k)\n#if FLAG\n{\n#else\n{\n#endif\nreturn k;\n}\n",
    ));
    assert_eq!(
        function_names(&analysis),
        ["load", "check", "readable", "first"]
    );
    let functions = &analysis.facts.functions;
    let names = |i: usize| {
        functions[i]
            .params
            .iter()
            .map(|p| p.name)
            .collect::<Vec<_>>()
    };
    assert_eq!(names(0), ["a", "b", "c"]);
    assert_eq!(names(1), ["k", "slot"]);
    assert_eq!(names(3), ["k"]);
    assert!(functions[0].signature_forced);
    assert!(functions[1].actionable_api());
    assert!(functions[2].signature_forced);
    assert!(functions[3].signature_forced);
}

#[test]
fn guarded_prototypes_and_conditional_returns_preserve_linkage_and_types() {
    let analysis = run_clean(concat!(
        "#if FLAG\nextern\n#else\nstatic\n#endif\nint prior(int);\n",
        "int prior(int x){ return x; }\n",
        "#if FLAG\nint\n#else\nint\n#endif\nsame(int x) { return x; }\n",
        "#if FLAG\nlong\n#else\nint\n#endif\nvary(int x) { return x; }\n",
    ));
    let [prior, same, vary] = analysis.facts.functions.as_slice() else {
        panic!("the prototype must not add a body");
    };
    assert!(!prior.exported());
    assert!(same.actionable_api());
    assert_eq!(same.return_type, Some("int"));
    assert_eq!(vary.return_type, Some("long"));
    assert!(vary.signature_forced);
}

#[test]
fn alternative_parameters_can_shadow_globals_without_adding_arguments() {
    for header in [
        "int update(int a\n#ifdef FLAG\n, int value\n#endif\n)",
        "int update(int a,\n#if FLAG\nint other)\n#else\nint value)\n#endif",
        "#if FLAG\nint update(int a, int other)\n#else\nint update(int a, int value)\n#endif",
    ] {
        let source = format!("int value;\n{header}\n{{ value = 1; return a; }}\n");
        let analysis = run_clean(&source);
        let update = &analysis.facts.functions[0];
        assert!(update.signature_forced);
        assert!(update.shadow_params.contains(&"value"));
        assert!(
            analysis
                .facts
                .ambient
                .iter()
                .all(|item| item.in_function.is_none())
        );
        assert_eq!(update.params[0].name, "a");
        assert!(!update.params.iter().any(|p| p.name == "value"));
    }
}

#[test]
fn conditional_labels_and_qualified_headers_keep_their_own_bodies() {
    let source = concat!(
        "#define ABI\n#if FLAG\nstatic int ABI count(int x)\n#else\nstatic int count(int x)\n#endif\n{\n",
        "#ifdef REPEAT\nagain:\n#endif\n  x++;\n",
        "#ifdef REPEAT\n  if (x < 3) goto again;\n#endif\n  return x;\n}\n",
        "int after(void) { return count(2); }\n",
    );
    let analysis = run_clean(source);
    assert_eq!(function_names(&analysis), ["count", "after"]);
    assert_eq!(analysis.facts.functions[0].params[0].name, "x");
    assert_eq!(analysis.facts.calls[0].callee, "count");
    for bad in [
        source.replacen("#endif", "", 1),
        source.replace("return x;\n}", "return x;"),
    ] {
        let rejected = run(&bad);
        assert!(!rejected.timed_out && rejected.parse_error.is_some());
    }
}

#[test]
fn preprocessor_tests_do_not_steal_the_nearest_else() {
    let source = "int f(int x, int y) { if (x) if (y) return 2; else return 1; return 0; }\n";
    let tree = parse_clean(source);
    let pos = source.find("else").expect("else token");
    let clause = tree
        .root_node()
        .named_descendant_for_byte_range(pos, pos + 4)
        .expect("clause");
    let owner = clause.parent().expect("if");
    assert_eq!(owner.kind(), "if_statement");
    assert_eq!(owner.start_byte(), source.find("if (y)").expect("inner if"));
    let analysis = run_clean(concat!(
        "int ping(void);\nint test(int n) {\n",
        "#if FLAG\nif (n > 0)\n#else\nif (n > 1)\n#endif\n",
        "return 1; else return ping(); }\n",
        "int f(int n) { if(n) return 1;\n#if FLAG\nelse\n#endif\nreturn 0; }\n",
    ));
    assert_eq!(function_names(&analysis), ["test", "f"]);
    assert_eq!(analysis.facts.calls[0].callee, "ping");
    assert!(analysis.facts.redundant_elses.is_empty());
}

#[test]
fn typeof_operands_and_attributes_preserve_concrete_declarators() {
    let analysis = run_clean(concat!(
        "int f(int);\nstruct S { __typeof__(&f) first, second; };\n",
        "typeof_unqual(1.0) size;\n",
        "static void __attribute__((noreturn)) stop(void){for(;;){}}\n",
        "int (pick(int x)) { return x; }\n",
    ));
    assert_eq!(function_names(&analysis), ["stop", "pick"]);
    assert_eq!(analysis.facts.functions[1].params[0].name, "x");
    assert!(analysis.facts.calls.is_empty());
    for source in [
        "struct S { __typeof__(&f) first second; };",
        "static void __attribute__((noreturn)) (void) { for (;;) {} }",
        "int load(int a,\n#if FLAG\nint b)\n#else\nint c\n#endif\n{ return a; }",
        "#if FLAG\nint f(int n)\n#else\nint f(int n, int m)\n{ return n; }",
        "int test(int n) {\n#ifdef FLAG if (n)\n#else if (!n)\n#endif return 1;\nreturn 0; }",
    ] {
        let bad = run(source);
        assert!(!bad.timed_out && bad.parse_error.is_some(), "{source}");
    }
}

#[test]
fn balanced_semicolon_macro_separators_preserve_following_code() {
    let analysis = run_clean(concat!(
        "#define EMIT(sep, name) int name\n",
        "#define STEP(fn, sep) fn()\n",
        "void work(void);\n",
        "void tracked(void);\n",
        "EMIT((;), first);\n",
        "void after_declaration(void) { STEP(work, (;)); tracked(); }\n",
        "void repeat_work(int n) { do STEP(work, (;)); while (--n); tracked(); }\n",
        "int trailing(void) { return first; }\n",
    ));
    assert_eq!(
        function_names(&analysis),
        ["after_declaration", "repeat_work", "trailing"]
    );
    assert_eq!(
        analysis
            .facts
            .calls
            .iter()
            .filter(|call| call.callee == "tracked")
            .count(),
        2
    );
    for malformed in [
        "int broken_value = ;\n",
        "void call(void) { STEP(work, ;); }\n",
        "void broken(void) { do STEP(work, (;)) while (0); }\n",
        concat!(
            "#define STEP(fn, sep) fn()\n",
            "void broken_steps(void) { STEP(work, (;); }\n",
        ),
    ] {
        let result = run(malformed);
        assert!(
            !result.timed_out && result.parse_error.is_some(),
            "malformed source must not parse:\n{malformed}"
        );
    }
}

fn function_body<'tree>(tree: &'tree tree_sitter::Tree) -> tree_sitter::Node<'tree> {
    let root = tree.root_node();
    let mut body = None;
    for index in 0..root.named_child_count() {
        let child = root
            .named_child(u32::try_from(index).expect("child index fits in u32"))
            .expect("counted named child");
        if child.kind() == "function_definition" {
            assert!(body.is_none(), "exactly one function definition");
            body = Some(
                child
                    .child_by_field_name("body")
                    .expect("the function body"),
            );
        }
    }
    let body = body.expect("exactly one function definition");
    assert_eq!(body.kind(), "compound_statement");
    body
}

fn assert_children<'tree>(
    source: &str,
    parent: tree_sitter::Node<'tree>,
    first: u32,
    expected: &[(&str, &str)],
) -> Vec<tree_sitter::Node<'tree>> {
    assert_eq!(
        parent.named_child_count(),
        usize::try_from(first).expect("sibling index fits in usize") + expected.len(),
        "table covers every remaining named child"
    );
    let mut children = Vec::with_capacity(expected.len());
    let mut previous_end = None;
    for (position, &(kind, text)) in expected.iter().enumerate() {
        let index = first + u32::try_from(position).expect("sibling count fits in u32");
        let node = parent.named_child(index).expect("counted named child");
        assert_eq!((node.kind(), &source[node.byte_range()]), (kind, text));
        if let Some(end) = previous_end {
            assert!(end <= node.byte_range().start);
        }
        previous_end = Some(node.byte_range().end);
        children.push(node);
    }
    children
}

#[test]
fn consecutive_invocations_of_a_semicolon_macro_stay_separate() {
    let source = concat!(
        "#define APPLY(x) (void)(x);\n",
        "int f(int);\n",
        "void note(int);\n",
        "void run(void) {\n",
        "APPLY(f(1))\n",
        "APPLY(f(2))\n",
        "note(3);\n",
        "}\n",
    );
    let tree = parse_clean(source);
    let body = function_body(&tree);
    let children = assert_children(
        source,
        body,
        0,
        &[
            ("macro_declaration", "APPLY(f(1))"),
            ("macro_declaration", "APPLY(f(2))"),
            ("expression_statement", "note(3);"),
        ],
    );
    assert!(children[0].byte_range().end <= children[1].byte_range().start);
    let analysis = run(source);
    assert!(analysis.parse_error.is_none() && !analysis.timed_out);
    assert_eq!(function_names(&analysis), ["run"]);
    let note_call = analysis
        .facts
        .calls
        .iter()
        .find(|call| call.callee == "note")
        .expect("note stays a call");
    assert_eq!(note_call.args.len(), 1);
}

#[test]
fn guarded_consecutive_invocations_of_a_semicolon_macro_stay_separate() {
    let source = concat!(
        "#define CHECK(x) (void)(x);\n",
        "int f(int);\n",
        "void run(int x) {\n",
        "#if 1\n",
        "CHECK(f(x))\n",
        "CHECK(f(x))\n",
        "CHECK(f(x))\n",
        "CHECK(f(x))\n",
        "if(x) return;\n",
        "#endif\n",
        "}\n",
    );
    let tree = parse_clean(source);
    let body = function_body(&tree);
    let guard = body.named_child(0).expect("the preprocessor guard");
    assert_eq!(guard.kind(), "preproc_if");
    let condition = guard.named_child(0).expect("the guard condition");
    assert_eq!(&source[condition.byte_range()], "1");
    let children = assert_children(
        source,
        guard,
        1,
        &[
            ("macro_declaration", "CHECK(f(x))"),
            ("macro_declaration", "CHECK(f(x))"),
            ("macro_declaration", "CHECK(f(x))"),
            ("macro_declaration", "CHECK(f(x))"),
            ("if_statement", "if(x) return;"),
        ],
    );
    assert!(condition.byte_range().end <= children[0].byte_range().start);
    let if_statement = children[4];
    assert_eq!(
        if_statement.parent().map(|parent| parent.kind()),
        Some("preproc_if")
    );
    let consequence = if_statement
        .child_by_field_name("consequence")
        .expect("the if consequence");
    assert_eq!(consequence.kind(), "return_statement");
    let analysis = run(source);
    assert!(analysis.parse_error.is_none() && !analysis.timed_out);
    assert_eq!(function_names(&analysis), ["run"]);
}

#[test]
fn semicolon_macro_steps_do_not_swallow_following_control_flow() {
    let prefix = "#define STEP(q) (void)(q);\nint f(int);\nvoid run(int x) {\n";

    let source = format!("{prefix}STEP(f(x))\nSTEP(f(x))\nif(x) return;\n}}\n");
    let tree = parse_clean(&source);
    let body = function_body(&tree);
    let children = assert_children(
        &source,
        body,
        0,
        &[
            ("macro_declaration", "STEP(f(x))"),
            ("macro_declaration", "STEP(f(x))"),
            ("if_statement", "if(x) return;"),
        ],
    );
    assert!(children[0].byte_range().end <= children[1].byte_range().start);
    let if_statement = children[2];
    assert_eq!(
        if_statement.parent().map(|parent| parent.kind()),
        Some("compound_statement")
    );
    let consequence = if_statement
        .child_by_field_name("consequence")
        .expect("the if consequence");
    assert_eq!(consequence.kind(), "return_statement");

    let source = format!("{prefix}#if 1\nSTEP(f(x))\nreturn;\n#endif\n}}\n");
    let tree = parse_clean(&source);
    let body = function_body(&tree);
    let guard = body.named_child(0).expect("the preprocessor guard");
    assert_eq!(guard.kind(), "preproc_if");
    let children = assert_children(
        &source,
        guard,
        1,
        &[
            ("macro_declaration", "STEP(f(x))"),
            ("return_statement", "return;"),
        ],
    );
    assert_eq!(
        children[1].parent().map(|parent| parent.kind()),
        Some("preproc_if")
    );
    assert!(children[0].byte_range().end <= children[1].byte_range().start);

    let source = format!("{prefix}#if 1\nSTEP(f(x))\n#endif\nif(x) return;\n}}\n");
    let tree = parse_clean(&source);
    let body = function_body(&tree);
    let guard = body.named_child(0).expect("the preprocessor guard");
    assert_eq!(guard.kind(), "preproc_if");
    assert_children(&source, guard, 1, &[("macro_declaration", "STEP(f(x))")]);
    let children = assert_children(&source, body, 1, &[("if_statement", "if(x) return;")]);
    let if_statement = children[0];
    assert_eq!(
        if_statement.parent().map(|parent| parent.kind()),
        Some("compound_statement")
    );
    let consequence = if_statement
        .child_by_field_name("consequence")
        .expect("the if consequence");
    assert_eq!(consequence.kind(), "return_statement");
    assert!(guard.byte_range().end <= if_statement.byte_range().start);

    let source = format!("{prefix}#if 1\nSTEP(f(x))\n#endif\nreturn;\n}}\n");
    let tree = parse_clean(&source);
    let body = function_body(&tree);
    let guard = body.named_child(0).expect("the preprocessor guard");
    assert_eq!(guard.kind(), "preproc_if");
    assert_children(&source, guard, 1, &[("macro_declaration", "STEP(f(x))")]);
    let children = assert_children(&source, body, 1, &[("return_statement", "return;")]);
    let return_statement = children[0];
    assert_eq!(
        return_statement.parent().map(|parent| parent.kind()),
        Some("compound_statement")
    );
    assert!(guard.byte_range().end <= return_statement.byte_range().start);
}

#[test]
fn semicolon_macros_in_braced_if_else_arms_stay_separate() {
    let source = concat!(
        "#define CHECK(value) (void)(value);\n",
        "int eval(int); void run(int x){ if(x) { CHECK(eval(x)) CHECK(eval(x)) } else { CHECK(eval(0)) } }\n",
    );
    let tree = parse_clean(source);
    let root = tree.root_node();
    let prototype = root.named_child(1).expect("the eval prototype");
    assert_eq!(
        (prototype.kind(), &source[prototype.byte_range()]),
        ("declaration", "int eval(int);")
    );
    let body = function_body(&tree);
    let if_statement = body.named_child(0).expect("the if statement");
    assert_eq!(if_statement.kind(), "if_statement");
    let consequence = if_statement
        .child_by_field_name("consequence")
        .expect("the if consequence");
    assert_eq!(consequence.kind(), "compound_statement");
    let alternative_clause = if_statement
        .child_by_field_name("alternative")
        .expect("the else clause");
    assert_eq!(alternative_clause.kind(), "else_clause");
    let alternative = alternative_clause.named_child(0).expect("the else body");
    assert_eq!(alternative.kind(), "compound_statement");
    let checks = assert_children(
        source,
        consequence,
        0,
        &[
            ("macro_declaration", "CHECK(eval(x))"),
            ("macro_declaration", "CHECK(eval(x))"),
        ],
    );
    assert!(checks[0].byte_range().end <= checks[1].byte_range().start);
    assert_children(
        source,
        alternative,
        0,
        &[("macro_declaration", "CHECK(eval(0))")],
    );
    assert!(consequence.byte_range().end <= alternative_clause.byte_range().start);
}
