//! PHP grammar-gap regressions: valid PHP that tree-sitter-php 0.25.1 rejected
//! must parse cleanly through the public API.
//!
//! Each repro below is accepted by `php -l` (PHP 8.5.8). The controls are
//! rejected by `php -l` too, so they must keep reporting `parse_error`.

use std::sync::LazyLock;

use sloplint_core::lang::Lang;
use sloplint_core::role::CodeRole;
use sloplint_syntax::{Analysis, CustomRules, FileInput, Parsers, analyze};

static NO_CUSTOM: LazyLock<CustomRules> =
    LazyLock::new(|| CustomRules::compile(&[]).expect("empty custom rules compile"));

fn run<'s>(path: &'s str, source: &'s str) -> Analysis<'s> {
    let input = FileInput {
        lang: Lang::Php,
        path,
        source,
        role: CodeRole::Library,
    };
    analyze(&mut Parsers::new(), &input, &NO_CUSTOM)
}

/// first_error_pos cannot see hidden MISSING recovery nodes, so a clean
/// `parse_error` alone could false-green; the raw tree must be healthy too.
fn assert_raw_clean(source: &str) {
    let language: tree_sitter::Language = tree_sitter_php::LANGUAGE_PHP.into();
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&language).expect("php language loads");
    let tree = parser.parse(source, None).expect("parser returns a tree");
    let root = tree.root_node();
    assert!(
        !root.has_error() && !root.to_sexp().contains("MISSING"),
        "raw tree must be error-free, sexp: {}",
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
    assert!(
        analysis.parse_error.is_some(),
        "{path} is invalid PHP and must keep reporting a parse error"
    );
}

// P1: class names that coincide with cast keywords, used in scoped access.
#[test]
fn cast_keyword_class_scope_access_parses() {
    run_clean(
        "binary_const.php",
        "<?php\n$x = new Binary($data, Binary::TYPE_GENERIC);\n",
    );
    run_clean("integer_class_arg.php", "<?php\nfoo(Integer::class);\n");
    run_clean("double_const.php", "<?php\n$y = Double::BAR;\n");
    run_clean("boolean_const.php", "<?php\n$z = Boolean::FOO;\n");
    run_clean("real_class.php", "<?php\n$z = Real::class;\n");
    // Control: a missing member after `::` stays invalid.
    run_error("binary_missing_member.php", "<?php\nfoo(Binary::);\n");
}

// P2: `??=` whose left side is a `clone` expression.
#[test]
fn clone_coalesce_assignment_parses() {
    run_clean(
        "clone_coalesce.php",
        "<?php\n$this->t ??= clone $u ??= Foo::create();\n",
    );
    // Control: a missing right-hand side stays invalid.
    run_error("clone_coalesce_missing.php", "<?php\nclone $u ??= ;\n");
}

// P3: assignments chained through `clone`.
#[test]
fn clone_chained_assignment_parses() {
    run_clean(
        "clone_chain.php",
        "<?php\n$a = clone $b = clone $c = make();\n",
    );
    // Control: an assignment with no right-hand side stays invalid.
    run_error("clone_chain_missing.php", "<?php\n$a = clone $b = ;\n");
}

// P4: a trailing comma in a group `use` declaration.
#[test]
fn group_use_trailing_comma_parses() {
    let a = run_clean(
        "group_use.php",
        "<?php\nuse Foo\\Bar\\{ Baz, Qux as Q, };\n",
    );
    assert!(
        a.facts.imports.iter().any(|i| i.module.contains("Foo")),
        "group use must still surface its imports"
    );
    // Control: an empty group element stays invalid.
    run_error("group_use_empty.php", "<?php\nuse Foo\\Bar\\{ , };\n");
}

// P5: a raw NUL byte inside a single-quoted string.
#[test]
fn single_quoted_nul_byte_parses() {
    run_clean("single_quoted_nul.php", "<?php\n$x = 'a\0b';\n");
    run_clean("single_quoted_nul_end.php", "<?php\n$x = 'c\0';\n");
    // Control: an unterminated single-quoted string stays invalid.
    run_error("single_quoted_nul_unterminated.php", "<?php\n$x = 'a\0b;\n");
}

// P6: a property named like a keyword inside double-quoted interpolation.
#[test]
fn interpolated_keyword_property_parses() {
    run_clean(
        "interp_class.php",
        "<?php\n$keys[] = \"\\0$item->class\\0$key\";\n",
    );
    run_clean("interp_function.php", "<?php\n$x = \"$item->function\";\n");
    // Control: an unterminated interpolated string stays invalid.
    run_error("interp_unterminated.php", "<?php\n$x = \"$item->class\n");
}

// P7: a heredoc body whose lines include `<?php` and a multi-line `/* */`
// comment, followed by a line that is not the end tag.
#[test]
fn heredoc_with_block_comment_body_parses() {
    let body: String = (1..=10).map(|i| format!("line{i}\n")).collect();
    let valid = format!("<?php\n$x = <<<EOF\n<?php\n/*\n{body}*/\ntrailing\nEOF;\n");
    run_clean("heredoc_block_comment.php", &valid);

    // Control: the same body without a closing identifier stays invalid.
    let unterminated = format!("<?php\n$x = <<<EOF\n<?php\n/*\n{body}*/\ntrailing\n;\n");
    run_error("heredoc_unterminated.php", &unterminated);
}

// P8: cast words used as a plain function name and as a constant subscript
// base. The keyword tokens never reach `_name`, which only covers the
// class-name subset, so each spelling needs its own callable alternative.
#[test]
fn cast_word_call_and_subscript_parse() {
    run_clean(
        "cast_word_call.php",
        "<?php\nfunction int($x) { return $x; }\necho int(1);\n",
    );
    run_clean(
        "cast_word_subscript.php",
        "<?php\nconst OBJECT = [1];\necho OBJECT[0];\n",
    );

    // Control: a parenthesized cast keeps its `cast_expression` shape.
    let language: tree_sitter::Language = tree_sitter_php::LANGUAGE_PHP.into();
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&language).expect("php language loads");
    let source = "<?php\n$y = (int)$x;\n";
    let tree = parser.parse(source, None).expect("parser returns a tree");
    let sexp = tree.root_node().to_sexp();
    assert!(
        !tree.root_node().has_error() && sexp.contains("cast_expression"),
        "a parenthesized cast must stay a cast_expression, sexp: {sexp}"
    );
}

// P9: `<?=` introduces an echo list, not a general comma expression.
#[test]
fn short_echo_lists_end_at_the_closing_tag_or_semicolon() {
    run_clean("short_echo.php", "<h1><?= esc($x), esc($y) ?></h1>");
    run_clean(
        "short_echo_semicolon.php",
        "<?= esc($x), ' ', esc($y); echo $suffix; ?>",
    );
    let repeated = run_clean("repeated_echo.php", "<?= 1 ?><?= 2 ?><?= 3, 4 ?>");
    assert!(repeated.facts.calls.is_empty());

    run_error("short_echo_trailing.php", "<?= esc($x), ?>");
    run_error("short_echo_empty.php", "<?= esc($x), , esc($y); ?>");
    run_error("comma_statement.php", "<?php esc($x), esc($y); ?>");
    run_error("after_echo.php", "<?= $x; esc($x), esc($y); ?>");
    run_error("curly_offset.php", "<?= $x{0}, $y ?>");
}

#[test]
fn short_echo_reentry_keeps_each_call_in_the_function_once() {
    let analysis = run_clean(
        "short_echo_reentry.php",
        "<?php function render() { before(); ?>x<?= first(), second(); after(); }",
    );
    let calls = &analysis.facts.calls;
    assert!(
        calls
            .iter()
            .map(|call| call.callee)
            .eq(["before", "first", "second", "after"]),
        "calls across template boundaries: {calls:?}"
    );

    run_error(
        "ordinary_reentry.php",
        "<?php function render() { before(); ?>x<?php first(), second(); after(); }",
    );
}

#[test]
fn short_echo_list_marks_else_redundant_only_for_an_unconditional_throw() {
    for (tail, exits) in [
        (r#"throw new RuntimeException("z")"#, true),
        (r#"new RuntimeException("z")"#, false),
        (r#"$y ?? throw new RuntimeException("z")"#, false),
    ] {
        let source = format!(
            "<?php if ($x): ?><?= esc(notify($y)), {tail} ?><?php else: ?>ok<?php endif; ?>"
        );
        let facts = run_clean("short_echo_flow.php", &source).facts;
        assert!(
            facts
                .calls
                .iter()
                .map(|call| call.callee)
                .eq(["esc", "notify", "RuntimeException"]),
            "{source}: unexpected calls: {:?}",
            facts.calls
        );
        let expected_else = exits.then(|| source.find("else:").expect("template has an else"));
        assert!(
            facts
                .redundant_elses
                .iter()
                .map(|pos| usize::try_from(pos.byte).expect("template offset fits usize"))
                .eq(expected_else),
            "{source}: unexpected redundant else positions: {:?}",
            facts.redundant_elses
        );
    }
}

#[test]
fn template_else_requires_an_unconditional_exit_and_a_nonempty_alternative() {
    let source = concat!(
        "<?php if ($x): ?><?= throw new Exception ?>ok<?php else: ?>ok<?php endif; ?>\n",
        "<?php if ($x): ?><?= (throw new Exception) ?><?php else: ?>ok<?php endif; ?>\n",
        "<?php if ($x): ?><?= $x = throw new Exception ?><?php else: ?>ok<?php endif; ?>\n",
        "<?php if ($x): ?><?php echo throw new Exception; ?><?php else: ?>ok<?php endif; ?>\n",
        "<?php if ($x): ?><?= $x ?? throw new Exception ?><?php else: ?>ok<?php endif; ?>\n",
        "<?php if ($x): ?><?= $x && throw new Exception ?><?php else: ?>ok<?php endif; ?>\n",
        "<?php if ($x): ?><?= throw new Exception ?>ok<?php else: ?><?php endif; ?>\n",
        "<?php if ($x): ?><?php $f = function () { throw new Exception; }; ?><?php else: ?>ok<?php endif; ?>\n",
    );
    let facts = run_clean("template_exits.php", source).facts;
    assert!(
        facts
            .calls
            .iter()
            .map(|call| (call.callee, call.pos.line))
            .eq((1..=8).map(|line| ("Exception", line))),
        "expected one constructor per template row: {:?}",
        facts.calls
    );
    let expected = source.match_indices("else:").take(4).map(|(byte, _)| byte);
    assert!(
        facts
            .redundant_elses
            .iter()
            .map(|pos| usize::try_from(pos.byte).expect("template offset fits usize"))
            .eq(expected),
        "only the first four alternatives are redundant: {:?}",
        facts.redundant_elses
    );
}

#[test]
fn short_echo_reentry_records_sleep_and_assertion_only_in_php() {
    let source = concat!(
        "<?php function render($ok) { ?>\n",
        "<p>sleep(9), assert(false)</p>\n",
        "<?= sleep(2),\n",
        "    assert($ok); }",
    );
    let facts = run_clean("short_echo_facts.php", source).facts;
    let [sleep, check] = facts.calls.as_slice() else {
        panic!("expected only the PHP calls: {:?}", facts.calls);
    };
    assert_eq!((sleep.callee, sleep.pos.line), ("sleep", 3));
    assert_eq!((check.callee, check.pos.line), ("assert", 4));
    assert_eq!(facts.blocking_sleeps.as_slice(), &[sleep.pos]);
    let [assertion] = facts.assertions.as_slice() else {
        panic!("expected only the PHP assertion: {:?}", facts.assertions);
    };
    assert_eq!(assertion.pos, check.pos);
}

#[test]
fn short_echo_after_html_preserves_tags_and_calls_only_in_template_mode() {
    let source = "<?php echo $prefix; ?><h1><?= esc($x), esc($y) ?></h1>";
    let mut parser = tree_sitter::Parser::new();
    parser
        .set_language(&tree_sitter_php::LANGUAGE_PHP.into())
        .expect("php language loads");
    let tree = parser.parse(source, None).expect("parser returns a tree");
    let root = tree.root_node();
    assert!(!root.has_error(), "invalid template: {}", root.to_sexp());
    for (fragment, kind) in [
        ("<?php", "php_tag"),
        ("echo $prefix;", "echo_statement"),
        ("esc($x)", "function_call_expression"),
        ("esc($y)", "function_call_expression"),
    ] {
        let start = source.find(fragment).expect("fragment in template");
        let node = root
            .named_descendant_for_byte_range(start, start + fragment.len())
            .expect("fragment must be part of the tree");
        assert_eq!(node.kind(), kind, "{fragment}: {}", root.to_sexp());
    }

    parser
        .set_language(&tree_sitter_php::LANGUAGE_PHP_ONLY.into())
        .expect("php-only language loads");
    for (snippet, valid) in [
        ("echo esc($x), esc($y);", true),
        ("esc($x), esc($y);", false),
        (source, false),
    ] {
        let tree = parser.parse(snippet, None).expect("parser returns a tree");
        assert_eq!(!tree.root_node().has_error(), valid, "PHP-only: {snippet}");
    }
}

#[test]
fn void_discard_cast_parses_only_as_a_statement() {
    let discarded = run_clean("void_discard_work.php", "<?php (void) work();\n");
    assert!(
        discarded
            .facts
            .calls
            .iter()
            .map(|call| call.callee)
            .eq(["work"]),
        "the discarded call must still be recorded: {:?}",
        discarded.facts.calls
    );
    run_clean(
        "void_discard_consume.php",
        "<?php function report($x) { (void) consume($x); }\n",
    );
    run_clean("void_discard_upper.php", "<?php (VoId) $x->close();\n");
    run_clean("void_discard_if.php", "<?php if ($x) (VoId) $o->close();\n");
    run_clean("void_discard_literal.php", "<?php (void) 1;\n");
    run_clean("void_discard_paren.php", "<?php (void) (work() + 1);\n");
    run_error("void_assign.php", "<?php $a = (void) consume($x);\n");
    run_error("void_call_arg.php", "<?php consume((void) work());\n");
    run_error(
        "void_return.php",
        "<?php function f() { return (void) work(); }\n",
    );
    run_error("void_no_operand.php", "<?php (void);\n");
}

#[test]
fn repeated_declare_directives_parse() {
    run_clean(
        "declare_repeated.php",
        "<?php declare(ticks=1, strict_types = 1); function stop() { return 1; }\n",
    );
    run_clean(
        "declare_block.php",
        "<?php declare(ticks=1, encoding=\"UTF-8\") { do_it(); }\n",
    );
    run_error("declare_incomplete.php", "<?php declare(ticks=1,);\n");
}

#[test]
fn readonly_promoted_parameters_parse() {
    run_clean(
        "promotion_implicit.php",
        "<?php class Subject { public function __construct(readonly string $name, readonly int $size) {} }\n",
    );
    run_clean(
        "promotion_readonly_first.php",
        "<?php class Subject { public function __construct(readonly public string $name) {} }\n",
    );
    run_clean(
        "promotion_mixed.php",
        "<?php class Subject { public function __construct(public readonly string $name, readonly protected int $size) {} }\n",
    );
    run_clean(
        "promotion_final.php",
        "<?php class Subject { public function __construct(final public readonly int $size) {} }\n",
    );
}
