//! Valid Kotlin that the pinned tree-sitter-kotlin-ng 1.1.0 grammar rejected.
//!
//! Clean assertions check the raw tree (`has_error` on the root), not only
//! `analyze`: a MISSING node inserted during error recovery is hidden from the
//! cursor, so `analyze` can report no error for a tree that has one. Invalid
//! controls are inputs kotlinc 2.4.21 rejects with a syntax error; they must
//! keep producing an error on the raw tree.

use std::sync::LazyLock;

use sloplint_core::facts::Visibility;
use sloplint_core::lang::Lang;
use sloplint_core::role::CodeRole;
use sloplint_syntax::{Analysis, CustomRules, FileInput, Parsers, analyze};

static NO_CUSTOM: LazyLock<CustomRules> =
    LazyLock::new(|| CustomRules::compile(&[]).expect("empty custom rules compile"));

fn run(source: &str) -> Analysis<'_> {
    let input = FileInput {
        lang: Lang::Kotlin,
        path: "gap.kt",
        source,
        role: CodeRole::Library,
    };
    analyze(&mut Parsers::new(), &input, &NO_CUSTOM)
}

fn raw_tree(source: &str) -> tree_sitter::Tree {
    let language: tree_sitter::Language = tree_sitter_kotlin_ng::LANGUAGE.into();
    let mut parser = tree_sitter::Parser::new();
    parser
        .set_language(&language)
        .expect("kotlin language loads");
    parser.parse(source, None).expect("parser returns a tree")
}

fn raw_has_error(source: &str) -> bool {
    let tree = raw_tree(source);
    let root = tree.root_node();
    root.has_error() || root.to_sexp().contains("MISSING")
}

fn run_clean(source: &str) -> Analysis<'_> {
    assert!(
        !raw_has_error(source),
        "valid Kotlin must parse cleanly on the raw tree:\n{source}"
    );
    let analysis = run(source);
    assert!(
        analysis.parse_error.is_none(),
        "valid Kotlin must parse cleanly, first error at {:?} in:\n{source}",
        analysis.parse_error
    );
    analysis
}

fn run_invalid(source: &str) {
    assert!(
        raw_has_error(source),
        "invalid Kotlin must leave an error on the raw tree:\n{source}"
    );
    let analysis = run(source);
    assert!(!analysis.timed_out, "timed out on {source}");
    assert!(analysis.parse_error.is_some(), "accepted {source}");
}

#[test]
fn kotlin_imports_separate_native_interop_from_external_libraries() {
    let analysis = run_clean(
        "package io.example.client\n\
         import io.example.net.Agent as LocalAgent\n\
         import kotlinx.cinterop.CPointer\n\
         import kotlinx.coroutines.flow.Flow as Stream\n\
         import io.ktor.client.*\n",
    );
    let [local, native, flow, ktor] = analysis.facts.imports.as_slice() else {
        panic!("each Kotlin import must retain its own binding");
    };
    assert_eq!(local.external_root, None);
    assert_eq!(native.external_root, None);
    assert_eq!(flow.external_root, Some("kotlinx"));
    assert_eq!(flow.module, "kotlinx.coroutines.flow");
    assert_eq!(flow.name, "Flow");
    assert_eq!(flow.alias, Some("Stream"));
    assert_eq!(ktor.external_root, Some("io.ktor"));
    assert_eq!(ktor.module, "io.ktor.client");
    assert_eq!(ktor.kind, sloplint_core::facts::ImportKind::Wildcard);
}

#[test]
fn context_parameters_on_a_declaration_parse() {
    run_clean("context(x: String)\nfun f(): Int = 1\n");
}

#[test]
fn only_declaration_modifiers_contribute_annotation_facts() {
    let facts =
        run_clean("@Mark\ncontext(scope: @Test Scope)\n/* gap */ private fun work(): Int = 1\n")
            .facts;
    let [work] = facts.functions.as_slice() else {
        panic!("{:?}", facts.functions)
    };
    assert_eq!(work.visibility, Visibility::Private);
    assert!(work.is_decorated && !work.in_test);
    assert_eq!(facts.role_at(2), CodeRole::Library);
    assert!(facts.calls.is_empty());

    let reversed = run_clean(
        "class Box {\n    private\n    context(scope: Scope)\n    @Test fun work(): Int = 1\n}\n",
    )
    .facts;
    let [work] = reversed.functions.as_slice() else {
        panic!("{:?}", reversed.functions)
    };
    assert_eq!(work.visibility, Visibility::Private);
    assert!(work.is_decorated && work.in_test);
    assert_eq!(reversed.role_at(2), CodeRole::Test);
    assert!(reversed.calls.is_empty());
}

#[test]
fn protected_after_context_hides_only_the_protected_nested_classifier() {
    let facts = run_clean(concat!(
        "class Public {\n",
        "    @Mark\n    context(scope: Scope)\n    protected class Hidden\n",
        "    class Open\n",
        "}\n",
    ))
    .facts;
    let module = facts.type_module.expect("public class module");
    let [sloplint_core::facts::TypeSource::KotlinNested { owner, name }] =
        module.sources.as_slice()
    else {
        panic!("{:?}", module.sources)
    };
    assert_eq!(*owner, 0);
    assert_eq!(name.as_ref(), "Open");
    assert!(facts.calls.is_empty());
}

#[test]
fn annotations_on_either_side_of_context_belong_to_the_declaration() {
    for (prefix, context_index, modifiers_index) in [
        ("@Mark\ncontext(scope: Scope)\n", 1, 0),
        ("context(scope: Scope)\n@Mark\n", 0, 1),
    ] {
        for (body, kind) in [
            ("fun work(): Int = 1\n", "function_declaration"),
            ("val answer: Int\n    get() = 1\n", "property_declaration"),
        ] {
            let source = format!("{prefix}{body}");
            let analysis = run_clean(&source);
            let tree = raw_tree(&source);
            let root = tree.root_node();
            assert_eq!(root.named_child_count(), 1, "{source}");
            let declaration = root.named_child(0).expect("one declaration");
            assert_eq!(declaration.kind(), kind, "{source}");
            let context = declaration.named_child(context_index).expect("clause");
            assert_eq!(context.kind(), "context_parameters");
            assert_eq!(context.named_child(0).expect("scope").kind(), "parameter");
            let modifiers = declaration.named_child(modifiers_index).expect("modifiers");
            assert_eq!(modifiers.kind(), "modifiers");
            assert_eq!(modifiers.named_child(0).expect("Mark").kind(), "annotation");
            assert!(analysis.facts.calls.is_empty(), "{source}");
            if kind == "function_declaration" {
                let [work] = analysis.facts.functions.as_slice() else {
                    panic!("{source}")
                };
                assert_eq!(work.name, "work");
                assert!(work.is_decorated);
                assert_eq!(work.visibility, Visibility::Exported);
            }
        }
    }
}

#[test]
fn annotated_context_member_keeps_trailing_visibility_and_requires_a_type() {
    let source =
        "class Box {\n    @Mark\n    context(scope: Scope)\n    private fun work(): Int = 1\n}\n";
    let facts = run_clean(source).facts;
    let [work] = facts.functions.as_slice() else {
        panic!("{source}")
    };
    assert_eq!(work.name, "work");
    assert!(work.is_method && work.is_decorated);
    assert_eq!(work.visibility, Visibility::Private);
    assert!(facts.calls.is_empty());
    run_invalid(
        "class Box {\n    @Mark\n    context(scope:)\n    private fun work(): Int = 1\n}\n",
    );
    run_invalid("@Mark\ncontext(scope:)\nfun work(): Int = 1\n");
}

#[test]
fn split_modifiers_keep_the_whole_test_region_and_override_contract() {
    let facts = run_clean(concat!(
        "class Box {\n",
        "    @Benchmark\n    context(scope: Scope)\n",
        "    @kotlin.test.Test @Deprecated(\"old\") override fun check() {}\n",
        "    @kotlin.test.Test\n    context(scope: Scope)\n",
        "    @Benchmark internal fun verify() {}\n",
        "    @Deprecated(\"old\")\n    context(scope: Scope)\n",
        "    @Benchmark fun measure() {}\n",
        "    fun plain() {}\n}\n",
    ))
    .facts;
    let [check, verify, measure, plain] = facts.functions.as_slice() else {
        panic!("{:?}", facts.functions)
    };
    assert_eq!(check.name, "check");
    assert!(check.is_decorated && check.is_deprecated && check.signature_forced && check.in_test);
    assert!(verify.in_test && !verify.is_deprecated && !verify.signature_forced);
    assert_eq!(verify.visibility, Visibility::Restricted);
    assert!(measure.in_test && measure.is_deprecated);
    for line in 2..=7 {
        assert_eq!(facts.role_at(line), CodeRole::Test, "line {line}");
    }
    for line in 8..=10 {
        assert_eq!(facts.role_at(line), CodeRole::Bench, "line {line}");
    }
    assert_eq!(facts.role_at(11), CodeRole::Library);
    assert!(!plain.in_test && !plain.is_decorated);
    assert!(facts.calls.is_empty());
}

#[test]
fn split_class_modifiers_restrict_the_type_and_its_members() {
    let facts = run_clean("@Mark\ncontext(scope: Scope)\ninternal abstract class Restricted {\n    fun member() {}\n}\n").facts;
    let [class] = facts.types.as_slice() else {
        panic!("{:?}", facts.types)
    };
    assert_eq!(class.name, "Restricted");
    assert!(class.abstraction);
    assert_eq!(class.visibility, Visibility::Restricted);
    let [member] = facts.functions.as_slice() else {
        panic!("{:?}", facts.functions)
    };
    assert_eq!(member.visibility, Visibility::Restricted);
    assert!(facts.type_module.is_none());
    assert!(facts.calls.is_empty());
}

#[test]
fn grouped_annotations_preserve_each_signal_and_test_beats_benchmark_in_either_order() {
    let facts = run_clean(concat!(
        "class Box {\n",
        "    private context(scope: Scope) @[Test Deprecated(\"old\")] fun work() {}\n",
        "    @[perf.Benchmark() kotlin.test.Test] context(scope: Scope) fun check() {}\n",
        "    context(scope: Scope) @[suite.ParameterizedTest(name = \"case\") Benchmark] fun verify() {}\n",
        "    @[kotlin.Deprecated(\"old\") perf.Benchmark()] fun measure() {}\n",
        "    fun plain() {}\n}\n",
    ))
    .facts;
    let [work, check, verify, measure, plain] = facts.functions.as_slice() else {
        panic!("{:?}", facts.functions)
    };
    assert_eq!(work.visibility, Visibility::Private);
    assert!(work.is_deprecated && measure.is_deprecated);
    assert!(!check.is_deprecated && !verify.is_deprecated);
    for member in [work, check, verify, measure] {
        assert!(member.is_decorated && member.in_test, "{}", member.name);
    }
    for line in 2..=4 {
        assert_eq!(facts.role_at(line), CodeRole::Test, "line {line}");
    }
    assert_eq!(facts.role_at(5), CodeRole::Bench);
    assert_eq!(facts.role_at(6), CodeRole::Library);
    assert!(!plain.in_test && !plain.is_decorated && !plain.is_deprecated);
}

#[test]
fn grouped_annotations_ignore_arguments_qualifiers_and_type_annotations() {
    let facts = run_clean(concat!(
        "class Box {\n",
        "    @[Mark(Test(), Deprecated(\"old\")) perf.Benchmark] fun nested() {}\n",
        "    context(scope: @[Benchmark Deprecated(\"old\")] Test) fun plain() {}\n",
        "    @[Test.Marker Benchmark.Tag Deprecated.Since(\"now\")] fun qualified() {}\n",
        "    fun @receiver:[Test Deprecated(\"old\")] String.check() {}\n",
        "}\n",
    ))
    .facts;
    let [nested, plain, qualified, receiver] = facts.functions.as_slice() else {
        panic!("{:?}", facts.functions)
    };
    assert!(nested.is_decorated && nested.in_test && !nested.is_deprecated);
    assert_eq!(facts.role_at(2), CodeRole::Bench);
    assert!(qualified.is_decorated);
    assert!(!plain.is_decorated && !receiver.is_decorated);
    for member in [plain, qualified, receiver] {
        assert!(!member.in_test && !member.is_deprecated, "{}", member.name);
    }
}

#[test]
fn grouped_deprecation_applies_to_primary_and_secondary_constructors() {
    let facts = run_clean(concat!(
        "class Box @[Inject kotlin.Deprecated(\"old\")] constructor(val label: String) {\n",
        "    @[Inject Deprecated(\"old\")] constructor() : this(\"default\") {}\n",
        "}\n",
    ))
    .facts;
    let [primary, secondary] = facts.functions.as_slice() else {
        panic!("{:?}", facts.functions)
    };
    for constructor in [primary, secondary] {
        assert!(constructor.is_decorated && constructor.is_deprecated && !constructor.in_test);
    }
}

#[test]
fn empty_context_is_an_annotated_call_not_a_declaration_clause() {
    let source = "@Mark\ncontext()\nfun work(): Int = 1\n";
    let tree = raw_tree(source);
    let root = tree.root_node();
    assert_eq!(root.named_child_count(), 2);
    let expression = root.named_child(0).expect("annotated call");
    assert_eq!(expression.kind(), "annotated_expression");
    assert_eq!(
        expression.named_child(1).expect("context()").kind(),
        "call_expression"
    );
    assert_eq!(
        root.named_child(1).expect("work").kind(),
        "function_declaration"
    );
    let facts = run_clean(source).facts;
    let [call] = facts.calls.as_slice() else {
        panic!("{:?}", facts.calls)
    };
    assert_eq!(call.callee, "context");
    let [work] = facts.functions.as_slice() else {
        panic!("{:?}", facts.functions)
    };
    assert_eq!(work.name, "work");
    assert!(!work.is_decorated);
}

#[test]
fn context_parameters_in_a_function_type_parse() {
    run_clean("fun g(block: context(String, Int) () -> Unit) {}\n");
}

#[test]
fn context_receiver_in_a_parenthesized_function_type_parses() {
    run_clean("class S\nfun <R> g(b: (context(S) () -> R)): R = null as R\n");
}

#[test]
fn suspend_lambda_bound_to_a_value_parses() {
    run_clean("fun f() {\n    val l = suspend { 1 }\n}\n");
}

#[test]
fn nullable_callable_reference_parses() {
    run_clean(
        "fun <A, B, R> m(a: A, b: B, t: (A, B) -> R): R = null as R\n\
         fun g(a: String?, b: Int): String = m(a, b, String?::plus)\n",
    );
}

#[test]
fn local_function_then_callable_reference_statement_parses() {
    run_clean("fun h() {}\nfun f() {\n    fun g() {}\n    ::h.toString()\n}\n");
}

#[test]
fn five_quote_closer_after_content_parses() {
    run_clean("fun f(): String {\n    val s = \"\"\"ab\"\"\"\"\"\n    return s\n}\n");
}

#[test]
fn escaped_quote_before_a_five_quote_closer_parses() {
    run_clean("fun f(): String {\n    val s = \"\"\"a\"\\\"\"\"\"\"\n    return s\n}\n");
}

#[test]
fn double_dollar_string_parses() {
    run_clean("fun f(): String = $$\"hello\"\n");
}

#[test]
fn double_dollar_multiline_string_parses() {
    run_clean("fun f(): String = $$\"\"\"\ncontent\n\"\"\"\n");
}

fn prefixed_string_source(width: usize, eol: &str, delimiter: &str, inner_eol: &str) -> String {
    let prefix = "$".repeat(width);
    let mut lower_widths = String::new();
    for lower_width in 1..width {
        lower_widths.push_str(&"$".repeat(lower_width));
        lower_widths.push_str("{removeall;${packages;VERSIONED}} ");
    }
    let active = format!("{prefix}{{label(\"inner\")}}");
    let mut source = String::from("fun label(text: String): String = text");
    source.push_str(eol);
    source.push_str("fun f(): String = ");
    source.push_str(&prefix);
    source.push_str(delimiter);
    source.push_str(inner_eol);
    source.push_str(&lower_widths);
    source.push_str(inner_eol);
    source.push_str(&active);
    source.push_str(inner_eol);
    source.push_str(delimiter);
    source.push_str(eol);
    source.push_str("fun after(): Int = 1");
    source.push_str(eol);
    source
}

fn prefixed_regular_string_source(width: usize, eol: &str) -> String {
    prefixed_string_source(width, eol, "\"", "")
}

fn prefixed_raw_string_source(width: usize, eol: &str) -> String {
    prefixed_string_source(width, eol, "\"\"\"", eol)
}

fn assert_prefixed_string_facts(source: &str) {
    let facts = run_clean(source).facts;
    let [label, string_decl, after] = facts.functions.as_slice() else {
        panic!("prefixed string declarations must retain label, f and after: {source}")
    };
    assert_eq!(label.name, "label", "{source}");
    assert_eq!(string_decl.name, "f", "{source}");
    assert_eq!(after.name, "after", "{source}");
    let [call] = facts.calls.as_slice() else {
        panic!("only the active-width interpolation call must be recorded: {source}")
    };
    assert_eq!(call.callee, "label", "{source}");
}

#[test]
fn prefixed_regular_string_minimum_interpolation_width_equals_prefix_width() {
    for width in [2, 3, 4] {
        for eol in ["\n", "\r\n"] {
            assert_prefixed_string_facts(&prefixed_regular_string_source(width, eol));
        }
    }
}

#[test]
fn prefixed_raw_string_minimum_interpolation_width_equals_prefix_width() {
    for width in [2, 3, 4] {
        for eol in ["\n", "\r\n"] {
            assert_prefixed_string_facts(&prefixed_raw_string_source(width, eol));
        }
    }
}

#[test]
fn prefixed_string_unterminated_active_width_interpolation_still_reports_an_error() {
    for width in [2, 3, 4] {
        let prefix = "$".repeat(width);

        let mut regular = String::from("fun f(): String = ");
        regular.push_str(&prefix);
        regular.push('"');
        regular.push_str(&prefix);
        regular.push_str("{label(\"inner\")");
        regular.push('"');
        regular.push_str("\nfun after(): Int = 1\n");
        run_invalid(&regular);

        let mut raw = String::from("fun f(): String = ");
        raw.push_str(&prefix);
        raw.push_str("\"\"\"");
        raw.push('\n');
        raw.push_str(&prefix);
        raw.push_str("{label(\"inner\")");
        raw.push_str("\n\"\"\"\nfun after(): Int = 1\n");
        run_invalid(&raw);
    }
}

#[test]
fn enum_entry_named_enum_parses() {
    run_clean("enum class E {\n    exclusiveMinimum,\n    enum,\n    id\n}\n");
}

#[test]
fn visibility_words_remain_soft_names_as_identifiers() {
    let access = run_clean(
        "private enum class Access {\n    public,\n    private;\n    fun label(): String = name\n}\n",
    )
    .facts;
    let [label] = access.functions.as_slice() else {
        panic!("{:?}", access.functions)
    };
    assert_eq!(label.name, "label");
    assert_eq!(label.visibility, Visibility::Private);

    let cache = run_clean(
        "class Cache {\n    private val internal: MutableList<Int> = mutableListOf()\n    fun remove() {\n        internal.removeAt(0)\n    }\n    internal fun size(): Int = internal.size\n}\n",
    )
    .facts;
    let size = cache
        .functions
        .iter()
        .find(|function| function.name == "size")
        .expect("Cache.size must be recorded");
    assert_eq!(size.visibility, Visibility::Restricted);
    assert!(
        cache
            .calls
            .iter()
            .any(|call| call.callee == "internal.removeAt"),
        "internal.removeAt(0) must be recorded as a call: {:?}",
        cache.calls
    );

    run_invalid(
        "private enum class Access {\n    public,\n    private\n    fun label(): String = name\n}\n",
    );
    run_invalid("class Cache {\n    internal\n}\n");
}

#[test]
fn signed_when_conditions_require_their_own_arrow() {
    for sign in ["+", "-"] {
        let source = format!(
            "object Limit {{ const val MAX=3 }}\nfun whole(x:Int)=x\nfun pick(x:Int)=when(x){{\n 1 -> whole(x)\n {sign}Limit.MAX -> whole(-x)\n else -> 0\n}}"
        );
        let analysis = run_clean(&source);
        let calls: Vec<_> = analysis.facts.calls.iter().map(|c| c.callee).collect();
        assert_eq!(calls, ["whole", "whole"]);
        run_invalid(&source.replace(" -> whole(-x)", ""));
    }
}

#[test]
fn negative_qualified_conditions_start_another_when_arm() {
    for expression in ["whole(x)", "whole(x) -\n Limit.MAX"] {
        let source = format!(
            "object Limit {{ const val MAX = 3 }}\nfun whole(x: Int) = x\nfun pick(x: Int) = when (x) {{\n Limit.MAX -> {expression}\n -Limit.MAX -> whole(-x)\n else -> 0\n}}\n"
        );
        let analysis = run_clean(&source);
        let calls: Vec<_> = analysis.facts.calls.iter().map(|c| c.callee).collect();
        assert_eq!(calls, ["whole", "whole"]);
        let tree = raw_tree(&source);
        let at = source.find("-Limit.MAX").expect("negative condition");
        let mut arm = tree
            .root_node()
            .descendant_for_byte_range(at, at + 1)
            .expect("minus");
        while arm.kind() != "when_entry" {
            arm = arm.parent().expect("arm owns minus");
        }
        let condition = arm
            .child_by_field_name("condition")
            .expect("negative condition");
        assert_eq!(&source[condition.byte_range()], "-Limit.MAX");
    }
    run_invalid("fun bad(n: Int) = when (n) {\n 1 -> 2\n -Limit. -> 3\n else -> 0\n}");
    run_invalid("fun bad(n: Int) = when (n) {\n 1 -> 2\n -Limit.MAX ->\n}");
}

#[test]
fn when_entry_with_an_is_type_guard_parses() {
    run_clean(
        "fun f(e: Exception): Int = when (e) {\n    is RuntimeException if e.message != null -> 1\n    else -> 2\n}\n",
    );
}

#[test]
fn get_call_with_a_trailing_lambda_after_a_value_parses() {
    run_clean(
        "fun get(s: String, h: () -> Unit) {}\nfun f() {\n    val m = 1\n    get(\"/x\") {\n    }\n}\n",
    );
}

#[test]
fn set_call_with_nested_call_arguments_after_a_value_parses() {
    run_clean(
        "fun set(a: String, b: Int) {}\nfun g(s: String): Int = 1\nfun f() {\n    val s = \"d\"\n    set(s, g(s))\n}\n",
    );
}

#[test]
fn enum_entries_with_bodies_closed_on_the_same_line_parse() {
    run_clean(
        "enum class E {\n    A { override fun toString(): String = \"a\" },\n    B { override fun toString(): String = \"b\" };\n\n    abstract fun h(): Int\n}\n",
    );
}

#[test]
fn class_member_closed_by_a_brace_on_the_same_line_parses() {
    run_clean("class A { fun f(): Int = 1 }\n");
}

#[test]
fn valid_single_entry_enum_body_still_parses() {
    run_clean("enum class E {\n    A { override fun toString(): String = \"a\" }\n}\n");
}

#[test]
fn valid_one_line_enum_entry_body_still_parses() {
    run_clean("enum class E { A { override fun toString(): String = \"a\" } }\n");
}

#[test]
fn valid_local_class_with_a_class_literal_still_parses() {
    run_clean("fun f() {\n    class C { fun g(): Int = 1 }\n    val m = C::class.java\n}\n");
}

#[test]
fn valid_one_line_local_class_separated_by_a_semicolon_parses() {
    run_clean("fun f() { class C { fun g(): Int = 1 }; val m = C::class.java }\n");
}

#[test]
fn annotated_setter_stays_with_the_getter_on_one_property() {
    let source = "var value: String = \"\"\n    get() = field\n    @Deprecated(\"x\") set(value) { field = value }\n";
    assert!(run_clean(source).facts.calls.is_empty());
    let tree = raw_tree(source);
    let root = tree.root_node();
    assert_eq!(root.named_child_count(), 1);
    assert_annotated_accessors(root.named_child(0).expect("value"));
}

#[test]
fn block_getter_keeps_the_multiline_annotated_setter_on_the_same_property() {
    let source = r#"var value: String = ""
    get(): String { return field }
    @Deprecated(
        "x"
    )
    set(value) { field = requireNotNull(value) }
fun read() = value
"#;
    let tree = raw_tree(source);
    let root = tree.root_node();
    assert_eq!(root.named_child_count(), 2);
    assert_annotated_accessors(root.named_child(0).expect("value"));
    assert_eq!(
        root.named_child(1).expect("read").kind(),
        "function_declaration"
    );

    let facts = run_clean(source).facts;
    let [call] = facts.calls.as_slice() else {
        panic!("{:?}", facts.calls)
    };
    assert_eq!(call.callee, "requireNotNull");
}

fn assert_annotated_accessors(property: tree_sitter::Node<'_>) {
    assert_eq!(property.kind(), "property_declaration");
    let getter = property
        .named_children(&mut property.walk())
        .find(|child| child.kind() == "getter")
        .expect("property getter");
    let setter = getter.next_named_sibling().expect("property setter");
    assert_eq!(setter.kind(), "setter");
    let modifiers = setter.named_child(0).expect("setter modifiers");
    assert_eq!(modifiers.kind(), "modifiers");
    assert_eq!(
        modifiers.named_child(0).expect("Deprecated").kind(),
        "annotation"
    );
}

#[test]
fn accessor_bodies_keep_their_calls_and_the_next_member_keeps_its_annotation() {
    let facts = run_clean(concat!(
        "class Box {\n",
        "    var value: String = \"\"\n",
        "        get() = checkNotNull(field)\n",
        "        @Deprecated(\"x\") set(value) { field = requireNotNull(value) }\n",
        "    var count = 0\n",
        "        get() = field\n",
        "    @Deprecated(\"old\") fun read() = count\n",
        "}\n",
    ))
    .facts;
    let [get, set] = facts.calls.as_slice() else {
        panic!("{:?}", facts.calls)
    };
    assert_eq!(get.callee, "checkNotNull");
    assert_eq!(set.callee, "requireNotNull");
    let [read] = facts.functions.as_slice() else {
        panic!("{:?}", facts.functions)
    };
    assert_eq!(read.name, "read");
    assert!(read.is_method && read.is_decorated && read.is_deprecated);
}

#[test]
fn invalid_getter_without_a_body_still_reports_an_error() {
    run_invalid("var x: Int = 1\n    get()\nfun f(): Int = x\n");
}

#[test]
fn invalid_local_class_without_a_separator_still_reports_an_error() {
    run_invalid("fun f() { class C { fun g(): Int = 1 } val m = C::class.java }\n");
}

#[test]
fn invalid_enum_entry_body_without_a_separator_still_reports_an_error() {
    run_invalid("enum class E { A { fun f() = 1 } B }\n");
}

#[test]
fn explicit_backing_field_with_a_type_parses() {
    run_clean(
        "class C {\n    val ready: kotlinx.coroutines.flow.MutableStateFlow<Boolean>\n        field: MutableStateFlow<Boolean> = MutableStateFlow(false)\n}\n",
    );
}

#[test]
fn explicit_backing_field_without_a_type_parses() {
    run_clean("class C {\n    var flag: Boolean\n        field = false\n}\n");
}

#[test]
fn field_as_a_plain_expression_still_splits_statements() {
    run_clean("fun f(field: Int): Int {\n    val x = 1\n    field + x\n}\n");
}

#[test]
fn modified_and_comment_backing_fields_parse() {
    run_clean(
        "class C {\n    val a: Boolean\n        private field = false\n    val b: Boolean\n        field /* c */ = false\n}\n",
    );
}

#[test]
fn field_assignment_in_a_body_stays_a_statement() {
    run_clean("fun f(field: Boolean) {\n    val x = false\n    field = true\n}\n");
}

#[test]
fn semicolon_then_field_assignment_stays_a_local_statement() {
    // Local variables cannot carry a backing field (Kotlin gives those to
    // member and top-level properties only), so `var x = 1; field = 5` in a
    // body is an initializer then an assignment, never `backing_field`.
    let sexp = raw_tree("fun f() {\n    var x = 1; field = 5\n}\n")
        .root_node()
        .to_sexp();
    assert!(
        sexp.contains("(assignment"),
        "field = 5 must be an assignment, got:\n{sexp}"
    );
    assert!(
        !sexp.contains("(backing_field"),
        "locals cannot have a backing field, got:\n{sexp}"
    );
}

#[test]
fn semicolon_then_getter_call_stays_a_local_statement() {
    let sexp = raw_tree("fun f() {\n    var x = 1; get() {}\n}\n")
        .root_node()
        .to_sexp();
    assert!(
        sexp.contains("(call_expression"),
        "get() {{}} must be a call with a trailing lambda, got:\n{sexp}"
    );
    assert!(
        !sexp.contains("(getter"),
        "locals cannot have accessors, got:\n{sexp}"
    );
}

#[test]
fn explicit_backing_field_then_accessors_parse() {
    run_clean(
        "class C {\n    val y = MutableStateFlow(0)\n        field = it\n        get() = field.value\n}\n",
    );
    let sexp = raw_tree(
        "class C {\n    val y = MutableStateFlow(0)\n        field = it\n        get() = field.value\n}\n",
    )
    .root_node()
    .to_sexp();
    assert!(
        sexp.contains("(backing_field") && sexp.contains("(getter"),
        "accessors must be allowed after a backing field, got:\n{sexp}"
    );
}

#[test]
fn sealed_is_a_modifier_or_a_value_by_position() {
    let analysis = run_clean(
        "sealed class Reply { object End : Reply() }\nclass Payload {\n    var sealed = false\n    fun finish() {\n        sealed = true\n    }\n}\n",
    );
    assert!(
        analysis
            .facts
            .functions
            .iter()
            .any(|function| function.name == "finish")
    );
    run_invalid("class Payload { fun finish() { sealed = } }");
    let facts = run_clean(
        "@Deprecated(\"legacy\") internal enum class State { sealed, open; fun key(): State = this }\n",
    ).facts;
    assert_eq!(facts.functions[0].name, "key");
    assert_eq!(facts.functions[0].visibility, Visibility::Restricted);
    run_invalid("class Payload { sealed }");
    run_invalid("class Payload { first, second }");
}

#[test]
fn open_and_override_as_identifiers_parse() {
    run_clean(
        "fun a() { val open = 1; open(2) }\nclass A : SeekableByteChannel {\n    private var open = true\n    override fun close() { open = false }\n}\n",
    );
}

#[test]
fn dynamic_names_bind_variables_and_remain_identifiers_in_expressions() {
    for (source, expression) in [
        (
            "fun sample(): Int { val dynamic = 20; return dynamic + 1 }\n",
            "binary_expression",
        ),
        (
            "fun add(): Int { val dynamic = listOf(1); return dynamic.size }\n",
            "navigation_expression",
        ),
        (
            "var dynamic = 0\nfun next() = dynamic++\n",
            "unary_expression",
        ),
    ] {
        run_clean(source);
        let tree = raw_tree(source);
        for (start, parent) in [
            (
                source.find("dynamic").expect("binding"),
                "variable_declaration",
            ),
            (source.rfind("dynamic").expect("reference"), expression),
        ] {
            let name = tree
                .root_node()
                .descendant_for_byte_range(start, start + "dynamic".len())
                .expect("dynamic");
            assert_eq!(name.kind(), "identifier", "{source}");
            assert_eq!(&source[name.byte_range()], "dynamic", "{source}");
            assert_eq!(
                name.parent().expect("identifier context").kind(),
                parent,
                "{source}"
            );
        }
    }
}

#[test]
fn dynamic_as_a_parameter_name_keeps_its_default_and_requires_a_type() {
    let facts = run_clean("fun key(dynamic: Boolean = false): Boolean = dynamic\n").facts;
    let [key] = facts.functions.as_slice() else {
        panic!("{:?}", facts.functions)
    };
    let [flag] = key.params.as_slice() else {
        panic!("{:?}", key.params)
    };
    assert_eq!(flag.name, "dynamic");
    assert_eq!(flag.ty, Some("Boolean"));
    assert!(flag.has_default && flag.bool_default);
    run_invalid("fun echo(dynamic: ) = dynamic\n");
}

#[test]
fn kotlin_js_dynamic_remains_a_parameter_and_return_type() {
    let facts = run_clean("fun echo(input: dynamic): dynamic = input\n").facts;
    let [echo] = facts.functions.as_slice() else {
        panic!("{:?}", facts.functions)
    };
    let [input] = echo.params.as_slice() else {
        panic!("{:?}", echo.params)
    };
    assert_eq!(input.name, "input");
    assert_eq!(input.ty, Some("dynamic"));
    assert_eq!(echo.return_type, Some("dynamic"));
}

#[test]
fn where_starts_statements_outside_a_type_constraint() {
    let source = "fun <T> f(x: T)\n    where T : Any {\n    var where: T? = x\n    where?.toString()\n    where = null\n}\n";
    run_clean(source);
    let sexp = raw_tree(source).root_node().to_sexp();
    assert!(
        sexp.contains("(type_constraints")
            && sexp.contains("(call_expression (navigation_expression (identifier) (identifier))")
            && sexp.contains("(assignment left: (identifier)"),
        "expected a type constraint, a safe call and a separate assignment:\n{sexp}"
    );
}

#[test]
fn malformed_where_clauses_and_assignments_still_report_errors() {
    run_invalid("fun <T> broken(t: T)\n    where = t\n");
    run_invalid("fun <T> broken(t: T)\n    where T : = t\n");
    run_invalid("fun broken() {\n    var where = 1\n    where =\n}\n");
}

#[test]
fn annotation_on_a_parenthesized_function_type_parses() {
    run_clean("fun f(content: @Composable (() -> Unit)) {}\n");
}

#[test]
fn empty_array_literal_in_an_annotation_argument_parses() {
    run_clean(
        "@Entity(tableName = \"config\", indices = [])\ndata class ConfigEntity(val id: Int)\n",
    );
}

#[test]
fn primary_constructor_parameters_on_the_next_line_parse() {
    run_clean("internal class D\n/** doc */\n    (x: Int) {\n}\n");
    let sexp = raw_tree("internal class D\n/** doc */\n    (x: Int) {\n}\n")
        .root_node()
        .to_sexp();
    assert!(
        sexp.contains("(primary_constructor"),
        "the next-line parens must stay the primary_constructor, got:\n{sexp}"
    );
}

#[test]
fn parenthesized_line_after_a_statement_keeps_its_separator() {
    for source in [
        "fun f() {\n    fun g() {}\n    (a as B).c()\n}\n",
        "fun f() {\n    do {\n        p()\n    } while (c)\n    (a as B).c()\n}\n",
        "fun f() {\n    val x: Int\n    (a as B).c()\n}\n",
        "fun f() {\n    class D {}\n    (a as B).c()\n}\n",
    ] {
        run_clean(source);
    }
}

#[test]
fn suspend_receiver_function_type_binds_suspend_to_the_type() {
    let sexp = raw_tree("val f: suspend (Int).() -> Unit = TODO()\n")
        .root_node()
        .to_sexp();
    assert!(
        sexp.contains("(function_type (type_modifiers"),
        "suspend must modify the function_type, got:\n{sexp}"
    );
}

#[test]
fn annotated_open_class_stays_a_declaration() {
    run_clean("@Deprecated(\"old\") open class C {}\n");
    let sexp = raw_tree("@Deprecated(\"old\") open class C {}\n")
        .root_node()
        .to_sexp();
    assert!(
        sexp.contains("(class_declaration"),
        "annotated class must land in class_declaration, got:\n{sexp}"
    );
}

#[test]
fn annotated_local_class_stays_a_declaration() {
    run_clean("fun f() { @Deprecated(\"old\") open class C {} }\n");
    let sexp = raw_tree("fun f() { @Deprecated(\"old\") open class C {} }\n")
        .root_node()
        .to_sexp();
    assert!(
        sexp.contains("(block (class_declaration"),
        "annotated local class must land in class_declaration, got:\n{sexp}"
    );
}

#[test]
fn top_level_statement_query_matches_statements() {
    // `(source_file (statement))` must compile — sloplint rules query the
    // `statement` supertype at file level and a compile failure aborts the
    // whole lint.
    let language: tree_sitter::Language = tree_sitter_kotlin_ng::LANGUAGE.into();
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&language).unwrap();
    let source = "var x = 1\ny = 2\n";
    let tree = parser.parse(source, None).unwrap();
    let query = tree_sitter::Query::new(&language, "(source_file (statement) @s)")
        .expect("source_file must expose the statement supertype");
    let mut cursor = tree_sitter::QueryCursor::new();
    let mut matched = 0;
    let mut matches = cursor.matches(&query, tree.root_node(), source.as_bytes());
    tree_sitter::StreamingIterator::for_each(&mut matches, |_| matched += 1);
    assert_eq!(
        matched, 1,
        "the top-level assignment must match (statement)"
    );
}

#[test]
fn value_receiver_class_literal_keeps_parenthesized_expression() {
    run_clean("fun f(v: Any) { (v)::class.java }\n");
    let sexp = raw_tree("fun f(v: Any) { (v)::class.java }\n")
        .root_node()
        .to_sexp();
    assert!(
        sexp.contains("(callable_reference (parenthesized_expression"),
        "the value receiver must stay a parenthesized_expression, got:\n{sexp}"
    );
}

#[test]
fn superclass_call_arguments_survive_a_newline() {
    // `class D : Base\n() {}` — when a declaration separator is followed
    // by `(`, the scanner emits `_delegation_semi` instead of `_semi`,
    // which only the delegation's constructor invocation accepts.
    for source in [
        "class D : Base\n() {}\n",
        "class E : Iface1, Base\n(arg) {}\n",
        "class F : Base\n(x = 1) {}\n",
    ] {
        run_clean(source);
    }
    let sexp = raw_tree("class D : Base\n(x) {}\n").root_node().to_sexp();
    assert!(
        sexp.contains("(constructor_invocation"),
        "split superclass call must stay a constructor_invocation, got:\n{sexp}"
    );
}

#[test]
fn bodyless_class_with_generic_delegation_parses() {
    // `class T : M<Int>` — the separator after the delegation type must end
    // the declaration, not shift into the constructor invocation's tolerated
    // separator (which then demands `(`). `_delegation_semi` is emitted only
    // when `(` follows, so an EOF- or statement-followed `_semi` reduces the
    // specifier instead.
    for source in [
        "class T : M<Int>\n",
        "class Tagged : Marker<Int,>\n",
        "class T : M<Int>\nval y = 1\n",
        "class T private constructor() : Base\n(1) {}\n",
        "class T : A, B\n(1) {}\n",
    ] {
        run_clean(source);
    }
}

#[test]
fn wrapped_suspend_function_type_parses() {
    // `suspend ((A) -> B)` — ktor's JWT verifier returns this shape.
    for source in [
        "val v: suspend ((A) -> B)\n",
        "typealias T = suspend ((A) -> B)\n",
        "fun f(): suspend ((A) -> B) = TODO()\n",
    ] {
        run_clean(source);
    }
}

#[test]
fn trailing_commas_in_type_lists_parse() {
    run_clean("fun <T,> takesTrailing() {}\nval r = box<Int, String,>()\n");
}

#[test]
fn unnamed_context_parameter_parses() {
    run_clean("context(_: CoroutineContext)\nfun withCtx() {}\n");
}

#[test]
fn untyped_anonymous_function_parameters_parse() {
    run_clean("val inc = fun(m) = m\nval g = fun(x, y) { return x + y }\n");
}

#[test]
fn secondary_constructor_head_split_across_lines_parses() {
    run_clean(
        "class C {\n    @Inject\n    internal constructor(a: A)\n    @Anno(name = \"x\")\n    actual constructor(b: B)\n}\n",
    );
}

#[test]
fn semicolon_before_accessors_parses() {
    run_clean(
        "var top = 1; private set\n\
         class C {\n\
         \x20   var m = 1; private set\n\
         \x20   var g = 0; get() = 2\n\
         \x20   var s = 0; set(v) { field = v }\n\
         \x20   val f = 2\n\
         }\n",
    );
}

#[test]
fn plain_member_after_semicolon_accessor_parses() {
    run_clean("class C {\n    var m = 1; private set\n    fun f() {}\n}\n");
}

#[test]
fn bare_default_accessors_after_a_semicolon_parse() {
    run_clean("class C {\n    var x = 1; set\n    var y = 2; get; private set\n}\n");
}

#[test]
fn split_infix_continuations_and_reused_accessor_words_parse() {
    // `as`/`is`/`in` cannot start a statement, so `get\nas Int` is the
    // infix cast `get as Int` — the `;` separates and `get` is an
    // identifier. `isÉ` is a single identifier (unicode letters continue
    // words), so `isÉ()` is a call, not an `is` continuation.
    run_clean(
        "var a = 1; get\nas Int\n\
         var c = 1; get\nis\u{c9}()\n\
         var d = 1; set\nin list\n",
    );
    // Clean is not enough for `isÉ()`: the detached-getter misread parses
    // without errors too. The property must keep its `getter` and the
    // next line must be a `call_expression`.
    let sexp = raw_tree("var c = 1; get\nis\u{c9}()\n")
        .root_node()
        .to_sexp();
    assert!(
        sexp.contains("(getter") && sexp.contains("(call_expression"),
        "the bare getter must stay on the property while `isÉ()` calls:\n{sexp}"
    );
    // `x\nis Int` at file level still fails — a pre-existing upstream
    // newline-continuation gap (`is` also opens `when` entry conditions,
    // so the scanner cannot unconditionally continue on it). The `;`
    // probe behaves the same: `get` reads as an identifier, matching
    // what a plain `x` does there.
    // A used accessor slot cannot be taken again: after `get() = 1` only
    // `set` remains valid, so `; get` is a statement (`get\nfoo()` is a
    // call), and `; get(2)`/`get = 2` stay statements regardless.
    run_clean(
        "var x: Int get() = 1; get\nfoo()\n\
         var y = 2; get(2)\nvar z = 3; get = 2\n",
    );
    // A lone carriage return counts as a line break, matching LF:
    // `set\r42.toString()` splits like `set\n42.toString()`, and
    // `;\rget() = x` reads the same way as `;\nget() = x`.
    run_clean("var e = 1; set\r42.toString()\nvar f = 1; get\rfoo()\n");
}
#[test]
fn infix_word_calls_after_a_semicolon_stay_statements() {
    run_clean(
        "val get = 1\nval x = 1; get until 2\nval y = 2; get as? Int\n\
         val z = 3; get foo ::bar\nval w = 4; get context 2\nval v = 5; get context2 3\n",
    );
    // A `context(...)` member declaration may follow a bare accessor.
    run_clean("var f = 6\n    get\ncontext(String) fun g() {}\n");
}

/// Loop statements as `if`/`else` branch bodies: `if (m) for (c in ys) D()`
/// used to lex `for` as an identifier call (no ERROR for the braced form,
/// so "clean" was not proof). The tree must contain real `for_statement` /
/// `while_statement` nodes, and a destructured `((p, q) in m)` header keeps
/// working inside an unbraced branch.
#[test]
fn loops_as_if_branch_bodies_parse() {
    for src in [
        "fun f() {\n  if (m) for (c in ys) D()\n}\n",
        "fun f() {\n  if (m) for (c in ys) D() else while (d) g()\n}\n",
        "fun f() {\n  if (a) for ((p, q) in m) { g() } else { h() }\n}\n",
        "fun f() {\n  if (m) while (d) g()\n}\n",
        "fun f() {\n  if (m) do { g() } while (d)\n}\n",
    ] {
        run_clean(src);
    }
    let sexp = raw_tree("fun f() {\n  if (m) for (c in ys) D() else while (d) g()\n}\n")
        .root_node()
        .to_sexp();
    assert!(
        sexp.contains("(for_statement") && sexp.contains("(while_statement"),
        "the if branch must be a real for-statement, not a `for` call:\n{sexp}"
    );
}
