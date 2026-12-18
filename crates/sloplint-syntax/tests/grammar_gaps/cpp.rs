//! Valid C++ that the pinned tree-sitter-cpp 0.23.4 grammar rejected.
//!
//! Every repro here is valid input for `g++ -fsyntax-only -std=c++23` and
//! `clang++ -fsyntax-only`. The vendored grammar under
//! `vendor/tree-sitter-cpp` accepts it; the published crate reported a parse
//! error for each one. The control tests read facts from the parsed tree, so
//! a node-shape regression shows up as a changed fact and not only as a new
//! error.

use std::sync::LazyLock;

use sloplint_core::lang::Lang;
use sloplint_core::role::CodeRole;
use sloplint_syntax::{Analysis, CustomRules, FileInput, Parsers, analyze};

static NO_CUSTOM: LazyLock<CustomRules> =
    LazyLock::new(|| CustomRules::compile(&[]).expect("empty custom rules compile"));

fn run(source: &str) -> Analysis<'_> {
    let input = FileInput {
        lang: Lang::Cpp,
        path: "gap.cc",
        source,
        role: CodeRole::Library,
    };
    analyze(&mut Parsers::new(), &input, &NO_CUSTOM)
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

fn parse_raw(source: &str) -> tree_sitter::Tree {
    let language: tree_sitter::Language = tree_sitter_cpp::LANGUAGE.into();
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&language).expect("cpp language loads");
    parser.parse(source, None).expect("parser returns a tree")
}

#[track_caller]
fn run_error(source: &str) {
    let analysis = run(source);
    assert!(!analysis.timed_out, "C++ parse timed out:\n{source}");
    assert!(
        parse_raw(source).root_node().has_error(),
        "expected a raw C++ recovery node:\n{source}"
    );
    assert!(
        analysis.parse_error.is_some(),
        "expected a C++ parse error:\n{source}"
    );
}

fn run_clean(source: &str) -> Analysis<'_> {
    assert_raw_clean(source);
    let analysis = run(source);
    assert!(
        analysis.parse_error.is_none(),
        "valid C++ must parse cleanly, first error at {:?} in:\n{source}",
        analysis.parse_error
    );
    analysis
}

fn function_names<'a>(analysis: &Analysis<'a>) -> Vec<&'a str> {
    analysis.facts.functions.iter().map(|f| f.name).collect()
}

fn callees<'a>(analysis: &Analysis<'a>) -> Vec<&'a str> {
    analysis.facts.calls.iter().map(|c| c.callee).collect()
}

#[test]
fn conversion_access_accepts_interleaved_sized_type_qualifiers() {
    for spelling in ["unsigned const int", "unsigned int const"] {
        let source = format!(
            "class Box {{ public: operator const unsigned int&() const; private: operator unsigned int&() const; }};\nconst unsigned int& value();\nBox::operator {spelling}&() const {{ return value(); }}"
        );
        let analysis = run_clean(&source);
        assert_eq!(callees(&analysis), ["value"]);
        assert!(analysis.facts.functions[0].exported(), "{spelling}");
    }
}

#[test]
fn reopened_arms_keep_shared_member_access_and_binding_identity() {
    let source = concat!(
        "#if FEATURE\nnamespace L\n#else\nnamespace R\n#endif\n",
        "{ class Box { private: int read(); }; }\n",
        "struct Other { int read(); };\n",
        "#if FEATURE\nnamespace L { int Box::read() { return 1; } }\n",
        "#else\nnamespace R { int Box::read() { return 2; } }\n#endif\n",
        "int Other::read() { return 3; }\n",
    );
    let analysis = run_clean(source);
    let functions = &analysis.facts.functions;
    assert_eq!(function_names(&analysis), ["read", "read", "read"]);
    assert!(!functions[0].exported() && !functions[1].exported() && functions[2].exported());
    let sloplint_core::facts::FunctionSymbols::Scoped(bindings) = &analysis.facts.function_symbols
    else {
        panic!("reopened arms require scoped bindings")
    };
    assert_eq!(
        bindings[&functions[0].pos.byte].declaration,
        functions[0].pos
    );
    assert_eq!(
        bindings[&functions[1].pos.byte].declaration,
        functions[0].pos
    );
    assert_eq!(
        bindings[&functions[2].pos.byte].declaration,
        functions[2].pos
    );
}

#[test]
fn member_lookup_keeps_the_visible_names_of_the_selected_arm() {
    let source = concat!(
        "#if FEATURE\nnamespace L\n#else\nnamespace R\n#endif\n",
        "{ class Box { public: operator int() const; }; }\n",
        "#if FEATURE\nnamespace L { struct std { struct this_thread { static void sleep_for(int); }; }; }\n",
        "namespace L { Box::operator int() const { std::this_thread::sleep_for(1); return 1; } }\n",
        "#else\nnamespace R { Box::operator int() const { return 1; } }\n#endif\n",
    );
    let analysis = run_clean(source);
    assert_eq!(callees(&analysis), ["std::this_thread::sleep_for"]);
    assert!(analysis.facts.blocking_sleeps.is_empty());
}

#[test]
fn inline_segments_in_a_guarded_path_keep_their_own_parent() {
    for path in ["A::inline L", "A::inline X::inline Y"] {
        let source = format!(
            "#if FEATURE\nnamespace {path}\n#else\nnamespace A::R\n#endif\n\
             {{ class Box {{ private: int read(); }}; }}\n\
             #if FEATURE\nint A::Box::read() {{ return 1; }}\n\
             #else\nint A::R::Box::read() {{ return 2; }}\n#endif\n\
             struct Box {{ int read(); }};\nint Box::read() {{ return 3; }}\n"
        );
        let analysis = run_clean(&source);
        let access: Vec<_> = analysis
            .facts
            .functions
            .iter()
            .map(|f| f.exported())
            .collect();
        assert_eq!(access, [false, false, true], "{path}");
    }
}

#[test]
fn conditional_inline_namespace_exposes_the_shared_class_at_its_parent() {
    let source = concat!(
        "#if FEATURE\ninline namespace L\n#else\nnamespace R\n#endif\n",
        "{ class Box { private: int read(); }; }\n",
        "#if FEATURE\nint Box::read() { return 1; }\n#else\nint R::Box::read() { return 2; }\n#endif\n",
    );
    let analysis = run_clean(source);
    assert_eq!(function_names(&analysis), ["read", "read"]);
    assert!(analysis.facts.functions.iter().all(|f| !f.exported()));
}

#[test]
fn conversion_access_follows_target_qualifiers_on_either_side_of_the_type() {
    let source = concat!(
        "struct Tag {}; const Tag& pick();\n",
        "class Box { public: operator const Tag&() const; private: operator const Tag&(); };\n",
        "Box::operator Tag const&() const { return pick(); }\n",
        "Box::operator Tag const&() { return pick(); }\n",
    );
    let analysis = run_clean(source);
    assert_eq!(callees(&analysis), ["pick", "pick"]);
    let visibility: Vec<_> = analysis
        .facts
        .functions
        .iter()
        .map(|f| f.exported())
        .collect();
    assert_eq!(visibility, [true, false]);
}

#[test]
fn separate_classes_own_repeated_conversion_definitions() {
    let source = concat!(
        "struct A{operator int() const;}; struct B{operator int() const;};\n",
        "A::operator int() const { return 1; }\nB::operator int() const { return 2; }\n",
    );
    let analysis = run_clean(source);
    assert_eq!(function_names(&analysis), ["operator int", "operator int"]);
    let sloplint_core::facts::FunctionSymbols::Scoped(bindings) = &analysis.facts.function_symbols
    else {
        panic!("repeated conversion names need class owners")
    };
    for function in &analysis.facts.functions {
        assert_eq!(bindings[&function.pos.byte].declaration, function.pos);
    }
}

#[test]
fn class_scoped_names_inside_a_conversion_hide_global_sleep() {
    let source = concat!(
        "struct Box { struct std { struct this_thread { static void sleep_for(int); }; }; operator int() const; };\n",
        "void Box::std::this_thread::sleep_for(int) {}\n",
        "Box::operator int() const { std::this_thread::sleep_for(1); return 1; }\n",
    );
    let analysis = run_clean(source);
    assert_eq!(callees(&analysis), ["std::this_thread::sleep_for"]);
    assert!(analysis.facts.blocking_sleeps.is_empty());
}

#[test]
fn each_selected_namespace_can_qualify_a_shared_class_definition() {
    let source = concat!(
        "#if FAST\nnamespace Outer::Left\n#else\nnamespace Outer::Right\n#endif\n",
        "{ class Box { private: operator int() const; }; }\n",
        "#if FAST\nOuter::Left::Box::operator int() const { return 1; }\n",
        "#else\nOuter::Right::Box::operator int() const { return 2; }\n#endif\n",
        "namespace Other { struct Box { operator int() const; }; }\n",
        "Other::Box::operator int() const { return 3; }\n",
    );
    let analysis = run_clean(source);
    let access: Vec<_> = analysis
        .facts
        .functions
        .iter()
        .map(|f| f.exported())
        .collect();
    assert_eq!(access, [false, false, true]);
}

#[test]
fn each_namespace_arm_needs_a_head_and_shares_the_same_body() {
    for elif in ["#elif B", "#elifdef B", "#elifndef B"] {
        let source = format!(
            "#if A\nnamespace Left\n{elif}\nnamespace Mid\n#else\nnamespace Right\n#endif\n{{ int f() {{ return 1; }} }}"
        );
        assert_eq!(function_names(&run_clean(&source)), ["f"]);
        run_error(&source.replace("namespace Mid", ""));
        run_error(&source.replace("#else\nnamespace Right\n", ""));
    }
}

#[test]
fn aggregate_macros_supply_names_but_do_not_swallow_methods() {
    for (kind, params, args) in [
        ("struct", "a,b", "Left,Right"),
        ("union", "a", "Outer::Id"),
        ("class", "", ""),
    ] {
        let source = format!(
            "#define MAKE({params}) Tag\n{kind} MAKE({args});\n{kind} MAKE({args}) {{ public: int size() {{ return 1; }} }};"
        );
        let analysis = run_clean(&source);
        assert_eq!(function_names(&analysis), ["size"]);
        let types: Vec<_> = analysis.facts.types.iter().map(|t| t.name).collect();
        assert_eq!(types, ["MAKE"]);
        assert!(analysis.facts.calls.is_empty());
    }
    let pointer = run_clean("class Token {}; class Token (*make)();\nint after() { return 1; }");
    assert_eq!(function_names(&pointer), ["after"]);
    assert!(pointer.facts.calls.is_empty());
}

#[test]
fn alternative_tokens_and_coroutine_keywords_are_not_abi_markers() {
    for keyword in ["co_await", "and", "or", "not"] {
        run_error(&format!(
            "#define MARK\ntemplate<int I> void ax(int) {{}}\ntemplate void MARK {keyword} ax<3>(int);\n"
        ));
    }
}

#[test]
fn conversion_lookup_ignores_trivia_not_target_or_receiver_qualifiers() {
    let source = concat!(
        "struct Tag {}; const Tag& pick();\n",
        "namespace A { class Box { operator const Tag /*ref*/ &() const; public: operator int(); }; }\n",
        "namespace B { class Box { public: operator int() const; private: operator int(); }; }\n",
        "A::Box::operator const Tag&() const { return pick(); }\n",
        "A::Box::operator int() { return 2; }\n",
        "B::Box::operator int() const { return 3; }\n",
        "B::Box::operator int() { return 4; }\n",
    );
    let analysis = run_clean(source);
    let access: Vec<_> = analysis
        .facts
        .functions
        .iter()
        .map(|f| (f.return_type, f.exported()))
        .collect();
    assert_eq!(
        access,
        [
            (Some("const Tag&"), false),
            (Some("int"), true),
            (Some("int"), true),
            (Some("int"), false),
        ]
    );
    assert_eq!(callees(&analysis), ["pick"]);
}

#[test]
fn stacked_abi_markers_do_not_turn_an_instantiation_into_a_function() {
    let source = concat!(
        "#define API __attribute__((visibility(\"default\")))\n#define EXPORT\n",
        "template<class T> T seed = T{};\ntemplate int API EXPORT seed<int>;\n",
        "int probe() { return seed<int>; }\n",
    );
    let analysis = run_clean(source);
    assert_eq!(function_names(&analysis), ["probe"]);
    assert!(analysis.facts.calls.is_empty());
    for keyword in ["int", "public", "namespace", "while"] {
        let malformed = format!(
            "#define MARK_X\ntemplate<int I> void ax(int) {{}}\ntemplate void MARK_X {keyword} ax<3>(int);\n"
        );
        run_error(&malformed);
    }
    run_error(&source.replacen("seed<int>;", "seed<int;", 1));
}

#[test]
fn conversion_operators_keep_their_types_and_access() {
    let source = "struct Note {};\nstruct Card { operator Note() const; };\nNote read();\nCard::operator Note() const { return read(); }\nint after() { return 0; }\n";
    let analysis = run_clean(source);
    assert_eq!(function_names(&analysis), ["operator Note", "after"]);
    let conversion = &analysis.facts.functions[0];
    assert_eq!(conversion.return_type, Some("Note"));
    assert!(conversion.exported() && conversion.signature_forced);
    assert_eq!(callees(&analysis), ["read"]);
    let private = run_clean(
        "class Box { operator int() const; };\nBox::operator int() const { return 1; }\n",
    );
    assert_eq!(function_names(&private), ["operator int"]);
    assert!(!private.facts.functions[0].exported());
    run_error("struct Note {}; struct Card { operator Note() const };");
}

#[test]
fn instantiation_markers_and_macro_class_names_do_not_invent_functions() {
    let source = "#define TYPE_FOR(a,b) Tag\nclass TYPE_FOR(Left, Right);\n#define ABI_TAG\ntemplate<int I> int next(int x) { return x + I; }\ntemplate int ABI_TAG next<2>(int);\n";
    let analysis = run_clean(source);
    assert_eq!(function_names(&analysis), ["next"]);
    assert!(analysis.facts.calls.is_empty());
    run_error("#define TYPE_FOR(a,b) Tag\nclass TYPE_FOR(Left, Right;\n");
    run_error(
        "#define ABI_TAG\ntemplate<int I> int next(int x) { return x; }\ntemplate int ABI_TAG next<2>(int)\n",
    );
}

#[test]
fn alternative_namespaces_keep_static_prototypes_inside_the_shared_body() {
    let source = "#if FIRST\nnamespace Outer::Left\n#else\nnamespace Outer::Right\n#endif\n{ static int adjust(int); int adjust(int x) { return x; } }\nint adjust(int x) { return x + 1; }\n";
    let analysis = run_clean(source);
    assert_eq!(function_names(&analysis), ["adjust", "adjust"]);
    assert!(!analysis.facts.functions[0].exported());
    assert!(analysis.facts.functions[1].exported());
    run_error("#ifdef FAST\n#else\nnamespace Other\n#endif\n{ int f() { return 1; } }\n");
    run_error(
        "#ifdef FAST\nnamespace Main\n#else\nnamespace Other\n#endif\n{ int f() { return 1; }\n",
    );
}

#[test]
fn guarded_signatures_share_one_function_and_one_forwarded_call() {
    let analysis = run_clean(concat!(
        "int send(bool, bool);\n",
        "#ifdef FAST\n",
        "inline int forward(bool preview, bool commit)\n",
        "#elif defined(SMALL)\n",
        "int forward(bool preview,bool commit)\n",
        "#else\n",
        "int forward(bool preview, /* mode */ bool commit)\n",
        "#endif\n",
        "{ return send(preview, commit); }\n",
    ));
    assert_eq!(function_names(&analysis), ["forward"]);
    assert_eq!(callees(&analysis), ["send"]);
    let function = &analysis.facts.functions[0];
    assert!(function.actionable_api());
    assert_eq!((function.pos.line, function.end_line), (3, 9));
    assert_eq!(function.return_type, Some("int"));
    assert_eq!(function.sole_call, Some(0));
    let params: Vec<_> = function.params.iter().map(|p| (p.name, p.ty)).collect();
    assert_eq!(
        params,
        [("preview", Some("bool")), ("commit", Some("bool"))]
    );
}

#[test]
fn guarded_macros_leave_the_shared_block_in_the_enclosing_function() {
    let analysis = run_clean(concat!(
        "#define ENTER() if (true)\n",
        "#define ALSO_ENTER() if (true)\n",
        "void work();\n",
        "void f() {\n",
        "#ifdef X\n",
        "ENTER()\n",
        "#else\n",
        "ALSO_ENTER()\n",
        "#endif\n",
        "{ work(); }\n",
        "}\n",
    ));
    assert_eq!(function_names(&analysis), ["f"]);
    assert_eq!(callees(&analysis), ["work"]);
}

#[test]
fn guarded_switch_labels_keep_each_case_call_in_its_enclosing_function() {
    let analysis = run_clean(concat!(
        "int shared(); int first(); int second();\n",
        "int enabled(); int fallback(); int miss();\n",
        "int grouped(int x) { switch (x) {\n",
        "case 0:\n",
        "#ifdef X\n",
        "case 1:\n",
        "#endif\n",
        "case 2: return shared();\n",
        "default: return miss(); } }\n",
        "int braced(int x) { switch (x) {\n",
        "case 0: { return first(); }\n",
        "#ifdef X\n",
        "case 1: { return second(); }\n",
        "#endif\n",
        "default: return miss(); } }\n",
        "int alternatives(int x) { switch (x) {\n",
        "case 0:\n",
        "#if X\n",
        "case 1: return enabled();\n",
        "#else\n",
        "case 2: return fallback();\n",
        "#endif\n",
        "default: return miss(); } }\n",
    ));
    assert_eq!(
        function_names(&analysis),
        ["grouped", "braced", "alternatives"]
    );
    let calls: Vec<_> = analysis
        .facts
        .calls
        .iter()
        .map(|call| {
            let owner = analysis
                .facts
                .functions
                .iter()
                .find(|f| (f.body_start_byte..f.end_byte).contains(&call.pos.byte))
                .expect("each switch call belongs to a function body");
            (owner.name, call.callee)
        })
        .collect();
    assert_eq!(
        calls,
        [
            ("grouped", "shared"),
            ("grouped", "miss"),
            ("braced", "first"),
            ("braced", "second"),
            ("braced", "miss"),
            ("alternatives", "enabled"),
            ("alternatives", "fallback"),
            ("alternatives", "miss"),
        ]
    );
}

#[test]
fn guarded_switch_labels_require_a_colon_and_a_matching_endif() {
    run_error(concat!(
        "int f(int x) { switch (x) {\n",
        "case 0:\n#ifdef X\ncase 1 return 2;\n#endif\n",
        "default: return 3; } }\n",
    ));
    run_error(concat!(
        "int f(int x) { switch (x) {\n",
        "case 0:\n#if X\ncase 1: return 2;\n#else\ncase 2: return 4;\n",
        "default: return 3; } }\n",
    ));
}

#[test]
fn split_case_values_share_one_function_and_one_body_call() {
    let cases = [
        concat!(
            "int g(); int f(int x){switch(x){case\n",
            "#ifdef X\n1\n#else\n2\n#endif\n",
            ":return g();default:return 0;}}\n",
        ),
        concat!(
            "int g(); int f(int x) { switch (x) {\n",
            "case\n#if X\n1\n#elif Y\n2\n#else\n3\n#endif\n",
            ": return g();\ndefault: return 0; } }\n",
        ),
        concat!(
            "int g(); int f(int x) { switch (x) {\n",
            "case\n#ifdef X\n1\n#else\n2\n#endif\n",
            ": case 3: return g();\ndefault: return 0; } }\n",
        ),
        concat!(
            "int g(); int f(int x) { switch (x) { case 0: switch (x) {\n",
            "case\n#ifdef X\n1\n#else\n2\n#endif\n",
            ": return g();\ndefault: return 0; }\n",
            "default: return 0; } }\n",
        ),
    ];
    for source in cases {
        let analysis = run_clean(source);
        assert_eq!(function_names(&analysis), ["f"]);
        assert_eq!(callees(&analysis), ["g"]);
    }
}

#[test]
fn split_case_values_require_a_value_in_every_arm_a_colon_and_an_endif() {
    run_error(concat!(
        "int g(); int f(int x) { switch (x) {\n",
        "case\n#ifdef X\n1\n#else\n#endif\n",
        ": return g();\ndefault: return 0; } }\n",
    ));
    run_error(concat!(
        "int g(); int f(int x) { switch (x) {\n",
        "case\n#if X\n1\n#elif Y\n#else\n3\n#endif\n",
        ": return g();\ndefault: return 0; } }\n",
    ));
    run_error(concat!(
        "int g(); int f(int x) { switch (x) {\n",
        "case\n#ifdef X\n1\n#else\n2\n#endif\n",
        "return g();\ndefault: return 0; } }\n",
    ));
    run_error(concat!(
        "int g(); int f(int x) { switch (x) {\n",
        "case\n#ifdef X\n1\n#else\n2\n",
        ": return g();\ndefault: return 0; } }\n",
    ));
}

#[test]
fn guarded_operators_and_qualified_members_keep_their_constraints() {
    let analysis = run_clean(concat!(
        "struct A { int x; private: int *get(bool); };\n",
        "#if defined(X)\n",
        "bool operator<(const A& a, const A& b)\n",
        "#else\n",
        "bool operator<(const A& a, const A& b)\n",
        "#endif\n",
        "{ return a.x < b.x; }\n",
        "#ifndef X\n",
        "int *A::get(bool first)\n",
        "#else\n",
        "int *A::get(bool first)\n",
        "#endif\n",
        "{ return first ? &x : nullptr; }\n",
    ));
    assert_eq!(function_names(&analysis), ["operator<", "get"]);
    let operator = &analysis.facts.functions[0];
    assert!(operator.signature_forced);
    assert_eq!(operator.params.len(), 2);
    let member = &analysis.facts.functions[1];
    assert!(member.is_method && !member.exported());
    assert_eq!(member.return_type, Some("int *"));
    assert_eq!(member.params[0].name, "first");
}

#[test]
fn guarded_linkage_and_test_regions_end_at_the_shared_body() {
    let analysis = run_clean(concat!(
        "#ifdef X\nstatic void helper()\n#else\nstatic void helper()\n#endif\n{}\n",
        "#if defined(X)\nvoid TEST()\n#else\nvoid TEST()\n#endif\n{ helper(); }\n",
        "void after() {}\n",
    ));
    assert_eq!(function_names(&analysis), ["helper", "TEST", "after"]);
    assert!(!analysis.facts.functions[0].exported());
    assert!(analysis.facts.functions[1].in_test);
    assert_eq!(analysis.facts.role_at(12), CodeRole::Test);
    assert_eq!(analysis.facts.role_at(13), CodeRole::Library);
}

#[test]
fn guarded_signatures_do_not_invent_an_api_for_a_conflicting_arm_or_an_object() {
    for alternate in [
        "int other(bool x)",
        "int choose(int x)",
        "int choose(bool y)",
        "static int choose(bool x)",
        "long choose(bool x)",
    ] {
        let source = format!(
            "#ifdef X\nint choose(bool x)\n#elif defined(Y)\n{alternate}\n\
             #else\nint choose(bool x)\n#endif\n{{ return 0; }}\n"
        );
        assert!(run_clean(&source).facts.functions.is_empty(), "{source}");
    }
    let different_pointees = run_clean(concat!(
        "#ifdef X\nconst int *read(bool x)\n#else\nint *read(bool x)\n#endif\n",
        "{ return nullptr; }\n",
    ));
    assert!(different_pointees.facts.functions.is_empty());
    for object in ["int value", "int (*callback)(bool)"] {
        let source = format!("#ifdef X\n{object}\n#else\n{object}\n#endif\n{{}};\n");
        assert!(run_clean(&source).facts.functions.is_empty(), "{source}");
    }
}

#[test]
fn member_constraints_belong_to_the_declared_method_not_its_neighbors_or_defaults() {
    let analysis = run_clean(concat!(
        "struct Base { virtual int *first(), *last(); };\n",
        "struct Child : Base {\n",
        "  int *first() override, *second();\n",
        "  int normal(), *last() final;\n",
        "  int local(int n = []{ struct Tag final {}; return 1; }());\n",
        "};\n",
        "int *Base::first() { return nullptr; }\n",
        "int *Base::last() { return nullptr; }\n",
        "int *Child::first() { return nullptr; }\n",
        "int *Child::second() { return nullptr; }\n",
        "int Child::normal() { return 0; }\n",
        "int *Child::last() { return nullptr; }\n",
        "int Child::local(int n) { return n; }\n",
    ));
    let methods: Vec<_> = analysis
        .facts
        .functions
        .iter()
        .filter(|f| f.is_method && !f.name.is_empty())
        .map(|f| (f.name, f.signature_forced))
        .collect();
    assert_eq!(
        methods,
        [
            ("first", true),
            ("last", true),
            ("first", true),
            ("second", false),
            ("normal", false),
            ("last", true),
            ("local", false),
        ]
    );
}

#[test]
fn has_include_with_angle_brackets_parses() {
    let analysis = run_clean("#if __has_include(<endian.h>)\nint a;\n#endif\n");
    assert!(
        analysis.facts.functions.is_empty(),
        "has_include with angle brackets records no functions: {:?}",
        analysis.facts.functions
    );
    assert_eq!(callees(&analysis), ["__has_include"]);
}

#[test]
fn has_include_with_quotes_and_attribute_checks_parse() {
    let analysis = run_clean(concat!(
        "#if __has_include(\"missing.h\") || __has_cpp_attribute(nodiscard) >= 201603\n",
        "int c;\n",
        "#endif\n",
        "#if defined(__has_attribute) && __has_attribute(noreturn)\n",
        "int b;\n",
        "#endif\n",
    ));
    assert!(
        analysis.facts.functions.is_empty(),
        "has_include with quotes records no functions: {:?}",
        analysis.facts.functions
    );
    assert_eq!(
        callees(&analysis),
        ["__has_include", "__has_cpp_attribute", "__has_attribute"]
    );
}

#[test]
fn has_cpp_attribute_with_a_scoped_name_parses() {
    let analysis = run_clean("#if __has_cpp_attribute(clang::fallthrough)\nint d;\n#endif\n");
    assert_eq!(callees(&analysis), ["__has_cpp_attribute"]);
}

#[test]
fn has_embed_and_has_warning_with_strings_parse() {
    let analysis = run_clean(
        "#if __has_embed(\"data.bin\")\nint e;\n#endif\n#if __has_warning(\"-Wdeprecated\")\nint f;\n#endif\n",
    );
    assert!(
        analysis.facts.functions.is_empty(),
        "has_embed and has_warning record no functions: {:?}",
        analysis.facts.functions
    );
    assert_eq!(callees(&analysis), ["__has_embed", "__has_warning"]);
}

#[test]
fn an_unclosed_has_include_still_reports_a_parse_error() {
    run_error("#if __has_include(<a.h>\n#endif\n");
}

#[test]
fn an_unnamed_enum_with_a_fixed_base_parses() {
    let analysis = run_clean("enum : unsigned short {A=2};\nvoid f() {}\n");
    assert_eq!(function_names(&analysis), ["f"]);
}

#[test]
fn a_named_enum_with_a_base_still_parses() {
    let analysis = run_clean("enum class E : int {A};\nvoid f() {}\n");
    assert_eq!(function_names(&analysis), ["f"]);
}

#[test]
fn unnamed_bitfields_parse() {
    let analysis = run_clean("struct S{unsigned:0; int x;};\nint size(S *p) { return p->x; }\n");
    assert_eq!(function_names(&analysis), ["size"]);
}

#[test]
fn a_named_bitfield_still_parses() {
    let analysis = run_clean("struct T{int a:3; int b:2;};\nvoid f() {}\n");
    assert_eq!(function_names(&analysis), ["f"]);
}

#[test]
fn a_bitfield_with_a_braced_default_member_init_parses() {
    let analysis = run_clean("struct S{int m:3{0};};\nvoid f() {}\n");
    assert_eq!(function_names(&analysis), ["f"]);
}

#[test]
fn a_member_access_initializer_in_a_declaration_parses() {
    let source = concat!(
        "struct T { int get() const; int x; };\n",
        "void f(T v) {\n",
        "  const int& r(v.get());\n",
        "  int* p(v.get());\n",
        "}\n",
    );
    let analysis = run_clean(source);
    assert_eq!(function_names(&analysis), ["f"]);
    assert_eq!(callees(&analysis), ["v.get", "v.get"]);
}

#[test]
fn a_plain_initializer_with_member_access_still_parses() {
    let analysis = run_clean("struct T { int get() const; };\nvoid f(T v) { int x(v.get()); }\n");
    assert_eq!(function_names(&analysis), ["f"]);
    assert_eq!(callees(&analysis), ["v.get"]);
}

#[test]
fn explicit_class_template_instantiation_parses() {
    let source = concat!(
        "template <class T> struct C { T t; };\n",
        "template class C<int>;\n",
        "extern template class C<long>;\n",
        "template struct C<char>;\n",
    );
    let analysis = run_clean(source);
    assert!(
        analysis.facts.functions.is_empty(),
        "instantiations are not definitions: {:?}",
        function_names(&analysis)
    );
}

#[test]
fn explicit_function_instantiation_still_parses() {
    let analysis = run_clean("template <class T> void g(T) {}\ntemplate void g<int>(int);\n");
    assert_eq!(function_names(&analysis), ["g"]);
}

#[test]
fn operator_calls_through_member_access_parse() {
    let source = concat!(
        "struct X { bool equals(const X&) const; };\n",
        "void f(X x, X *px) {\n",
        "  x.operator==(x);\n",
        "  px->operator()(1);\n",
        "}\n",
    );
    let analysis = run_clean(source);
    assert_eq!(function_names(&analysis), ["f"]);
    assert_eq!(callees(&analysis), ["x.operator==", "px->operator()"]);
}

#[test]
fn pointer_to_member_access_parses_without_a_call() {
    let source = concat!(
        "struct F { int field; };\n",
        "void f(F *config, int F::*fieldp) { config->*fieldp; }\n",
    );
    let analysis = run_clean(source);
    assert_eq!(function_names(&analysis), ["f"]);
    assert!(
        analysis.facts.calls.is_empty(),
        "a bare `->*` access is not a call"
    );
}

#[test]
fn a_plain_member_call_still_parses() {
    let analysis = run_clean("void f(X x) { x.foo(1); }\n");
    assert_eq!(callees(&analysis), ["x.foo"]);
}

#[test]
fn a_braced_default_argument_parses() {
    let analysis = run_clean("void f(int x={}) {}\nvoid h(int y = {3}) {}\n");
    assert_eq!(function_names(&analysis), ["f", "h"]);
    let f = &analysis.facts.functions[0];
    assert_eq!(f.params.len(), 1, "one parameter with a default");
}

#[test]
fn array_new_of_pointers_parses() {
    let analysis = run_clean("void f(int n) {\n  int **p = new int*[n];\n  delete[] p;\n}\n");
    assert_eq!(function_names(&analysis), ["f"]);
    assert_eq!(
        callees(&analysis),
        ["int"],
        "the allocation still reads as a `new` of `int`"
    );
}

#[test]
fn plain_array_new_still_parses() {
    let analysis = run_clean("void f(int n) {\n  int *p = new int[n];\n  delete[] p;\n}\n");
    assert_eq!(callees(&analysis), ["int"]);
}

#[test]
fn a_deleted_free_operator_parses_like_a_deleted_member() {
    // A body-less definition yields no function fact, exactly like an in-class
    // `= delete;` member. What matters is that `delete` is not misread as a
    // delete-expression call and the file parses.
    let analysis = run_clean("struct A{}; struct B{};\nbool operator==(A a,B b)=delete;\n");
    assert!(
        analysis.facts.functions.is_empty(),
        "deleted free operator records no functions: {:?}",
        analysis.facts.functions
    );
    assert!(
        analysis.facts.calls.is_empty(),
        "`= delete` is not a call: {:?}",
        callees(&analysis)
    );
}

#[test]
fn a_defaulted_friend_operator_still_parses() {
    let analysis = run_clean("struct S { friend bool operator==(S,S) = default; };\n");
    assert!(
        analysis.facts.functions.is_empty(),
        "defaulted friend operator records no functions: {:?}",
        analysis.facts.functions
    );
}

#[test]
fn a_functional_cast_to_a_dependent_type_parses_as_an_argument() {
    let source = concat!(
        "void g(...);\n",
        "template <class S> void f() { g(typename S::First()); }\n",
    );
    let analysis = run_clean(source);
    assert_eq!(function_names(&analysis), ["f"]);
    assert_eq!(callees(&analysis), ["g", "typename S::First"]);
}

#[test]
fn a_braced_dependent_type_parses_as_an_initializer() {
    let analysis = run_clean("template <class S> void h() { auto x = typename S::First{}; }\n");
    assert_eq!(function_names(&analysis), ["h"]);
}

#[test]
fn a_bitfield_without_a_width_still_reports_a_parse_error() {
    run_error("struct S { int : ; };\n");
}

#[test]
fn an_enum_base_without_a_type_still_reports_a_parse_error() {
    run_error("enum : {A};\n");
}

#[test]
fn a_missing_semicolon_after_delete_still_reports_a_parse_error() {
    run_error("bool operator==(A a, B b) = delete\n");
}

#[test]
fn call_operand_beside_signed_number_parses() {
    // Same lex regression as C: `f(1)-1` read `-1` as a signed literal in
    // states shared with macro_argument_list. number_literal is unsigned.
    let analysis = run_clean(concat!(
        "int f(int);\n",
        "int h(void) {\n",
        "  int x = f(1) - 1;\n",
        "  int y = f(1)-1;\n",
        "  int z = f(-1);\n",
        "  int w = x - 1;\n",
        "  return f(1) + 1;\n",
        "}\n",
    ));
    assert!(analysis.parse_error.is_none());
}

// GNU extended asm with fused `::` sections (`::: "memory"`).
#[test]
fn gnu_asm_fused_sections_parse() {
    run_clean(concat!(
        "void f(void) {\n",
        "  __asm__ volatile(\"b code\" ::: \"memory\");\n",
        "  int out, in = 1;\n",
        "  __asm__(\"mov %0, %1\" : \"=r\"(out) : \"r\"(in) : \"r0\");\n",
        "  __asm__ volatile(\"x\" :: \"i\"(in), \"j\"(out) : \"m1\", \"m2\");\n",
        "}\n",
    ));
}

// Fused `::::` opens the goto-label section: labels emit under a
// `gnu_asm_goto_list` node like the structured `:`-led branch, and only
// bare identifiers are allowed there.
#[test]
fn gnu_asm_fused_goto_labels_parse() {
    let source = concat!(
        "void f(void) {\n",
        "  __asm__ goto(\"j\" :::: done, fail);\n",
        "done:\n  return;\nfail:\n  return;\n",
        "}\n",
    );
    let tree = parse_raw(source);
    let sexp = tree.root_node().to_sexp();
    assert!(
        !tree.root_node().has_error() && !sexp.contains("MISSING"),
        "must parse clean, sexp: {sexp}"
    );
    assert!(
        sexp.contains("gnu_asm_goto_list"),
        "fused goto labels must emit gnu_asm_goto_list, sexp: {sexp}"
    );
    // A fifth section can't parse: `code : out : in : clob : goto` is
    // already four colons — `::` after clobbers must error.
    let bad = "void f(void) {\n  __asm__(\"x\" : \"o\"(a) : \"i\"(b) : \"m\" : l : e);\n}\n";
    run_error(bad);
    // Same bound fused: `::` + `:` + `::` is five separators.
    let bad_fused = "void f(void) {\n  __asm__ goto(\"x\" :: \"i\"(a) : \"m\" :: done);\n}\n";
    run_error(bad_fused);
}

// Fused middle sections take the operand|clobber-string union: raw
// `R"..."` and concatenated `R"a" "b"` clobbers parse, and sections carry
// the upstream field names (`input_operands`, `clobbers`, `goto_labels`).
#[test]
fn gnu_asm_fused_clobber_strings_and_fields() {
    let language: tree_sitter::Language = tree_sitter_cpp::LANGUAGE.into();
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&language).expect("cpp language loads");
    let source = concat!(
        "void f(void) {\n",
        "  __asm__ goto(\"\" : : \"r\"(*x) :: done);\n",
        "  __asm__ goto(\"x\" :: \"i\"(a) : \"memory\" : done);\n",
        "  __asm__(\"x\" ::: R\"(memory)\" \"sync\");\n",
        "done:\n  return;\n",
        "}\n",
    );
    let tree = parser.parse(source, None).expect("parser returns a tree");
    let sexp = tree.root_node().to_sexp();
    assert!(
        !tree.root_node().has_error() && !sexp.contains("MISSING"),
        "must parse clean, sexp: {sexp}"
    );
    assert!(
        sexp.contains("raw_string_literal") && sexp.contains("concatenated_string"),
        "raw + concatenated clobbers must parse, sexp: {sexp}"
    );
    let root = tree.root_node();
    let mut found_input = false;
    let mut found_clobber = false;
    let mut found_goto = false;
    // Field names live on the goto-list and the `::`-led section items.
    let mut stack = vec![root];
    while let Some(n) = stack.pop() {
        for i in 0..n.child_count() {
            let c = n.child(i).unwrap();
            if let Some(field) = n.field_name_for_child(i) {
                found_input |= field == "input_operands";
                found_clobber |= field == "clobbers";
                found_goto |= field == "goto_labels";
            }
            stack.push(c);
        }
    }
    assert!(
        found_input && found_clobber && found_goto,
        "fused sections must emit input_operands/clobbers/goto_labels fields"
    );
}

// `IDENT {` opens a braced temporary (`T{}.m()`, `T{arg} << x`), never a
// macro — the braced-init read must win at statement start.
#[test]
fn braced_temporary_statements_parse() {
    run_clean(concat!(
        "int main() {\n",
        "  erase_fixture{}.test_case_erase_one();\n",
        "  OStream{&buf} << \"text\";\n",
        "  alloc_checker{0}, call_fn(0);\n",
        "}\n",
    ));
}

// `NAME { stmts };` is a statement-block macro (`ON_SCOPE_EXIT { f(); };`),
// not a braced temporary — the `_macro_braced_open` external token claims
// `{` when the region contains a `;` or opens with a statement keyword.
#[test]
fn macro_braced_statements_parse() {
    for source in [
        "void f(void) {\n  ON_SCOPE_EXIT { cleanup(); };\n}\n",
        "void f(void) {\n  if (cond) ON_SCOPE_EXIT { g(); };\n}\n",
        "ON_SCOPE_EXIT{g();};\n",
        "void f(void) {\n  lower_name { g(); };\n}\n",
        // `1'000`: a digit separator must not hide the `;` from the probe.
        "void f(void) {\n  MACRO { x = 1'000; };\n}\n",
        // Keyword-led bodies open a block even without a `;` inside.
        "void f(void) {\n  ON_SCOPE_EXIT { if (ready) {} };\n}\n",
        "void f(void) {\n  GUARD { return; };\n}\n",
        // `[[attribute]]` can't be a lambda capture; the block after it
        // is real macro body (reads as macro_braced_declaration — the
        // attributed member shape is the declaration one).
        "void f(void) {\n  MACRO { [[likely]] { f(); } }\n}\n",
        // `Rif` is an identifier, `R\"...\"`/`u8R\"...\"` are raw strings;
        // their `;`s are literal content.
        "void f(void) {\n  MACRO { int Rif = R\"delim(a;b)delim\"; auto s = u8R\"xy(y;x)xy\"; }\n}\n",
        // Multi-char character constants hide nothing from the probe.
        "void f(void) {\n  MACRO { int q = 'A;' + '}x' + 1'000; }\n}\n",
    ] {
        let language: tree_sitter::Language = tree_sitter_cpp::LANGUAGE.into();
        let mut parser = tree_sitter::Parser::new();
        parser.set_language(&language).expect("cpp language loads");
        let tree = parser.parse(source, None).expect("parser returns a tree");
        let sexp = tree.root_node().to_sexp();
        assert!(
            !tree.root_node().has_error() && !sexp.contains("MISSING"),
            "must parse clean, sexp: {sexp}"
        );
        assert!(
            sexp.contains("macro_braced"),
            "must claim a macro_braced node, sexp: {sexp}"
        );
    }
}

// Braced temporaries stay initializer lists even when the braces hold
// tricky content: lambdas (`Widget{[&]{init();}}`) and raw strings whose
// bodies contain `;`/`"` (`R"x(a "b" ; c)x"`).
#[test]
fn braced_temporary_with_lambda_or_raw_string_stays_init() {
    for source in [
        "void f(void) {\n  Widget w{[&]{init();}};\n}\n",
        "void f(void) {\n  auto w = Widget{R\"x(a \"b\" ; c)x\"};\n}\n",
        // `const` inside `sizeof` is not statement evidence.
        "void f(void) {\n  T t{sizeof(const int)};\n}\n",
        // A `,` inside lambda parameters doesn't drop the lambda flag,
        // so `mutable`'s own keyword check can't fire.
        "void f(void) {\n  Widget w{[&](int a, int b) mutable {init();}};\n}\n",
        // Statement-start braced temporary with a member call.
        "void f(void) {\n  Widget{[&]{init();}}.run();\n}\n",
    ] {
        let language: tree_sitter::Language = tree_sitter_cpp::LANGUAGE.into();
        let mut parser = tree_sitter::Parser::new();
        parser.set_language(&language).expect("cpp language loads");
        let tree = parser.parse(source, None).expect("parser returns a tree");
        let sexp = tree.root_node().to_sexp();
        assert!(
            !tree.root_node().has_error() && !sexp.contains("MISSING"),
            "must parse clean, sexp: {sexp}"
        );
        assert!(
            !sexp.contains("macro_braced_statement"),
            "must stay an initializer, sexp: {sexp}"
        );
    }
}

#[test]
fn cv_stdcall_function_pointer_typedef_and_variants_parse() {
    run_clean("IppStatus (CV_STDCALL* g_cb)(int);\n");
    let analysis = run_clean(concat!(
        "typedef IppStatus (CV_STDCALL* ippiGeneralFunc)(const void* pSrc, int srcStep, void* pDst, int dstStep, IppiSize roiSize);\n",
        "typedef IppStatus (CV_STDCALL *ippiSpacedFunc)(int);\n",
        "static int (CV_STDCALL* callback)(int);\n",
        "IppStatus CV_STDCALL direct_call(int x) { return x; }\n",
        "int invoke(ippiGeneralFunc fn, const void* s, void* d, IppiSize sz) { return fn(s, 0, d, 0, sz); }\n",
    ));
    assert_eq!(function_names(&analysis), ["direct_call", "invoke"]);
    assert_eq!(callees(&analysis), ["fn"]);

    let language: tree_sitter::Language = tree_sitter_cpp::LANGUAGE.into();
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&language).expect("cpp language loads");
    let source =
        "typedef IppStatus (CV_STDCALL* ippiGeneralFunc)(const void* pSrc, int srcStep);\n";
    let tree = parser.parse(source, None).expect("parser returns a tree");
    let sexp = tree.root_node().to_sexp();
    assert!(
        !tree.root_node().has_error() && !sexp.contains("MISSING"),
        "must parse clean, sexp: {sexp}"
    );
    assert!(
        sexp.contains("(macro_attribute)"),
        "CV_STDCALL must emit macro_attribute, sexp: {sexp}"
    );
}

#[test]
fn cv_stdcall_does_not_change_ordinary_function_pointer_typedef() {
    let source = "typedef int (*PlainFn)(int);\nvoid cleanup(int* p) { delete [] p; }\n";
    let analysis = run_clean(source);
    assert_eq!(function_names(&analysis), ["cleanup"]);

    let language: tree_sitter::Language = tree_sitter_cpp::LANGUAGE.into();
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&language).expect("cpp language loads");
    let tree = parser.parse(source, None).expect("parser returns a tree");
    let sexp = tree.root_node().to_sexp();
    assert!(
        !tree.root_node().has_error() && !sexp.contains("MISSING"),
        "must parse clean, sexp: {sexp}"
    );
    assert!(
        !sexp.contains("macro_attribute"),
        "an ordinary function pointer must not emit macro_attribute, sexp: {sexp}"
    );
}

#[test]
fn static_macro_declarations_do_not_invent_a_function_or_a_call() {
    let analysis = run_clean(concat!(
        "#define TABLE(kind, name) const struct kind name\n",
        "struct entry { int key; };\n",
        "TABLE(entry, other) = { .key = 2 };\n",
        "namespace store {\n",
        "static TABLE(entry, first) = { .key = 1 };\n",
        "static TABLE(entry, second) = {};\n",
        "#define DEFINE_SLOTS(name, count) int name[count]\n",
        "static DEFINE_SLOTS(slots, 9);\n",
        "#define DECLARE(type, name) type name\n",
        "static thread_local DECLARE(int, delta);\n",
        "static DECLARE(int, scale){2};\n",
        "static DECLARE(int, weights)[2] = {1, 2};\n",
        "void sink(int);\n",
        "int use_storage() { const static DECLARE(int, index) = 0; sink(first.key + slots[index]); return slots[index] + delta; }\n",
        "namespace tags { struct Id { int value; }; }\n",
        "static tags::DECLARE(Id, current){1};\n",
        "}\n",
    ));
    assert_eq!(function_names(&analysis), ["use_storage"]);
    assert_eq!(callees(&analysis), ["sink"]);
    run_error("TABLE(entry, broken) = ;");
    run_error("namespace store { static DECLARE(int, rate) = ; }");
    run_error("static DECLARE(int, slots)[3 = {1};");
    run_error(concat!(
        "#define TABLE(kind, name) const struct kind name\n",
        "struct entry { int key; };\n",
        "static TABLE(entry, first) = ;\n",
    ));
    run_error(concat!(
        "#define TABLE(kind, name) const struct kind name\n",
        "struct entry { int key; };\n",
        "static TABLE(entry, first = { .key = 1 };\n",
    ));
    run_error(concat!(
        "#define DEFINE_SLOTS(name, count) int name[count]\n",
        "static DEFINE_SLOTS(slots, 9;\n",
    ));
}

#[test]
fn parenthesized_comma_after_assignment_in_if_init_statement_parses() {
    let analysis = run_clean(
        "bool call(int);\nint f() { if (int m{}; (m = 2, call(m))) return m; return 0; }\n",
    );
    assert_eq!(function_names(&analysis), ["f"]);
    assert_eq!(callees(&analysis), ["call"]);
    run_error("int f() { int n; return (n = 1,); }\n");
}

#[test]
fn using_alias_member_pointer_types_parse() {
    for source in [
        "using Field = int A::B::*;\n",
        "using Field = const int A::*;\n",
        "using Field = int * C::*;\n",
        "using Field = int C::* const;\n",
        "using MemberFn = int (C::*)(int);\n",
    ] {
        run_clean(&format!(
            "struct A {{ struct B {{}}; }}; struct C {{}};\n{source}"
        ));
    }
    let analysis = run_clean("void cleanup(int *p) { delete [] p; }\n");
    assert_eq!(function_names(&analysis), ["cleanup"]);
}

#[test]
fn using_alias_member_pointer_rejects_a_missing_class_and_a_named_declarator() {
    run_error("using Bad = int ::*;\n");
    run_error("using Bad = int C::*named;\n");
}

#[test]
fn calling_convention_macro_function_pointer_typedefs_parse() {
    let analysis = run_clean(concat!(
        "#define CUDAAPI\n",
        "#define STDMETHODCALLTYPE __stdcall\n",
        "typedef int (CUDAAPI *Cb)(int);\n",
        "typedef int (STDMETHODCALLTYPE *Scb)(int);\n",
        "typedef int (_stdcall *StdCb)(int);\n",
    ));
    assert!(
        analysis.facts.functions.is_empty(),
        "typedefs record no functions: {:?}",
        analysis.facts.functions
    );
    assert!(
        analysis.facts.calls.is_empty(),
        "typedefs record no calls: {:?}",
        callees(&analysis)
    );
}

#[test]
fn attribute_macro_before_a_qualified_method_preserves_the_method() {
    let analysis = run_clean(concat!(
        "#define LLVM_ATTRIBUTE_USED __attribute__((used))\n",
        "struct T { void f() const; };\n",
        "void LLVM_ATTRIBUTE_USED T::f() const {}\n",
    ));
    assert_eq!(function_names(&analysis), ["f"]);
    let method = &analysis.facts.functions[0];
    assert!(method.is_method, "qualified definition stays a method");
}

#[test]
fn windows_rpc_and_sal_parameters_parse_without_annotation_calls() {
    let analysis = run_clean(concat!(
        "#define __RPC_FAR\n",
        "#define _In_reads_(x)\n",
        "#define _COM_Outptr_\n",
        "#define STDMETHODCALLTYPE\n",
        "using HRESULT = int;\n",
        "HRESULT STDMETHODCALLTYPE f(_In_reads_(n) char **names, int n) { return n; }\n",
        "struct C { int STDMETHODCALLTYPE query(int n, _COM_Outptr_ void __RPC_FAR *__RPC_FAR *out) { return n; } };\n",
    ));
    assert_eq!(function_names(&analysis), ["f", "query"]);
    assert!(
        callees(&analysis).is_empty(),
        "SAL/RPC annotations are not calls: {:?}",
        callees(&analysis)
    );
    run_error(concat!(
        "#define __RPC_FAR\n",
        "#define _In_reads_(x)\n",
        "#define _COM_Outptr_\n",
        "#define STDMETHODCALLTYPE\n",
        "using HRESULT = int;\n",
        "HRESULT STDMETHODCALLTYPE f(_In_reads_(n) char **names, int n { return n; }\n",
    ));
}

#[test]
fn sal_byte_bound_is_not_a_call_while_a_real_bound_call_is() {
    let analysis = run_clean(concat!(
        "#define _In_reads_bytes_(x)\n",
        "#define _Out_writes_bytes_(x)\n",
        "typedef int __stdcall Handler(int);\n",
        "int bound() { return 0; }\n",
        "int transfer(_In_reads_bytes_(bound()) const char* src, _Out_writes_bytes_(bound()) char* dst, Handler* handler) { return handler != nullptr; }\n",
        "int caller() { return bound(); }\n",
    ));
    assert_eq!(function_names(&analysis), ["bound", "transfer", "caller"]);
    assert_eq!(callees(&analysis), ["bound"]);
    run_error(concat!(
        "#define _In_reads_bytes_(x)\n",
        "#define _Out_writes_bytes_(x)\n",
        "typedef int __stdcall Handler(int);\n",
        "int transfer(_In_reads_bytes_(bound()) const char* src, _Out_writes_bytes_(bound()) char* dst, Handler* handler { return 0; }\n",
    ));
}

#[test]
fn statement_macro_runs_do_not_consume_following_calls() {
    let source = concat!(
        "struct Result {};\nstruct Input { bool ready; };\nvoid check();\n",
        "Result compute(const Input & in) {\n",
        "#define STEP(T) if (in.ready) return {};\n",
        "STEP(Type0)\nSTEP(Type1)\nSTEP(Type2)\nSTEP(Type3)\nSTEP(Type4)\n",
        "#undef STEP\ncheck();\nreturn {};\n}\n",
    );
    let analysis = run_clean(source);
    assert_eq!(function_names(&analysis), ["compute"]);
    assert_eq!(callees(&analysis), ["check"]);
}

#[test]
fn callback_function_and_winapi_parameter_keep_exact_call() {
    let analysis = run_clean(
        "int CALLBACK(int v) { return v; }\nint caller(int WINAPI) { return CALLBACK(WINAPI); }\n",
    );
    assert_eq!(function_names(&analysis), ["CALLBACK", "caller"]);
    assert_eq!(
        analysis.facts.functions[1]
            .params
            .iter()
            .map(|p| p.name)
            .collect::<Vec<_>>(),
        ["WINAPI"]
    );
    assert_eq!(callees(&analysis), ["CALLBACK"]);
    let call = &analysis.facts.calls[0];
    assert_eq!(call.args.len(), 1);
    assert_eq!(
        call.args[0].shape,
        sloplint_core::facts::ArgShape::Ident("WINAPI")
    );
}

#[test]
fn sal_ternary_bounds_keep_params_and_sole_real_call() {
    let analysis = run_clean(concat!(
        "#define _Inout_updates_bytes_(x)\n",
        "#define _Out_writes_to_(x, y)\n",
        "int sink(int);\n",
        "int resize_copy(_Inout_updates_bytes_(n > 0 && n < 17 ? n+1 : 0) char* src, _Out_writes_to_(n, m) char* dst, int n, int m) { return sink(n); }\n",
    ));
    assert_eq!(function_names(&analysis), ["resize_copy"]);
    assert_eq!(
        analysis.facts.functions[0]
            .params
            .iter()
            .map(|p| p.name)
            .collect::<Vec<_>>(),
        ["src", "dst", "n", "m"]
    );
    assert_eq!(callees(&analysis), ["sink"]);
    assert_eq!(
        analysis.facts.calls[0].args[0].shape,
        sloplint_core::facts::ArgShape::Ident("n")
    );
}

#[test]
fn typeid_distinguishes_type_operands_from_calls() {
    let analysis = run_clean(concat!(
        "#include <typeinfo>\n",
        "namespace A { struct T {}; }\n",
        "int get();\n",
        "bool f(){return typeid(const A::T*) == typeid(get()) || typeid(1, get()) == typeid(A::T(*)(int));}\n",
    ));
    assert_eq!(function_names(&analysis), ["f"]);
    assert_eq!(callees(&analysis), ["get", "get"]);
    let wrapped = run_clean(concat!(
        "#include <typeinfo>\n",
        "#define KEY(x) (x)\n",
        "namespace A { struct T {}; }\n",
        "int get();\n",
        "bool check() {return KEY(typeid(get())) == typeid(A::T);}\n",
    ));
    assert_eq!(callees(&wrapped), ["KEY", "get"]);
}

#[test]
fn typeid_requires_a_complete_operand() {
    run_error("bool f(){return typeid() == typeid(int);}\n");
    run_error("bool f(){return typeid(1,) == typeid(int);}\n");
}

#[test]
fn tsa_guarded_by_after_declarator_is_not_a_call() {
    let analysis = run_clean(concat!(
        "#define TSA_GUARDED_BY(lock) __attribute__((guarded_by(lock)))\n",
        "struct Mutex { int value; };\n",
        "int touch();\n",
        "struct Holder {\n",
        "    Mutex mutex;\n",
        "    int counter TSA_GUARDED_BY(mutex);\n",
        "    bool ready TSA_GUARDED_BY(mutex) = false;\n",
        "    int a TSA_GUARDED_BY(mutex), b TSA_GUARDED_BY(mutex) = 1;\n",
        "    int c TSA_GUARDED_BY(mutex){2};\n",
        "    int *p TSA_GUARDED_BY(mutex);\n",
        "    int buf[2] TSA_GUARDED_BY(mutex) = {1, 2};\n",
        "    int seed TSA_GUARDED_BY(mutex) = touch();\n",
        "    int get() { return touch(); }\n",
        "};\n",
        "int main() { Holder holder{}; return holder.get(); }\n",
    ));
    assert_eq!(function_names(&analysis), ["get", "main"]);
    assert_eq!(callees(&analysis), ["touch", "touch", "holder.get"]);
    for field in [
        "int counter UNKNOWN_ANNOTATION(mutex);",
        "int counter TSA_GUARDED_BY;",
        "int counter TSA_GUARDED_BY(,);",
        "int counter TSA_GUARDED_BY(mutex, mutex);",
        "bool ready = false TSA_GUARDED_BY(mutex);",
        "int counter TSA_GUARDED_BY(mutex)",
    ] {
        run_error(&format!("struct Holder {{ int mutex; {field} }};\n"));
    }
}
