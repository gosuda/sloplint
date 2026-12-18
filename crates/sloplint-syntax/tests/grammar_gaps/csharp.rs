//! Valid C# that tree-sitter-c-sharp 0.24.0 rejected, observed through
//! `analyze` only.
//!
//! The original repros were checked with Roslyn CSC (dotnet SDK 10, syntax-only:
//! no CS1xxx). The vendored grammar in `vendor/tree-sitter-c-sharp` must
//! parse them. Controls pin validated-invalid inputs (preview `safe`,
//! `closed`/`union` type proposals), which must keep reporting
//! `parse_error`. (`#:` file-based-program directives parse through
//! upstream's `ignored_directive` rule.)

use std::sync::LazyLock;

use sloplint_core::lang::Lang;
use sloplint_core::role::CodeRole;
use sloplint_syntax::{Analysis, CustomRules, FileInput, Parsers, analyze};

static NO_CUSTOM: LazyLock<CustomRules> =
    LazyLock::new(|| CustomRules::compile(&[]).expect("empty custom rules compile"));

fn run<'s>(path: &'s str, source: &'s str) -> Analysis<'s> {
    let input = FileInput {
        lang: Lang::CSharp,
        path,
        source,
        role: CodeRole::Library,
    };
    analyze(&mut Parsers::new(), &input, &NO_CUSTOM)
}

/// The harness `first_error_pos` cannot see hidden MISSING recovery nodes,
/// so a clean `parse_error` alone could false-green; assert raw-tree
/// health (no ERROR, no MISSING anywhere in the sexp) on the same source.
fn assert_raw_clean(source: &str) {
    let mut parser = tree_sitter::Parser::new();
    parser
        .set_language(&tree_sitter_c_sharp::LANGUAGE.into())
        .expect("load vendored c-sharp grammar");
    let tree = parser.parse(source, None).expect("parse source");
    let root = tree.root_node();
    assert!(
        !root.has_error(),
        "raw tree must be error-free, sexp: {}",
        root.to_sexp()
    );
    assert!(
        !root.to_sexp().contains("MISSING"),
        "raw tree must not hide MISSING nodes, sexp: {}",
        root.to_sexp()
    );
}

fn run_clean<'s>(path: &'s str, source: &'s str) -> Analysis<'s> {
    assert_raw_clean(source);
    let analysis = run(path, source);
    assert!(
        analysis.parse_error.is_none(),
        "{path} must parse cleanly, first error at {:?}",
        analysis.parse_error
    );
    analysis
}

fn run_error(path: &str, source: &str) {
    let analysis = run(path, source);
    assert!(!analysis.timed_out, "{path}: timeout is not a syntax error");
    assert!(
        analysis.parse_error.is_some(),
        "{path} must still report a parse error",
    );
}

fn function_names<'a>(analysis: &'a Analysis<'_>) -> Vec<&'a str> {
    analysis.facts.functions.iter().map(|f| f.name).collect()
}

fn type_names<'a>(analysis: &'a Analysis<'_>) -> Vec<&'a str> {
    analysis.facts.types.iter().map(|t| t.name).collect()
}

// CS-ALLOWS: `where T : allows ref struct` (C# 13-style anti-constraint).

#[test]
fn allows_ref_struct_parses() {
    let a = run_clean(
        "allows.cs",
        "public interface I<T> where T : allows ref struct {}\n",
    );
    assert!(
        type_names(&a).contains(&"I"),
        "interface I recorded: {:?}",
        type_names(&a)
    );
    let b = run_clean(
        "allows_notnull.cs",
        "public interface J<T> where T : notnull, allows ref struct {}\n",
    );
    assert!(
        type_names(&b).contains(&"J"),
        "interface J recorded: {:?}",
        type_names(&b)
    );
    // Existing behavior: ordinary constraints still parse.
    let c = run_clean(
        "where_plain.cs",
        "public interface K<T> where T : struct {}\n",
    );
    assert!(
        type_names(&c).contains(&"K"),
        "interface K recorded: {:?}",
        type_names(&c)
    );
}

// CS-REFPARTIAL: `ref` before `partial` on struct declarations.

#[test]
fn ref_partial_struct_parses() {
    let analysis = run_clean(
        "ref_partial.cs",
        "public ref partial struct S1 {}\n\
         public unsafe ref partial struct S2 {}\n\
         internal ref partial struct S3 {}\n",
    );
    for name in ["S1", "S2", "S3"] {
        assert!(
            type_names(&analysis).contains(&name),
            "struct {name} recorded: {:?}",
            type_names(&analysis)
        );
    }
    // Existing behavior: `partial` without `ref` still parses.
    let b = run_clean("partial_plain.cs", "public partial struct P {}\n");
    assert!(
        type_names(&b).contains(&"P"),
        "struct P recorded: {:?}",
        type_names(&b)
    );
}

// CS-PTRDEREF: pointer indirection over casts, arithmetic, and calls in
// value positions.

#[test]
fn pointer_deref_reads_parse() {
    let source = "using System;\n\
        class C {\n\
        \tunsafe int M(IntPtr p, char* a, int i, byte* q, int* e0) {\n\
        \t\tint z = *(int*)p;\n\
        \t\tchar c = *(a + i);\n\
        \t\tuint u = *(uint*)q;\n\
        \t\tint w = *q++;\n\
        \t\treturn z + w + *(int*)&e0;\n\
        \t}\n\
        }\n";
    let analysis = run_clean("deref_read.cs", source);
    assert!(
        function_names(&analysis).contains(&"M"),
        "function M recorded: {:?}",
        function_names(&analysis)
    );
}

#[test]
fn pointer_deref_call_and_ref_parse() {
    let source = "using System;\n\
        class C {\n\
        \tunsafe void M(byte* ptr, int pos, int off) {\n\
        \t\tref byte r = ref *(ptr + pos + off);\n\
        \t\tint* q = GetP();\n\
        \t\t*q = 1;\n\
        \t}\n\
        \tunsafe static int* GetP() => null;\n\
        }\n";
    let analysis = run_clean("deref_call.cs", source);
    assert!(
        function_names(&analysis).contains(&"GetP"),
        "function GetP recorded: {:?}",
        function_names(&analysis)
    );
}

// Ref-returning calls and null-conditional/ref-conditional assignment
// (C# 14) as assignment targets.

#[test]
fn ref_return_assign_parses() {
    let source = "using System;\n\
        class C {\n\
        \tstatic int _x;\n\
        \tstatic ref int GetRef() => ref _x;\n\
        \tvoid M() { GetRef() = 1; }\n\
        }\n";
    let analysis = run_clean("assign_call.cs", source);
    assert!(
        function_names(&analysis).contains(&"GetRef"),
        "function GetRef recorded: {:?}",
        function_names(&analysis)
    );
}

#[test]
fn conditional_assign_parses() {
    let source = "using System;\n\
        class C {\n\
        \tpublic int X;\n\
        \tvoid M(C? c, int[]? a, int v, bool b, ref int x, ref int y) {\n\
        \t\tc?.X = v;\n\
        \t\ta?[0] = v;\n\
        \t\t(b ? ref x : ref y) = v;\n\
        \t}\n\
        }\n";
    let analysis = run_clean("cond_assign.cs", source);
    assert!(
        function_names(&analysis).contains(&"M"),
        "function M recorded: {:?}",
        function_names(&analysis)
    );
    // Existing behavior: null-conditional reads still parse.
    run_clean(
        "qindex_read.cs",
        "using System;\nclass C { int M(int[]? a) => a?[0] ?? 0; }\n",
    );
}

// CS-METHODELEM: contextual keywords as collection elements.

#[test]
fn contextual_keyword_elements_parse() {
    let source = "using System;\n\
        class C {\n\
        \tvoid M(object o, object method, Type type, string name) {\n\
        \t\to.Invoke(null, [method]);\n\
        \t\tobject[] arr = [type, name];\n\
        \t}\n\
        }\n";
    let analysis = run_clean("methodelem.cs", source);
    assert!(
        function_names(&analysis).contains(&"M"),
        "function M recorded: {:?}",
        function_names(&analysis)
    );
}

// CS-EXTBLOCK: C# 14 extension blocks.

#[test]
fn extension_blocks_parse() {
    let source = "using System;\n\
        static class P {\n\
        \textension(float) {\n\
        \t\tpublic static bool IsF(float x) => x > 0;\n\
        \t}\n\
        }\n\
        struct V<T> {\n\
        \textension<T>(V<T>) where T : struct {\n\
        \t\tpublic static int N() => 0;\n\
        \t}\n\
        }\n";
    let analysis = run_clean("extblock.cs", source);
    assert!(
        function_names(&analysis).contains(&"IsF"),
        "extension method IsF recorded: {:?}",
        function_names(&analysis)
    );
    assert!(
        function_names(&analysis).contains(&"N"),
        "extension method N recorded: {:?}",
        function_names(&analysis)
    );
}

// CS-U202F: narrow no-break space is trivia.

#[test]
fn u202f_trivia_parses() {
    let narrow_nbsp = char::from_u32(0x202F).expect("U+202F is a valid scalar");
    let mut source = String::from("using System;\nclass");
    source.push(narrow_nbsp);
    source.push_str("C {}\n");
    run_clean("u202f.cs", &source);
}

// Unsafe destructors.

#[test]
fn unsafe_destructor_parses() {
    let analysis = run_clean(
        "unsafe_dtor.cs",
        "using System;\nclass C { unsafe ~C() {} }\n",
    );
    assert!(
        type_names(&analysis).contains(&"C"),
        "type C recorded: {:?}",
        type_names(&analysis)
    );
    // Existing behavior: plain and extern destructors still parse.
    run_clean("plain_dtor.cs", "class D { ~D() {} }\n");
}

// CS-SPLITPP: method bodies, const initializers, and accessors split
// across `#if` branches (balanced, no condition evaluation).

#[test]
fn split_bodies_parse() {
    let source = "using System;\n\
        class C {\n\
        \tvoid M()\n\
        #if X\n\
        \t=> A();\n\
        #else\n\
        \t{ B(); }\n\
        #endif\n\
        \tvoid A() {}\n\
        \tvoid B() {}\n\
        \tpublic static bool P\n\
        #if F\n\
        \t=> true;\n\
        #else\n\
        \t=> false;\n\
        #endif\n\
        }\n";
    let analysis = run_clean("split_body.cs", source);
    for name in ["M", "A", "B"] {
        assert!(
            function_names(&analysis).contains(&name),
            "method {name} recorded: {:?}",
            function_names(&analysis)
        );
    }
}

#[test]
fn split_const_and_accessor_parse() {
    let source = "using System;\n\
        class C {\n\
        \tprivate const int N =\n\
        #if M\n\
        \t10;\n\
        #else\n\
        \t300;\n\
        #endif\n\
        \tpublic ulong Q {\n\
        #if B\n\
        \tget => 1;\n\
        \tset { }\n\
        #else\n\
        \tget => 2;\n\
        #endif\n\
        \t}\n\
        }\n";
    run_clean("split_const.cs", source);
}

// Controls: validated-invalid inputs must keep erroring.

#[test]
fn preview_and_invalid_still_error() {
    // `safe` is a preview-only modifier (CSC CS8652).
    run_error(
        "safe_preview.cs",
        "using System;\nstruct S { public safe object? O; }\n",
    );
    // `closed` classes are preview-only (CSC CS8652).
    run_error(
        "closed_preview.cs",
        "using System;\npublic closed class C {}\n",
    );
    // `union` declarations are not valid C# (CSC CS1001).
    run_error("union_invalid.cs", "using System;\npublic union U(int);\n");
}

#[test]
fn async_identifier_and_local_function() {
    // `async` is a modifier on the top-level local function, a parameter
    // name, an if-condition, and a tuple element (sbox DevTools.Passes).
    let source = "async void Sample() {\n\
        \tvar x = 1;\n\
        }\n\
        class C {\n\
        \tstatic string KeyOf(bool async, string path) => (async ? \"a\" : \"b\") + path;\n\
        \tvoid M() {\n\
        \t\tif (async) { }\n\
        \t\tvar t = (async, 1);\n\
        \t}\n\
        }\n";
    let analysis = run_clean("async_ident.cs", source);
    for name in ["KeyOf", "M"] {
        assert!(
            function_names(&analysis).contains(&name),
            "method {name} recorded: {:?}",
            function_names(&analysis)
        );
    }
}

#[test]
fn preproc_ctor_init_initializer_collection_else() {
    // `preproc_if` in the ctor-initializer slot, inside `{...}` and `[...]`
    // elements (element after `#endif` keeps no comma: the branch carries
    // it), and wrapping an `else` clause (prism, dapper, sbox hits).
    let source = "class C {\n\
        \tpublic C(int x)\n\
        #if DEBUG\n\
        \t\t: this()\n\
        #else\n\
        \t\t: base()\n\
        #endif\n\
        \t{ }\n\
        \tint[] a = {\n\
        #if X\n\
        \t\t1,\n\
        #else\n\
        \t\t2,\n\
        #endif\n\
        \t\t3\n\
        \t};\n\
        \tvoid M() {\n\
        \t\tvar s = new[] {\n\
        #if Y\n\
        \t\t\t4,\n\
        #endif\n\
        \t\t\t5\n\
        \t\t};\n\
        \t\tif (q) { }\n\
        #if Z\n\
        \t\telse { }\n\
        #endif\n\
        \t}\n\
        }\n";
    run_clean("preproc_slots.cs", source);
}

#[test]
fn preproc_after_elseless_if_and_base_arg_lists() {
    // `#if` after an else-less `if` must not be claimed as an else-clause
    // candidate (orphaned `#endif` bug); `dangling_else` binds `#if`-wrapped
    // `else` arms to the preceding if as a sibling statement (reactive,
    // hangfire). `#if` inside base lists and argument lists splits member
    // slots (newtonsoft.json).
    let source = "class X : B\n\
        #if X\n\
        \t, I\n\
        #endif\n\
        {\n\
        \tvoid M(bool q) {\n\
        \t\tif (q) { A(); }\n\
        #if !NET20\n\
        \t\tC();\n\
        #endif\n\
        \t\tif (q) { }\n\
        #if Z\n\
        \t\telse { D(); }\n\
        #endif\n\
        \t\tF(x\n\
        #if Y\n\
        \t\t\t, y\n\
        #endif\n\
        \t\t);\n\
        \t}\n\
        }\n";
    run_clean("preproc_if_base_arg.cs", source);
}

#[test]
fn conditional_arguments_keep_only_shared_first_operand_facts() {
    use sloplint_core::facts::AssertShape;

    for (left, right, expected) in [
        ("ready", "enabled", AssertShape::BareName),
        ("ready", "Check()", AssertShape::Other),
        ("Check()", "enabled", AssertShape::Other),
    ] {
        let source = format!(
            "class C {{ void M() {{ Assert.True(\n#if FAST\n {left}\n#else\n {right}\n#endif\n ); }} }}"
        );
        let facts = run_clean("aliases.cs", &source).facts;
        let [assertion] = facts.assertions.as_slice() else {
            panic!("{source}")
        };
        assert_eq!(assertion.shape, expected);
        assert!(!assertion.has_message);
    }
    for (left, right, count) in [
        ("first", "second", 1),
        ("first", "\"fixed\"", 0),
        ("\"fixed\"", "second", 0),
    ] {
        let source = format!(
            "class C {{ void M() {{ typeof(C).GetProperty(\n#if FAST\n {left}\n#else\n {right}\n#endif\n ); }} }}"
        );
        let facts = run_clean("names.cs", &source).facts;
        assert_eq!(facts.dynamic_symbols.len(), count, "{source}");
    }
}

#[test]
fn assertion_arguments_count_alternatives_once() {
    for (arguments, arity, has_message) in [
        (
            "\n#if X\n a,\n#elif Y\n b,\n#else\n c,\n#endif\n message: \"reason\"",
            2,
            true,
        ),
        ("\n#if X\n a\n#else\n b\n#endif\n", 1, false),
        ("a\n#if X\n, \"optional\"\n#endif\n", 1, false),
        ("\n#if X\n a, \"one\"\n#else\n b\n#endif\n", 1, false),
    ] {
        let source =
            format!("class C {{ void M() {{ System.Diagnostics.Debug.Assert({arguments}); }} }}");
        let facts = run_clean("assert.cs", &source).facts;
        let [assertion] = facts.assertions.as_slice() else {
            panic!("{source}")
        };
        assert_eq!(assertion.has_message, has_message, "{source}");
        let [call] = facts.calls.as_slice() else {
            panic!("{source}")
        };
        assert_eq!(call.args.len(), arity, "{source}");
    }
}

#[test]
fn conditional_argument_arms_own_their_trailing_commas() {
    for (source, expected) in [
        (
            "class C { void M() { Log(Level(),\n\
             #if FLAG_ARM\n\
             ArmMode(),\n\
             #elif FLAG_X86\n\
             X86Mode(),\n\
             #else\n\
             DefaultMode(),\n\
             #endif\n\
             \"ready\"); } }\n",
            &["ArmMode", "DefaultMode", "Level", "Log", "X86Mode"][..],
        ),
        (
            "class C { void M() { Log(1\n\
             #if FLAG_BETA\n\
             , Mode()\n\
             #endif\n\
             ); } }\n",
            &["Log", "Mode"][..],
        ),
    ] {
        let analysis = run_clean("conditional_arguments.cs", source);
        let mut calls: Vec<_> = analysis.facts.calls.iter().map(|c| c.callee).collect();
        calls.sort_unstable();
        assert_eq!(calls, expected, "{source}");
    }
    run_error(
        "missing_leading_comma.cs",
        "class C { void M() { Log(\n#if FLAG\n Prefix(),\n#endif\n 1\n#if FLAG\n last: Last()\n#endif\n ); } }",
    );
    run_error(
        "missing_guarded_argument_comma.cs",
        "class C { void M() { Log(Level(),\n\
         #if FLAG_ARM\n\
         ArmMode(),\n\
         #elif FLAG_X86\n\
         X86Mode()\n\
         #endif\n\
         \"ready\"); } }\n",
    );
}

#[test]
fn guarded_parameters_keep_the_shared_body_and_unconditional_parameters() {
    let source = "class C {\n\
        \tbool Match(\n\
        #if !COMPONENTS\n\
        \t\tobject? context, string key)\n\
        #elif DEBUG\n\
        \t\tstring key, int count)\n\
        #else\n\
        \t\tstring key)\n\
        #endif\n\
        \t{ return true; }\n\
        \tvoid Log(\n\
        #if SPAN\n\
        \t\tSystem.ReadOnlySpan<char> context,\n\
        #else\n\
        \t\tstring context,\n\
        #endif\n\
        \t\tout int level) { level = 0; }\n\
        \tC(int x,\n\
        #if ASYNC\n\
        \t\tbool disposeAsync,\n\
        #endif\n\
        \t\tstring name) {}\n\
        }\n";
    let analysis = run_clean("guarded_parameters.cs", source);
    assert_eq!(function_names(&analysis), ["Match", "Log", "C"]);
    let functions = &analysis.facts.functions;
    assert!(functions[1].params.iter().any(|p| p.name == "level"));
    for name in ["x", "name"] {
        assert!(functions[2].params.iter().any(|p| p.name == name));
    }
}

#[test]
fn guarded_parameters_still_require_separators_and_closing_parentheses() {
    run_error(
        "missing_parameter_comma.cs",
        "class C { void M(\n#if X\nint x int y)\n#else\nint z)\n#endif\n{} }\n",
    );
    run_error(
        "missing_parameter_close.cs",
        "class C { void M(\n#if X\nint x)\n#else\nint y\n#endif\n{} }\n",
    );
    run_error(
        "dangling_parameter_comma.cs",
        "class C { void M(\n#if X\nint x,\n#endif\n) {} }\n",
    );
    run_error(
        "missing_parameter_alternative.cs",
        "class C { void M(\n#if X\nint x)\n#endif\n{} }\n",
    );
}

#[test]
fn conditional_nonclass_headers_do_not_create_directive_names() {
    for (keyword, body) in [
        ("struct", "public int Read() { return 1; }"),
        ("record", "public int Read() { return 1; }"),
        ("interface", "int Read();"),
        ("enum", "Read"),
    ] {
        let source =
            format!("public {keyword}\n#if FAST\nLeft\n#else\nRight\n#endif\n{{ {body} }}");
        let analysis = run_clean("Names.cs", &source);
        assert!(type_names(&analysis).is_empty());
        if keyword != "enum" {
            assert_eq!(function_names(&analysis), ["Read"]);
        }
        run_error("Empty.cs", &source.replace("Right", ""));
    }
    let source = "enum E\n#if FAST\n: byte\n#else\n: int\n#endif\n{ A }";
    let analysis = run_clean("Units.cs", source);
    assert_eq!(type_names(&analysis), ["E"]);
    assert!(analysis.facts.impls.is_empty());
}

#[test]
fn record_constructor_arguments_are_not_implemented_types() {
    let analysis = run_clean("Records.cs", "record B(int X); record R(int Y) : B(Y) {}");
    let bases: Vec<_> = analysis.facts.impls.iter().map(|v| v.name).collect();
    assert_eq!(bases, ["B"]);
}

#[test]
fn equivalent_base_tokens_have_one_declaration_across_alternatives() {
    for (argument, count) in [("int", 1), ("long", 2)] {
        let source = format!(
            "class Alpha<T>{{}}\nclass C\n#if FAST\n: Alpha<int>\n#else\n: Alpha /* type */ < {argument} >\n#endif\n{{}}"
        );
        let analysis = run_clean("Types.cs", &source);
        let names: Vec<_> = analysis.facts.impls.iter().map(|v| v.name).collect();
        assert_eq!(names, vec!["Alpha"; count]);
    }
}

#[test]
fn nested_lock_directives_share_one_statement_body() {
    let source = "class C { void Work() {} void F() {\n#if X\n#if Y\nlock(this)\n#endif\n#endif\n{ Work(); } } }";
    let analysis = run_clean("Guard.cs", source);
    let calls: Vec<_> = analysis.facts.calls.iter().map(|v| v.callee).collect();
    assert_eq!(calls, ["Work"]);
    run_error("Guard.cs", &source.replace("lock(this)", "lock()"));
}

#[test]
fn partial_visibility_follows_a_common_name_not_one_possible_spelling() {
    for (second, exported) in [("Entry", true), ("Alternative", false)] {
        let source = format!(
            "public partial class Entry {{}}\npartial class\n#if FAST\n Entry\n#else\n {second}\n#endif\n{{ public int Read() {{ return 1; }} }}"
        );
        let analysis = run_clean("Entry.cs", &source);
        assert_eq!(function_names(&analysis), ["Read"]);
        assert_eq!(analysis.facts.functions[0].exported(), exported, "{second}");
    }
}

#[test]
fn nested_base_guards_retain_only_types_in_source_order() {
    let source = concat!(
        "class Root<T>{} class Alpha<T>{} class Beta<T>{} class C\n",
        "#if FAST\n#if EXTRA\n: Alpha<int>\n#else\n: Beta<int>\n#endif\n",
        "#else\n: Root<int>\n#endif\n{}",
    );
    let analysis = run_clean("C.cs", source);
    let bases: Vec<_> = analysis
        .facts
        .impls
        .iter()
        .map(|v| (v.name, v.is_generic))
        .collect();
    assert_eq!(bases, [("Alpha", true), ("Beta", true), ("Root", true)]);
    for second in ["A", "B"] {
        let source = format!(
            "interface A{{}} interface B{{}}\nclass C:\n#if FAST\n A\n#else\n {second}\n#endif\n{{}}"
        );
        let analysis = run_clean("C.cs", &source);
        let names: Vec<_> = analysis.facts.impls.iter().map(|v| v.name).collect();
        let expected = if second == "A" {
            &["A"][..]
        } else {
            &["A", "B"][..]
        };
        assert_eq!(names, expected);
    }
}

#[test]
fn conditional_base_lists_keep_each_distinct_base_once() {
    for keyword in ["class", "struct", "interface"] {
        let source = format!(
            "interface IStore {{}}\n{keyword} Store\n#if FAST\n : IStore\n#else\n : IStore\n#endif\n{{}}\n"
        );
        let analysis = run_clean("Store.cs", &source);
        assert_eq!(type_names(&analysis), ["IStore", "Store"]);
        let bases: Vec<_> = analysis.facts.impls.iter().map(|base| base.name).collect();
        assert_eq!(bases, ["IStore"], "{keyword}");
    }
    let optional = run_clean(
        "Entry.cs",
        "interface IItem {}\npublic struct Item\n#if FEATURE\n : IItem\n#endif\n{ public int Id; }",
    );
    let [base] = optional.facts.impls.as_slice() else {
        panic!("single guarded base")
    };
    assert_eq!(base.name, "IItem");
    run_error("Broken.cs", "class C\n#if X\n : A,, B\n#endif\n{}");
}

#[test]
fn conditional_type_names_never_become_directive_text() {
    for other in ["Right", "Left"] {
        let source = format!(
            "public class\n#if FAST\n Left\n#else\n {other}\n#endif\n{{ public int Read() {{ return 1; }} }}"
        );
        let analysis = run_clean("Names.cs", &source);
        assert_eq!(function_names(&analysis), ["Read"]);
        assert!(analysis.facts.functions[0].exported());
        let stable = if other == "Left" {
            &["Left"][..]
        } else {
            &[][..]
        };
        assert_eq!(type_names(&analysis), stable);
    }
    run_error(
        "Empty.cs",
        "internal class\n#if DEBUG\n Alpha\n#else\n#endif\n {}",
    );
}

#[test]
fn optional_lock_headers_own_the_operand_but_not_a_second_body() {
    let source = "class C { object Gate() => this; void Work() {} void F() {\n#if GUARD\n lock (Gate())\n#endif\n { Work(); } } }";
    let analysis = run_clean("Lock.cs", source);
    let calls: Vec<_> = analysis.facts.calls.iter().map(|c| c.callee).collect();
    assert_eq!(calls, ["Gate", "Work"]);
    run_error(
        "Missing.cs",
        "class C { void F() {\n#if FLAG\nlock()\n#endif\n{} } }",
    );
    run_error(
        "NoBody.cs",
        "class C { void F() {\n#if FLAG\nlock(this)\n#endif\n} }",
    );
}

#[test]
fn preproc_class_and_method_heads() {
    // `#if` branches carry complete alternate class/method heads; the body
    // after `#endif` is shared (messagepack-csharp, unity-mcp).
    let source = "#if X\n\
    public class Head1\n\
    #else\n\
    internal class Head1\n\
    #endif\n\
    {\n\
    #if Y\n\
    \tprivate int M1() { return 0; }\n\
    #else\n\
    \tpublic void M1() { }\n\
    #endif\n\
    }\n";
    run_clean("preproc_heads.cs", source);
}

#[test]
fn conditional_if_heads_share_one_body_and_keep_both_calls() {
    let source = "class T { bool M(object o) {\n#if X\nif (Read(o, out var value))\n#else\nif (Try(o, out var value))\n#endif\nreturn value; else return false;\n} }";
    let analysis = run_clean("T.cs", source);
    let calls: Vec<_> = analysis.facts.calls.iter().map(|c| c.callee).collect();
    assert_eq!(calls, ["Read", "Try"]);
    assert!(analysis.facts.redundant_elses.is_empty());
    run_error("T.cs", "#if X\nif (a)\n#else\nif (b\n#endif\n{}\n");
}

#[test]
fn conditional_binary_fragments_in_predicates_keep_calls() {
    for (source, expected) in [
        (
            "class C { void M() {\nif (Before() && a\n#if EXTRA\n&& Probe()\n#endif\n&& After()) { Tick(); }\n} }\n",
            &["After", "Before", "Probe", "Tick"][..],
        ),
        (
            "class C { void M() {\nif (a\n#if EXTRA\n&& Probe()\n#else\n|| Other()\n#endif\n) { Tick(); }\n} }\n",
            &["Other", "Probe", "Tick"][..],
        ),
        (
            "class C { void M() {\nif (\n#if EXTRA\nProbe() &&\n#endif\nb || c) { Tick(); }\n} }\n",
            &["Probe", "Tick"][..],
        ),
        (
            "class C { void M() {\nif ((a\n#if EXTRA\n&& Probe()\n#endif\n) || (b\n#if EXTRA\n&& Nested()\n#endif\n)) { Tick(); }\n} }\n",
            &["Nested", "Probe", "Tick"][..],
        ),
    ] {
        let analysis = run_clean("conditional_binary.cs", source);
        assert_eq!(function_names(&analysis), ["M"], "{source}");
        let mut calls: Vec<_> = analysis.facts.calls.iter().map(|c| c.callee).collect();
        calls.sort_unstable();
        assert_eq!(calls, expected, "{source}");
    }
    run_error(
        "conditional_binary_missing_rhs.cs",
        "class C { void M() {\nif (a\n#if EXTRA\n&&\n#endif\n) { Tick(); }\n} }\n",
    );
    run_error(
        "conditional_binary_missing_endif.cs",
        "class C { void M() {\nif (a\n#if EXTRA\n&& Probe()\n) { Tick(); }\n} }\n",
    );
}

#[test]
fn conditional_operands_need_a_value_in_every_arm() {
    let condition = "a\n#if X\n &&\n#if Y\n Probe()\n#else\n Other()\n#endif\n#endif\n";
    let source = format!("class C {{ bool M(bool a) => {condition}; }}");
    let analysis = run_clean("both.cs", &source);
    let mut calls: Vec<_> = analysis
        .facts
        .calls
        .iter()
        .map(|call| call.callee)
        .collect();
    calls.sort_unstable();
    assert_eq!(calls, ["Other", "Probe"]);
    for absent in ["#else\n Other()\n", " Probe()\n"] {
        run_error("missing.cs", &source.replace(absent, ""));
    }
}

#[test]
fn guarded_attribute_arguments_can_be_absent_but_operands_cannot() {
    let attribute =
        "class C { [Run(\n#if X\n Skip = \"excluded\"\n#endif\n)] void Test() { Tick(); } }";
    let analysis = run_clean("attribute.cs", attribute);
    assert_eq!(function_names(&analysis), ["Test"]);
    assert!(
        analysis
            .facts
            .calls
            .iter()
            .any(|call| call.callee == "Tick")
    );
    run_error("missing_value.cs", &attribute.replace("\"excluded\"", ""));
    run_clean(
        "architecture.cs",
        "class C { int Kind =>\n#if X\n Read()\n#else\n#error Missing build target\n#endif\n; }",
    );
    run_error(
        "empty_architecture.cs",
        "class C { int Kind =>\n#if X\n Read()\n#endif\n; }",
    );
}

#[test]
fn conditional_attribute_arguments_own_their_commas() {
    for args in [
        "A\n#if X\n, B, C\n#endif\n",
        "A\n#if X\n, B\n#else\n, C\n#endif\n, D",
        "\n#if X\nA,\n#endif\nB",
        "A\n#if X\n, B\n#endif\n#if Y\n, C\n#endif\n",
    ] {
        let source = format!("class C {{ [Run({args})] void Test() {{ Tick(); }} }}");
        let analysis = run_clean("args.cs", &source);
        assert_eq!(function_names(&analysis), ["Test"]);
    }
    run_error(
        "no_first_arg.cs",
        "class C { [Run(\n#if X\n, A\n#endif\n)] void Test() {} }",
    );
    run_error(
        "missing_comma.cs",
        "class C { [Run(A\n#if X\n B\n#endif\n)] void Test() {} }",
    );
}

#[test]
fn field_values_and_error_directives_have_distinct_boundaries() {
    run_clean(
        "platform.cs",
        "#if DEBUG\n#error Unsupported platform\n#endif\nclass C { int a =\n#if X\n 1;\n#else\n 2;\n#endif\n}",
    );
    run_error(
        "no_assignment.cs",
        "class C { int a =\n#if X\n 1;\n#endif\n}",
    );
    run_error(
        "empty_value.cs",
        "class C { int a =\n#if X\n 1;\n#else\n#endif\n}",
    );
}

#[test]
fn guarded_statement_heads_keep_each_branch_call_and_one_shared_body() {
    for (source, expected) in [
        (
            "class Clock { void M() {\n\
             #if X\nwhile (Ready())\n#else\nwhile (Poll())\n#endif\n\
             { Tick(); }\nDone();\n} }\n",
            &["Done", "Poll", "Ready", "Tick"][..],
        ),
        (
            "class Clock { void M() {\n\
             #if X\nforeach (var item in Items())\n#else\nforeach (var item in Other())\n#endif\n\
             { Use(item); }\nDone();\n} }\n",
            &["Done", "Items", "Other", "Use"][..],
        ),
        (
            "class Buffer { unsafe void M() {\n\
             #if X\nfixed (byte* p = Source())\n#else\nfixed (byte* p = Backup())\n#endif\n\
             { Use(p); }\n} }\n",
            &["Backup", "Source", "Use"][..],
        ),
        (
            "class C { void M() {\n\
             #if X\nif (Try()) { Run(); }\nelse\n#endif\n\
             { Fallback(); }\n} }\n",
            &["Fallback", "Run", "Try"][..],
        ),
    ] {
        let analysis = run_clean("guarded_statement.cs", source);
        assert_eq!(function_names(&analysis), ["M"], "{source}");
        let mut calls: Vec<_> = analysis.facts.calls.iter().map(|c| c.callee).collect();
        calls.sort_unstable();
        assert_eq!(calls, expected, "{source}");
    }
}

#[test]
fn guarded_access_modifiers_keep_one_shared_method_and_body() {
    for (name, source) in [
        (
            "Api",
            "namespace App {\n#if X\npublic\n#else\ninternal\n#endif\n\
             static class Api { public static void Run() { Tick(); } }\n}\n",
        ),
        (
            "Service",
            "class Service {\n#if X\npublic\n#else\nprivate\n#endif\n\
             static void Run() { Tick(); }\n}\n",
        ),
        (
            "C",
            "class C {\n#if X\npublic\n#endif\nstatic void Run() { Tick(); }\n}\n",
        ),
        (
            "C",
            "#if X\npublic\n#endif\nstatic class C { static void Run() { Tick(); } }\n",
        ),
    ] {
        let analysis = run_clean("guarded_access.cs", source);
        assert_eq!(type_names(&analysis), [name], "{source}");
        assert_eq!(function_names(&analysis), ["Run"], "{source}");
        let calls: Vec<_> = analysis.facts.calls.iter().map(|c| c.callee).collect();
        assert_eq!(calls, ["Tick"], "{source}");
    }
    run_error(
        "guarded_access_missing_endif.cs",
        "class C {\n#if X\npublic\nstatic void Run() { Tick(); }\n}\n",
    );
}

#[test]
fn guarded_assignment_targets_do_not_invent_calls() {
    let analysis = run_clean(
        "conditional.cs",
        "class C { int A; int B; void M(C o, int v) {\n\
         o\n#if X\n.A\n#else\n.B\n#endif\n= v; } }\n",
    );
    assert_eq!(function_names(&analysis), ["M"]);
    assert!(analysis.facts.calls.is_empty());
}

#[test]
fn guarded_statement_heads_require_complete_conditions_bodies_and_directives() {
    run_error(
        "badEmpty.cs",
        "class C { void M() {\n#if X\nwhile (Try())\n#else\nwhile ()\n#endif\n{ Tick(); }\n} }\n",
    );
    run_error(
        "badLoop.cs",
        "class C { void M() {\n#if X\nwhile (Try())\n#else\nwhile (Other()\n#endif\n{ Tick(); }\n} }\n",
    );
    run_error(
        "badElse.cs",
        "class C { void M() {\n#if X\nif (Try()) { Run(); }\nelse\n#endif\n} }\n",
    );
    run_error(
        "missing_loop_endif.cs",
        "class C { void M() {\n#if X\nwhile (Try())\n#else\nwhile (Other())\n{ Tick(); }\n} }\n",
    );
}

#[test]
fn guarded_fluent_chains_keep_all_calls_regardless_of_defines() {
    for (source, expected) in [
        (
            "class C { static B M() => A()\n#if X\n.B()\n#endif\n.C(); }",
            &["A", "B", "C"][..],
        ),
        (
            "#define X\nclass C { static B M() => A()\n#if X\n.B()\n#endif\n.C(); }",
            &["A", "B", "C"][..],
        ),
        (
            "class C { static B M() => A()\n#if X\n.Options.B()\n#else\n.D()\n#endif\n.C(); }",
            &["A", "B", "C", "D"][..],
        ),
        (
            "class C { static B M() => A()\n#if X\n.B().D()\n#else\n.E()\n#endif\n.C(); }",
            &["A", "B", "C", "D", "E"][..],
        ),
    ] {
        let analysis = run_clean("guarded_chain.cs", source);
        let mut calls: Vec<_> = analysis.facts.calls.iter().map(|c| c.callee).collect();
        calls.sort_unstable();
        assert_eq!(calls, expected, "{source}");
    }
}

#[test]
fn guarded_fluent_chains_require_balanced_directives_and_valid_continuations() {
    run_error(
        "missing_chain_endif.cs",
        "#define X\nclass C { static B M() => A()\n#if X\n.B()\n.C(); }",
    );
    run_error(
        "duplicate_chain_else.cs",
        "class C { static B M() => A()\n#if X\n.B()\n#else\n.D()\n#else\n.E()\n#endif\n.C(); }",
    );
    run_error(
        "missing_chain_dot.cs",
        "#define X\nclass C { static B M() => A()\n#if X\nB()\n#endif\n.C(); }",
    );
    run_error(
        "same_line_chain_endif.cs",
        "class C { static B M() => A()\n#if X\n.B().D()\n#else\n.E()\n#endif .C(); }",
    );
}

#[test]
fn guarded_sleep_calls_require_a_thread_receiver_and_a_blocking_delay() {
    for (source, expected_calls, expected_lines) in [
        (
            "using System.Threading; class C{void M(){\n\
             System.Threading.Thread.Sleep(1);\n\
             Thread\n#if X\n.Sleep(1)\n#else\n.Sleep(2)\n#endif\n;}}",
            &["Sleep", "Sleep", "System.Threading.Thread.Sleep"][..],
            &[2, 5, 7][..],
        ),
        (
            "using System.Threading; class C{void M(Clock clock){\n\
             clock\n#if X\n.Sleep(1)\n#else\n.Sleep(2)\n#endif\n;}}",
            &["Sleep", "Sleep"][..],
            &[][..],
        ),
        (
            "using System.Threading; class C{void M(){\n\
             Thread\n#if X\n.GetDomain().Sleep(1)\n#else\n.Sleep(2)\n#endif\n;}}",
            &["GetDomain", "Sleep", "Sleep"][..],
            &[6][..],
        ),
        (
            "using System.Threading; class C{void M(){\n\
             Thread\n#if X\n.Sleep(0)\n#else\n.Sleep(2)\n#endif\n;}}",
            &["Sleep", "Sleep"][..],
            &[6][..],
        ),
    ] {
        let analysis = run_clean("guarded_sleep.cs", source);
        let mut calls: Vec<_> = analysis.facts.calls.iter().map(|c| c.callee).collect();
        calls.sort_unstable();
        assert_eq!(calls, expected_calls, "{source}");
        let lines: Vec<_> = analysis
            .facts
            .blocking_sleeps
            .iter()
            .map(|p| p.line)
            .collect();
        assert_eq!(lines, expected_lines, "{source}");
    }
}

#[test]
fn guarded_attributes_still_allow_a_shared_attribute_before_the_class() {
    let analysis = run_clean(
        "guarded_attributes.cs",
        "#if X\n[A]\n#endif\n[B]\nclass C {}",
    );
    assert_eq!(type_names(&analysis), ["C"]);
}

#[test]
fn preproc_line_backslash_path() {
    // Razor codegen emits `#line 2 "..\\..\\File.cshtml"` — the raw
    // backslash path is not a valid string literal.
    let source = "#line 2 \"..\\..\\Views\\Shared.cshtml\"\n\
        class C { }\n\
        #line default\n";
    run_clean("preproc_line_path.cs", source);
}

#[test]
fn hash_colon_directives() {
    // .NET file-based programs emit `#:` directives (property/package/sdk/import).
    let source = "#:property PublishAot=false\n\
        #:package Newtonsoft.Json@13.0.1\n\
        Console.WriteLine(\"hi\");\n";
    run_clean("hash_colon.cs", source);
    assert_raw_clean(source);
}

#[test]
fn guarded_namespace_heads_share_one_body() {
    let source = "#if X\nnamespace A.Input\n#elif DEBUG\nnamespace B\n#else\nnamespace C\n#endif\n{ class Body { void M() { Tick(); } } }\n";
    let analysis = run_clean("guarded_namespace.cs", source);
    assert_eq!(type_names(&analysis), ["Body"]);
    assert_eq!(function_names(&analysis), ["M"]);
    let calls: Vec<_> = analysis.facts.calls.iter().map(|c| c.callee).collect();
    assert_eq!(calls, ["Tick"]);
}

#[test]
fn guarded_switch_labels_share_default() {
    let source = "class C { void M(int x) { switch (x) {\n#if X\ncase 1: RunA(); break;\n#else\ncase 2: RunB(); break;\n#endif\ndefault: Done(); break;\n} } }\n";
    let analysis = run_clean("guarded_switch.cs", source);
    assert_eq!(type_names(&analysis), ["C"]);
    assert_eq!(function_names(&analysis), ["M"]);
    let mut calls: Vec<_> = analysis.facts.calls.iter().map(|c| c.callee).collect();
    calls.sort_unstable();
    assert_eq!(calls, ["Done", "RunA", "RunB"]);
}

#[test]
fn guarded_where_clauses_share_bodies() {
    let class_source =
        "public class Box<T>\n#if X\nwhere T : notnull\n#endif\n{ void M() { Tick(); } }\n";
    let class_analysis = run_clean("guarded_where_class.cs", class_source);
    assert_eq!(type_names(&class_analysis), ["Box"]);
    assert_eq!(function_names(&class_analysis), ["M"]);
    let class_calls: Vec<_> = class_analysis
        .facts
        .calls
        .iter()
        .map(|c| c.callee)
        .collect();
    assert_eq!(class_calls, ["Tick"]);
    let method_source = "class C { void M<T>()\n#if X\nwhere T : class\n#endif\n{ Tick(); } }\n";
    let method_analysis = run_clean("guarded_where_method.cs", method_source);
    assert_eq!(type_names(&method_analysis), ["C"]);
    assert_eq!(function_names(&method_analysis), ["M"]);
    let method_calls: Vec<_> = method_analysis
        .facts
        .calls
        .iter()
        .map(|c| c.callee)
        .collect();
    assert_eq!(method_calls, ["Tick"]);
}

#[test]
fn guarded_constraint_suffix_after_notnull() {
    let source = "public class Box<T> where T : notnull\n#if X\n, allows ref struct\n#endif\n{ void M() { Tick(); } }\n";
    let analysis = run_clean("guarded_constraint_suffix.cs", source);
    assert_eq!(type_names(&analysis), ["Box"]);
    assert_eq!(function_names(&analysis), ["M"]);
    let calls: Vec<_> = analysis.facts.calls.iter().map(|c| c.callee).collect();
    assert_eq!(calls, ["Tick"]);
}

#[test]
fn guarded_newline_forms_require_directives_labels_and_constraints() {
    run_error(
        "guarded_namespace_missing_endif.cs",
        "#if X\nnamespace A.Input\n#elif DEBUG\nnamespace B\n#else\nnamespace C\n{ class Body { void M() { Tick(); } } }\n",
    );
    run_error(
        "guarded_switch_empty_case.cs",
        "class C { void M(int x) { switch (x) {\n#if X\ncase : RunA(); break;\n#else\ncase 2: RunB(); break;\n#endif\ndefault: Done(); break;\n} } }\n",
    );
    run_error(
        "guarded_where_missing_constraint.cs",
        "public class Box<T>\n#if X\nwhere T :\n#else\nwhere T : notnull\n#endif\n{ void M() { Tick(); } }\n",
    );
}

#[test]
fn switch_pattern_await_identifier_keeps_both_methods_and_only_real_call() {
    let source = "using System;\n\
        using System.Threading.Tasks;\n\
        class C {\n\
        \tint M(object v) {\n\
        \t\tswitch (v) {\n\
        \t\tcase string await when await.Length > 0: return await.Length;\n\
        \t\tdefault: return 0;\n\
        \t\t}\n\
        \t}\n\
        \tasync Task N() { await Work(); }\n\
        }\n";
    let analysis = run_clean("switch_await_pattern.cs", source);
    assert_eq!(function_names(&analysis), ["M", "N"]);
    let calls: Vec<_> = analysis.facts.calls.iter().map(|c| c.callee).collect();
    assert_eq!(calls, ["Work"]);
}

#[test]
fn guarded_switch_labels_share_body_whole_cases_and_inner_directives_parse() {
    for (source, expected) in [
        (
            "class C { void M(int x) { switch (x) {\n#if X\ncase 1:\n#else\ncase 2:\n#endif\nRun(); break;\ndefault: Done(); break;\n} } }\n",
            &["Done", "Run"][..],
        ),
        (
            "class C { void M(int x) { switch (x) {\n#if X\ncase 1: RunA(); break;\n#endif\ncase 2: RunB(); break;\ndefault: Done(); break;\n} } }\n",
            &["Done", "RunA", "RunB"][..],
        ),
        (
            "class C { void M(int x) { switch (x) {\ncase 1:\n#if X\nRunA();\n#else\nRunB();\n#endif\nbreak;\ndefault: Done(); break;\n} } }\n",
            &["Done", "RunA", "RunB"][..],
        ),
    ] {
        let analysis = run_clean("guarded_switch_labels.cs", source);
        assert_eq!(function_names(&analysis), ["M"], "{source}");
        let mut calls: Vec<_> = analysis.facts.calls.iter().map(|c| c.callee).collect();
        calls.sort_unstable();
        assert_eq!(calls, expected, "{source}");
    }
}

#[test]
fn one_sided_first_switch_case_guard_orphans_shared_body_but_stacked_label_is_valid() {
    run_error(
        "one_sided_first_switch_case.cs",
        "class C { void M(int x) { switch (x) {\n#if X\ncase 1:\n#endif\nRun(); break;\ndefault: Done(); break;\n} } }\n",
    );
    for source in [
        "class C { void M(int x) { switch (x) {\ncase 0:\n#if X\ncase 1:\n#endif\nRun(); break;\ndefault: Done(); break;\n} } }\n",
        "class C { void M(int x) { switch (x) {\ncase 0:\n#if X\ncase 1:\n#else\ncase 2:\n#endif\nRun(); break;\ndefault: Done(); break;\n} } }\n",
    ] {
        let analysis = run_clean("stacked_switch_label.cs", source);
        assert_eq!(function_names(&analysis), ["M"], "{source}");
        let mut calls: Vec<_> = analysis.facts.calls.iter().map(|c| c.callee).collect();
        calls.sort_unstable();
        assert_eq!(calls, ["Done", "Run"], "{source}");
    }
}
