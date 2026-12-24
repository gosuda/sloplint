use sloplint_core::facts::{MutBinding, Visibility};
use sloplint_core::lang::Lang;

use super::support::run_clean;

fn check_cpp_functions(source: &str, expected: &[(&str, Visibility, bool, bool)]) {
    let analysis = run_clean(Lang::Cpp, "case.cpp", source);
    let found: Vec<_> = analysis
        .facts
        .functions
        .iter()
        .map(|f| (f.name, f.visibility, f.signature_forced, f.is_method))
        .collect();
    assert_eq!(found, expected, "{source}");
}

#[track_caller]
fn check_cpp_wrappers(source: &str, expected_lines: &[u32]) {
    let analysis = run_clean(Lang::Cpp, "case.cpp", source);
    assert!(!analysis.timed_out, "{source}");
    let mut config = sloplint_core::Config::default();
    config.project.strictness = sloplint_core::Strictness::Strict;
    let rules = sloplint_core::RuleSet::new(&config, &sloplint_core::RuleFilter::default())
        .expect("strict rules resolve");
    let lines: Vec<_> = rules
        .check_file(&analysis.facts)
        .into_iter()
        .filter(|finding| finding.rule.as_ref() == "slop/passthrough-wrapper")
        .map(|finding| {
            assert!(finding.message.starts_with("`run` "), "{}", finding.message);
            finding.line
        })
        .collect();
    assert_eq!(lines, expected_lines, "{source}");
}

#[test]
fn sibling_namespaces_do_not_hide_inline_or_qualified_wrappers() {
    check_cpp_wrappers(
        concat!(
            "namespace alpha {\n",
            "int impl(int x) { return x + 1; }\n",
            "struct Worker {\n",
            "  int run(int x) { return impl(x); }\n",
            "};\n}\n",
            "namespace beta {\n",
            "int impl(int x) { return x + 2; }\n",
            "struct Worker {\n",
            "  int run(int x) { return impl(x) + 1; }\n",
            "};\n}\n",
        ),
        &[4],
    );
    check_cpp_wrappers(
        concat!(
            "namespace alpha {\n",
            "int impl(int x) { return x + 1; }\n",
            "struct Worker { int run(int x); };\n}\n",
            "namespace beta {\n",
            "int impl(int x) { return x + 2; }\n",
            "struct Worker { int run(int x); };\n}\n",
            "int alpha::Worker::run(int x) { return alpha::impl(x); }\n",
            "int beta::Worker::run(int x) { return beta::impl(x) + 1; }\n",
        ),
        &[9],
    );
}

#[test]
fn repeated_definitions_share_an_owner_only_with_their_overloads() {
    check_cpp_wrappers(
        concat!(
            "int impl(int);\n",
            "namespace api::v1 { struct Worker {\n",
            "    int run(int x) { return impl(x); }\n",
            "    int run(double);\n",
            "}; }\n",
            "namespace api { int v1::Worker::run(double x) { return int(x); } }\n",
            "namespace api::v1 { struct Other { int run(int x) { return impl(x); } }; }\n",
            "int run(int x) { return impl(x); }\n",
        ),
        &[7, 8],
    );
}

#[test]
fn out_of_line_members_use_their_own_namespace_in_either_declaration_order() {
    let a = "namespace A { class W { virtual void tick(); virtual void reset(); }; }";
    let b = "namespace B { struct W { void tick(); void reset(); }; }";
    for (first, second) in [(a, b), (b, a)] {
        let source = format!(
            "{first}\n{second}\n\
             namespace A {{ void W::tick() {{}} }}\n\
             namespace B {{ void W::tick() {{}} }}\n\
             void A::W::reset() {{}}\n\
             void B::W::reset() {{}}\n"
        );
        check_cpp_functions(
            &source,
            &[
                ("tick", Visibility::Private, true, true),
                ("tick", Visibility::Exported, false, true),
                ("reset", Visibility::Private, true, true),
                ("reset", Visibility::Exported, false, true),
            ],
        );
    }
}

#[test]
fn nested_scopes_resolve_class_bodies_not_forwards_or_unrelated_names() {
    let source = "namespace A::N {
        class W;
        class W { virtual void tick(); virtual void reset(); };
        class W;
        struct Outer { class W { void tick(); }; };
    }
    namespace A { namespace N { void W::tick() {} } }
    namespace A { void N::W::reset() {} }
    void A::N::Outer::W::tick() {}
    namespace B::N { void W::tick() {} }
    void B::N::W::reset() {}";
    check_cpp_functions(
        source,
        &[
            ("tick", Visibility::Private, true, true),
            ("reset", Visibility::Private, true, true),
            ("tick", Visibility::Private, false, true),
            ("tick", Visibility::Exported, false, false),
            ("reset", Visibility::Exported, false, false),
        ],
    );
}

#[test]
fn qualifiers_can_start_at_an_enclosing_namespace() {
    let source = "namespace A {
        class W { virtual void tick(); };
        void A::W::tick() {}
    }
    namespace A::N {
        struct W { virtual void tick(); void reset(); };
        void A::N::W::tick() {}
        void N::W::reset() {}
    }";
    check_cpp_functions(
        source,
        &[
            ("tick", Visibility::Private, true, true),
            ("tick", Visibility::Exported, true, true),
            ("reset", Visibility::Exported, false, true),
        ],
    );
}

#[test]
fn only_visible_using_declarations_select_a_class() {
    for import in ["using namespace A;", "using A::W;"] {
        let source = format!(
            "namespace A {{ class W {{ virtual void before(), tick(), ambiguous(); }}; }}
             namespace B {{ struct W {{ void tick(), ambiguous(); }}; }}
             void W::before() {{}}
             {import}
             void W::tick() {{}}
             using namespace B;
             void W::ambiguous() {{}}"
        );
        check_cpp_functions(
            &source,
            &[
                ("before", Visibility::Exported, false, false),
                ("tick", Visibility::Private, true, true),
                ("ambiguous", Visibility::Exported, false, false),
            ],
        );
    }
}

#[test]
fn namespace_imports_follow_scope_across_reopenings() {
    let source = "namespace A::N { class W { virtual void tick(); }; }
    namespace A { using namespace N; }
    void W::tick() {}
    namespace A { void W::tick() {} }
    namespace B::N { class W { virtual void reset(); }; }
    using namespace B::N;
    namespace B { void W::reset() {} }";
    check_cpp_functions(
        source,
        &[
            ("tick", Visibility::Exported, false, false),
            ("tick", Visibility::Private, true, true),
            ("reset", Visibility::Private, true, true),
        ],
    );
}

#[test]
fn only_inline_namespaces_expose_members_to_the_parent() {
    let source = "namespace alpha {
        inline namespace current { class Worker { void process(); }; }
        namespace old { class Legacy { void process(); }; }
    }
    void alpha::Worker::process() {}
    void alpha::Legacy::process() {}";
    check_cpp_functions(
        source,
        &[
            ("process", Visibility::Private, false, true),
            ("process", Visibility::Exported, false, false),
        ],
    );
}

#[test]
fn implicit_namespaces_preserve_member_access_across_qualifiers() {
    let source = "namespace api {
        inline namespace v1 {
            inline namespace detail { class W { virtual void tick(); void reset(); }; }
        }
    }
    void api::W::tick() {}
    using namespace api;
    void W::reset() {}
    namespace { struct Local { virtual void run(); }; }
    void Local::run() {}";
    check_cpp_functions(
        source,
        &[
            ("tick", Visibility::Private, true, true),
            ("reset", Visibility::Private, false, true),
            ("run", Visibility::Private, true, true),
        ],
    );
}

#[test]
fn a_direct_class_takes_precedence_from_its_declaration() {
    let source = "namespace A { class W { virtual void tick(), reset(); }; }
    using namespace A;
    void W::tick() {}
    struct W { void reset(); };
    void W::reset() {}";
    check_cpp_functions(
        source,
        &[
            ("tick", Visibility::Private, true, true),
            ("reset", Visibility::Exported, false, true),
        ],
    );
}

#[test]
fn last_conditional_body_wins_over_other_bodies_and_forwards() {
    let source = "#if FIRST
    struct W { void tick(); };
    #else
    class W { virtual void tick(); };
    #endif
    class W;
    void W::tick() {}";
    check_cpp_functions(source, &[("tick", Visibility::Private, true, true)]);
}

#[test]
fn global_template_and_anonymous_class_scopes_stay_distinct() {
    let source = "class W { void tick(); };
    void W::tick() {}
    namespace A { template<typename T> struct W { virtual void tick(); }; }
    template<typename T> void A::W<T>::tick() {}
    namespace { struct W { virtual void tick(); }; void W::tick() {} }";
    check_cpp_functions(
        source,
        &[
            ("tick", Visibility::Private, false, true),
            ("tick", Visibility::Exported, true, true),
            ("tick", Visibility::Private, true, true),
        ],
    );
}

#[test]
fn a_qualified_method_pointer_only_hides_the_referenced_sibling() {
    check_cpp_wrappers(
        concat!(
            "int impl(int);\n",
            "namespace a { struct Worker { int run(int x) { return impl(x); } }; }\n",
            "namespace b { struct Worker { int run(int x) { return impl(x); } }; }\n",
            "void bind(int run) { auto method = &a::Worker::run; }\n",
        ),
        &[3],
    );
}

#[test]
fn an_unqualified_callback_resolves_in_its_namespace_but_a_capture_is_local() {
    check_cpp_wrappers(
        concat!(
            "int impl(int);\n",
            "namespace a { int run(int x) { return impl(x); } }\n",
            "namespace b { int run(int x) { return impl(x); } }\n",
            "namespace a { auto callback = run; }\n",
            "namespace b { int caller(int run) { auto f = [&] { return impl(run); }; return f(); } }\n",
        ),
        &[3],
    );
}

#[test]
fn free_overloads_in_reopened_namespaces_keep_their_own_twin_guard() {
    check_cpp_wrappers(
        concat!(
            "int impl(int);\n",
            "namespace a { int run(int x) { return impl(x); } }\n",
            "namespace b { int run(int x) { return impl(x); } }\n",
            "namespace a { int run(double x) { return 1; } }\n",
        ),
        &[3],
    );
}

#[test]
fn taking_a_free_functions_address_only_hides_the_resolved_wrapper() {
    check_cpp_wrappers(
        concat!(
            "int impl(int);\n",
            "namespace a { int run(int x) { return impl(x); } }\n",
            "namespace b { int run(int x) { return impl(x); } }\n",
            "namespace b { auto callback = &run; }\n",
        ),
        &[2],
    );
}

#[test]
fn a_read_where_a_base_class_could_supply_the_name_hides_every_twin() {
    for read in [
        "struct Derived : Base { void bind() { auto f = run; } };\n",
        "struct Derived : Base { void bind(); };\nvoid Derived::bind() { auto f = run; }\n",
        "struct Derived : Base { struct Inner { void bind() { auto f = run; } }; };\n",
    ] {
        let source = format!(
            "int impl(int);\nstruct Base {{ static int run(int x) {{ return impl(x); }} }};\nnamespace n {{\nint run(int x) {{ return impl(x); }}\n{read}}}\n"
        );
        check_cpp_wrappers(&source, &[]);
    }
    check_cpp_wrappers(
        concat!(
            "int impl(int);\n",
            "struct Base { static int run(int x) { return impl(x); } };\n",
            "namespace n {\n",
            "int run(int x) { return impl(x); }\n",
            "struct Plain { void bind() { auto f = run; } };\n",
            "}\n",
        ),
        &[2],
    );
}

fn with_cpp_bindings<R>(source: &str, read: impl FnOnce(&[MutBinding<'_>]) -> R) -> R {
    let analysis = run_clean(Lang::Cpp, "case.cpp", source);
    read(&analysis.facts.bindings)
}

fn named_all<'a>(found: &'a [MutBinding<'a>], name: &str) -> Vec<&'a MutBinding<'a>> {
    found
        .iter()
        .filter(|binding| binding.name == name)
        .collect()
}

#[test]
fn for_init_declaration_ends_with_the_loop() {
    let source = "void f(int n) {\n    int i = 0;\n    for (int i = 0; i < n; i++) {\n    }\n    i = 5;\n}\n";
    with_cpp_bindings(source, |found| {
        let is = named_all(found, "i");
        assert_eq!(
            is.len(),
            2,
            "loop header declares a fresh binding: {found:?}"
        );
        assert_eq!(
            (
                is[0].write_lines,
                is[0].first_write_line,
                is[0].last_write_line
            ),
            (1, 5, 5),
            "post-loop write lands on the outer binding, was 0 when the dead loop binding absorbed it: {found:?}"
        );
        assert_eq!(
            is[0].loop_depth, 0,
            "outer write sits outside any loop: {found:?}"
        );
        assert_eq!(
            (
                is[1].write_lines,
                is[1].first_write_line,
                is[1].last_write_line
            ),
            (1, 3, 3),
            "loop binding keeps only its own increment: {found:?}"
        );
        assert_eq!(
            is[1].loop_depth, 0,
            "loop increment sits at its own binding frame level, same as C: {found:?}"
        );
    });
}

#[test]
fn lambda_parameter_stops_the_write() {
    let source =
        "void f() {\n    int x = 0;\n    auto g = [&](int x) {\n        x = 1;\n    };\n}\n";
    with_cpp_bindings(source, |found| {
        let xs = named_all(found, "x");
        assert_eq!(
            xs.len(),
            1,
            "lambda parameter creates no binding: {found:?}"
        );
        assert_eq!(
            xs[0].write_lines, 0,
            "outer x is untouched, was 1 when it absorbed the line 4 parameter write: {found:?}"
        );
    });
}

#[test]
fn range_for_variable_stays_outside_outer_binding() {
    let source = "void f(std::vector<int> xs) {\n    int x = 0;\n    for (auto x : xs) {\n        x = 0;\n    }\n}\n";
    with_cpp_bindings(source, |found| {
        let xs = named_all(found, "x");
        assert_eq!(
            xs.len(),
            1,
            "range-for variable creates no binding: {found:?}"
        );
        assert_eq!(
            xs[0].write_lines, 0,
            "outer x is untouched, was 1 when it absorbed the line 4 loop write: {found:?}"
        );
        assert_eq!(
            xs[0].loop_depth, 0,
            "outer x carries no loop depth, was 1 from the misattributed loop write: {found:?}"
        );
    });
}

#[test]
fn catch_parameter_write_is_dropped() {
    let source =
        "void f() {\n    int e = 0;\n    try {\n    } catch (int e) {\n        e = 1;\n    }\n}\n";
    with_cpp_bindings(source, |found| {
        let es = named_all(found, "e");
        assert_eq!(es.len(), 1, "catch parameter creates no binding: {found:?}");
        assert_eq!(
            es[0].write_lines, 0,
            "outer e is untouched, was 1 when it absorbed the line 5 catch write: {found:?}"
        );
    });
}

#[test]
fn structured_binding_declares_each_name() {
    let source = "struct P { int x; int y; };\nvoid f() {\n    int a = 0;\n    P p{};\n    {\n        auto [a, b] = p;\n        a = 1;\n        b = 2;\n    }\n    a = 3;\n}\n";
    with_cpp_bindings(source, |found| {
        let as_ = named_all(found, "a");
        assert_eq!(
            as_.len(),
            2,
            "structured binding declares a fresh a, was 1 when the names were dropped: {found:?}"
        );
        assert_eq!(
            (as_[1].write_lines, as_[1].first_write_line),
            (1, 7),
            "inner a keeps only its own write: {found:?}"
        );
        let bs = named_all(found, "b");
        assert_eq!(bs.len(), 1, "structured binding declares b: {found:?}");
        assert_eq!(
            (
                bs[0].write_lines,
                bs[0].first_write_line,
                bs[0].last_write_line
            ),
            (1, 8, 8),
            "b records the line 8 write: {found:?}"
        );
        assert_eq!(
            (as_[0].write_lines, as_[0].last_write_line),
            (1, 10),
            "outer a keeps only the post-block write, was 2 ending at line 7: {found:?}"
        );
    });
}

#[test]
fn capture_write_without_parameter_reaches_outer() {
    let source = "void f() {\n    int x = 0;\n    auto g = [&]() {\n        x = 1;\n    };\n}\n";
    with_cpp_bindings(source, |found| {
        let xs = named_all(found, "x");
        assert_eq!(xs.len(), 1, "no shadowing parameter exists: {found:?}");
        assert_eq!(
            (
                xs[0].write_lines,
                xs[0].first_write_line,
                xs[0].last_write_line
            ),
            (1, 4, 4),
            "capture-by-reference write still reaches the outer binding: {found:?}"
        );
    });
}

#[test]
fn case_label_declaration_spans_later_cases() {
    let source = "void f(int k) {\n    switch (k) {\n    case 1:\n        int n = 0;\n        n = 1;\n        break;\n    case 2:\n        n = 2;\n        n = 3;\n        break;\n    }\n}\n";
    with_cpp_bindings(source, |found| {
        let ns = named_all(found, "n");
        assert_eq!(ns.len(), 1, "case declaration holds one binding: {found:?}");
        assert_eq!(
            (ns[0].pos.line, ns[0].write_lines, ns[0].first_write_line),
            (4, 3, 5),
            "later-case writes reach the case 1 binding, was 1 starting at line 5 when the case exit dropped them: {found:?}"
        );
        assert_eq!(
            ns[0].last_write_line, 9,
            "span ends at the second later-case write: {found:?}"
        );
    });
}

#[test]
fn braced_block_under_case_ends_with_its_block() {
    let source = "void f(int k) {\n    int n = 0;\n    switch (k) {\n    case 1: {\n        int n = 0;\n        n = 1;\n    }\n        break;\n    case 2:\n        n = 2;\n        break;\n    }\n}\n";
    with_cpp_bindings(source, |found| {
        let ns = named_all(found, "n");
        assert_eq!(
            ns.len(),
            2,
            "block and outer declarations stay separate: {found:?}"
        );
        assert_eq!(
            (ns[0].pos.line, ns[0].write_lines, ns[0].first_write_line),
            (2, 1, 10),
            "later-case write lands on the outer binding: {found:?}"
        );
        assert_eq!(
            (ns[1].pos.line, ns[1].write_lines, ns[1].first_write_line),
            (5, 1, 6),
            "braced case block keeps only its own write: {found:?}"
        );
    });
}

#[test]
fn macro_braced_member_read_locals_bind() {
    let body = "        int retries = 0;\n        ++retries;\n        retries = 2;\n";
    let cases = [
        (
            format!("void g() {{\n#ifdef DEBUG\n    ON_SCOPE_EXIT {{\n{body}    }};\n#endif\n}}\n"),
            (5, 6),
        ),
        (
            format!(
                "void g() {{\n#ifdef DEBUG\n    ON_SCOPE_EXIT() {{\n{body}    }};\n#endif\n}}\n"
            ),
            (5, 6),
        ),
        (
            format!("void g() {{\n    ON_SCOPE_EXIT() {{\n{body}    }};\n}}\n"),
            (4, 5),
        ),
        (format!("TEST(Suite, Name) {{\n{body}}}\n"), (3, 4)),
        (
            format!("void g() {{\n    WIDGET() {{\n        int bits : 3;\n{body}    }};\n}}\n"),
            (5, 6),
        ),
    ];
    for (source, (first, last)) in &cases {
        with_cpp_bindings(source, |found| {
            let retries = named_all(found, "retries");
            assert_eq!(
                retries.len(),
                1,
                "the macro-braced local binds once: {found:?}\n{source}"
            );
            assert_eq!(
                (
                    retries[0].write_lines,
                    retries[0].first_write_line,
                    retries[0].last_write_line
                ),
                (2, *first, *last),
                "both writes land on the local: {found:?}\n{source}"
            );
            let bits = named_all(found, "bits");
            assert!(
                bits.is_empty(),
                "bit-fields are not locals: {found:?}\n{source}"
            );
        });
    }
}

#[test]
fn macro_braced_goto_label_does_not_hide_locals() {
    let source = "void g() {\n#ifdef DEBUG\n    ON_SCOPE_EXIT() {\n        int retries = 0;\n        if (failed) goto done;\n        ++retries;\n        done: int result = retries;\n        ++retries;\n    };\n#endif\n}\n";
    with_cpp_bindings(source, |found| {
        let retries = named_all(found, "retries");
        assert_eq!(
            retries.len(),
            1,
            "the macro-braced local binds once: {found:?}\n{source}"
        );
        assert_eq!(
            (
                retries[0].write_lines,
                retries[0].first_write_line,
                retries[0].last_write_line
            ),
            (2, 6, 8),
            "both increments land on the local: {found:?}\n{source}"
        );
        let result = named_all(found, "result");
        assert_eq!(
            result.len(),
            1,
            "the label-adjacent declaration binds: {found:?}\n{source}"
        );
    });
}

#[test]
fn braced_member_macros_in_local_classes_do_not_bind_fields() {
    let source = "void g() {\n    struct Local {\n#ifdef DEBUG\n        MEMBERS(int tag) { private: int field = 1; };\n#endif\n    };\n}\n";
    with_cpp_bindings(source, |found| {
        assert!(found.is_empty(), "class fields are not locals: {found:?}");
    });
}

#[test]
fn macro_braced_class_body_with_access_sections_does_not_bind() {
    let source = "void g() {\n    LOCAL_STATE(State) { private: int retries = 0; public: void retry() { ++retries; ++retries; } };\n}\n";
    with_cpp_bindings(source, |found| {
        assert!(
            named_all(found, "retries").is_empty(),
            "class members are not macro locals: {found:?}"
        );
        assert!(found.is_empty(), "class members are not locals: {found:?}");
    });
}

#[test]
fn macro_braced_later_declarator_does_not_shadow_early_initializer() {
    let source = "void g() {\n    int retries = 0;\n#ifdef X\n    WIDGET() {\n        int snapshot = ++retries, retries = 0;\n        ++retries;\n    };\n#endif\n}\n";
    with_cpp_bindings(source, |found| {
        let outer: Vec<_> = named_all(found, "retries")
            .into_iter()
            .filter(|b| b.pos.line == 2)
            .collect();
        let inner: Vec<_> = named_all(found, "retries")
            .into_iter()
            .filter(|b| b.pos.line == 5)
            .collect();
        assert_eq!(outer.len(), 1, "outer retries binds: {found:?}\n{source}");
        assert_eq!(inner.len(), 1, "inner retries binds: {found:?}\n{source}");
        assert_eq!(
            (outer[0].write_lines, outer[0].first_write_line),
            (1, 5),
            "initializer counts to outer: {found:?}\n{source}"
        );
        assert_eq!(
            (inner[0].write_lines, inner[0].first_write_line),
            (1, 6),
            "later increment counts to inner: {found:?}\n{source}"
        );
    });
}
