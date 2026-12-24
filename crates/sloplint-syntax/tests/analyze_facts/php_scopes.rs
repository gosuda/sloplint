use sloplint_core::facts::{FunctionReference, FunctionSymbols, MutBinding};
use sloplint_core::lang::Lang;

use super::support::run_clean;

fn with_php_bindings<R>(source: &str, read: impl FnOnce(&[MutBinding<'_>]) -> R) -> R {
    let analysis = run_clean(Lang::Php, "case.php", source);
    read(&analysis.facts.bindings)
}

fn named_all<'a>(found: &'a [MutBinding<'a>], name: &str) -> Vec<&'a MutBinding<'a>> {
    found
        .iter()
        .filter(|binding| binding.name == name)
        .collect()
}

#[test]
fn closure_param_does_not_write_outer() {
    let mut source = String::from(
        "<?php\nfunction run(array $rows): void {\n    $name = 'x';\n    $f = function ($name) { $name = strtoupper($name); return $name; };\n",
    );
    source.push_str(&"    // filler\n".repeat(21));
    source.push_str("    $name = 'y';\n}\n");
    with_php_bindings(&source, |found| {
        let names = named_all(found, "name");
        assert_eq!(
            names.len(),
            2,
            "outer and closure-local $name hold separate bindings: {found:?}"
        );
        let outer = names
            .iter()
            .find(|binding| binding.pos.line == 3)
            .expect("outer $name declared on line 3");
        assert_eq!(
            (
                outer.write_lines,
                outer.first_write_line,
                outer.last_write_line
            ),
            (1, 26, 26),
            "F3: closure parameter must not write the outer $name, was 2 writes spanning lines 4 to 26: {found:?}"
        );
        let inner = names
            .iter()
            .find(|binding| binding.pos.line == 4)
            .expect("closure-local $name declared on line 4");
        assert_eq!(
            (inner.write_lines, inner.first_write_line),
            (0, 4),
            "closure-local $name keeps only its declaration: {found:?}"
        );
    });
}

#[test]
fn closure_by_ref_use_writes_outer() {
    let source = "<?php\nfunction run(): void {\n    $y = 0;\n    $z = 0;\n    $f = function () use ($y, &$z) { $y = 1; $z = 2; };\n    $y = 3;\n    $z = 4;\n}\n";
    with_php_bindings(source, |found| {
        let ys = named_all(found, "y");
        assert_eq!(
            ys.len(),
            2,
            "by-value use($y) writes a closure-local, not the outer $y: {found:?}"
        );
        let outer_y = ys
            .iter()
            .find(|binding| binding.pos.line == 3)
            .expect("outer $y declared on line 3");
        assert_eq!(
            (
                outer_y.write_lines,
                outer_y.first_write_line,
                outer_y.last_write_line
            ),
            (1, 6, 6),
            "by-value use($y) write on line 5 must stay local, was an outer write: {found:?}"
        );
        let zs = named_all(found, "z");
        assert_eq!(
            zs.len(),
            1,
            "by-reference use(&$z) writes the single outer binding, was a split closure-local: {found:?}"
        );
        assert_eq!(
            (
                zs[0].write_lines,
                zs[0].first_write_line,
                zs[0].last_write_line
            ),
            (2, 5, 7),
            "use(&$z) writes on lines 5 and 7 reach the outer $z: {found:?}"
        );
    });
}

#[test]
fn foreach_and_catch_write_function_variable() {
    let mut source = String::from(
        "<?php\nfunction run($xs) {\n    $i = 0;\n    foreach ($xs as $i) {\n    }\n    try {\n        run($xs);\n    } catch (Exception $e) {\n        throw $e;\n    }\n",
    );
    source.push_str(&"    // filler\n".repeat(29));
    source.push_str("    $i = 5;\n    $e = 'x';\n}\n");
    with_php_bindings(&source, |found| {
        let is = named_all(found, "i");
        assert_eq!(
            is.len(),
            1,
            "foreach reuses the function-level $i: {found:?}"
        );
        assert_eq!(
            (
                is[0].write_lines,
                is[0].first_write_line,
                is[0].last_write_line
            ),
            (2, 4, 40),
            "F5b: foreach writes $i on line 4, was a single write on line 40: {found:?}"
        );
        assert_eq!(
            is[0].loop_depth, 0,
            "header write lands before the loop frame opens: {found:?}"
        );
        let es = named_all(found, "e");
        assert_eq!(
            es.len(),
            1,
            "catch declares the function-level $e once: {found:?}"
        );
        assert_eq!(
            (
                es[0].write_lines,
                es[0].first_write_line,
                es[0].last_write_line
            ),
            (1, 41, 41),
            "F5b: catch declares $e on line 8 and line 41 writes it, was unrecorded: {found:?}"
        );
    });
}

#[test]
fn plain_reassignment_keeps_write() {
    let source = "<?php\nfunction run(): void {\n    $i = 0;\n    $i = 5;\n}\n";
    with_php_bindings(source, |found| {
        let is = named_all(found, "i");
        assert_eq!(is.len(), 1, "one function-level $i: {found:?}");
        assert_eq!(
            (
                is[0].write_lines,
                is[0].first_write_line,
                is[0].last_write_line
            ),
            (1, 4, 4),
            "neighbour: plain reassignment still records one write: {found:?}"
        );
    });
}

#[test]
fn closure_by_ref_foreach_writes_outer() {
    let source = "<?php\nfunction run($xs): void {\n    $v = 0;\n    $f = function () use (&$v) { foreach ($xs as $v) { } };\n    $v = 1;\n}\n";
    with_php_bindings(source, |found| {
        let vs = named_all(found, "v");
        assert_eq!(
            vs.len(),
            1,
            "by-reference use(&$v) keeps a single outer $v, was a split closure-local: {found:?}"
        );
        assert_eq!(
            (
                vs[0].write_lines,
                vs[0].first_write_line,
                vs[0].last_write_line
            ),
            (2, 4, 5),
            "F3: foreach writes outer $v on line 4, was a single write on line 5: {found:?}"
        );
    });
}

#[test]
fn arrow_increment_keeps_outer_write_count() {
    let source =
        "<?php\nfunction run(): void {\n    $n = 0;\n    $f = fn($x) => $n++;\n    $n = 1;\n}\n";
    with_php_bindings(source, |found| {
        let ns = named_all(found, "n");
        assert_eq!(
            ns.len(),
            1,
            "arrow capture by value keeps a single outer $n: {found:?}"
        );
        assert_eq!(
            (
                ns[0].write_lines,
                ns[0].first_write_line,
                ns[0].last_write_line
            ),
            (1, 5, 5),
            "F8: arrow increment must not write outer $n, was 2 writes spanning lines 4 to 5: {found:?}"
        );
    });
}

#[test]
fn closure_by_value_foreach_keeps_outer_untouched() {
    let source = "<?php\nfunction run($xs): void {\n    $v = 0;\n    $f = function () use ($v) { foreach ($xs as $v) { } };\n    $v = 1;\n}\n";
    with_php_bindings(source, |found| {
        let vs = named_all(found, "v");
        assert_eq!(
            vs.len(),
            2,
            "by-value use($v) keeps closure-local foreach separate from outer $v: {found:?}"
        );
        let outer = vs
            .iter()
            .find(|binding| binding.pos.line == 3)
            .expect("outer $v declared on line 3");
        assert_eq!(
            (
                outer.write_lines,
                outer.first_write_line,
                outer.last_write_line
            ),
            (1, 5, 5),
            "neighbour: by-value foreach must not write outer $v: {found:?}"
        );
    });
}

fn references<'a, 's>(symbols: &'a FunctionSymbols<'s>) -> &'a [FunctionReference<'s>] {
    let FunctionSymbols::Resolved(resolved) = symbols else {
        panic!("PHP function references resolve apart from lexical reads");
    };
    &resolved.references
}

fn wrapper_lines(source: &str) -> Vec<u32> {
    let analysis = run_clean(Lang::Php, "src/page.php", source);
    let mut config = sloplint_core::Config::default();
    config.project.strictness = sloplint_core::Strictness::Strict;
    let rules = sloplint_core::RuleSet::new(&config, &sloplint_core::RuleFilter::default())
        .expect("strict rules resolve");
    rules
        .check_file(&analysis.facts)
        .into_iter()
        .filter(|finding| finding.rule.as_ref() == "slop/passthrough-wrapper")
        .map(|finding| finding.line)
        .collect()
}

#[test]
fn variable_reads_and_calls_do_not_take_a_named_function_value() {
    for use_site in [
        "function show() { return function () { return register($render); }; }",
        "function show() { function inner() { global $render; return register($render); } }",
        "function show($render) { return function () use ($render) { return register($render); }; }",
        "function show() { return function ($render) { return register($render); }; }",
        "function show() { return function () { $render = pick(); return register($render); }; }",
        "register(callback: $render);",
        "register(render());",
        "register(render(...$args));",
        "register($render());",
        "register($render(...));",
        "register($view->render(...));",
        "register(View::render(...));",
        "const render = 1; register(render);",
        "register('render(...)'); /* render(...) */",
    ] {
        let source =
            format!("<?php\nfunction render($s) {{ return format_value($s); }}\n{use_site}\n");
        assert_eq!(wrapper_lines(&source), [2], "{source}");
    }
}

#[test]
fn first_class_function_values_survive_variable_shadowing_and_expression_context() {
    for use_site in [
        "function show() { return register(render(...)); }",
        "function show($render) { return function () use ($render) { return register(render(...)); }; }",
        "function show() { global $render; return render(...); }",
        "$render = ReNdEr(/* callable */ ...);",
        "register(callback: render(...));",
        "$callbacks = [render(...)];",
        "$show = fn($render) => render(...);",
        "function show() { $render = pick(); return render(...); }",
    ] {
        let source =
            format!("<?php\nfunction render($s) {{ return format_value($s); }}\n{use_site}\n");
        assert_eq!(wrapper_lines(&source), Vec::<u32>::new(), "{source}");
    }
}

#[test]
fn callable_creation_is_not_an_invocation_or_parameter_forwarding() {
    let source = r#"<?php
function forward($render) { return render($render); }
function bind($render) { return register(render(...)); }
function get_renderer() { return render(...); }
$renderer = render(...);
register($render(...), View::render(...), $view->render(...));
render(); render(...$args); $render();
"#;
    let facts = run_clean(Lang::Php, "src/page.php", source).facts;
    let calls: Vec<_> = facts
        .calls
        .iter()
        .map(|call| (call.pos.line, call.callee))
        .collect();
    assert_eq!(
        calls,
        [
            (2, "render"),
            (3, "register"),
            (6, "register"),
            (7, "render"),
            (7, "render"),
            (7, "$render")
        ]
    );
    let values: Vec<_> = references(&facts.function_symbols)
        .iter()
        .map(|reference| (reference.pos.line, reference.name))
        .collect();
    assert_eq!(
        values,
        [
            (3, "render"),
            (4, "render"),
            (5, "render"),
            (6, "render"),
            (6, "render")
        ]
    );
    assert!(
        references(&facts.function_symbols)
            .iter()
            .all(|reference| reference.declaration.is_none())
    );
    let getter = facts
        .functions
        .iter()
        .find(|f| f.name == "get_renderer")
        .expect("named getter");
    assert_eq!(getter.sole_call, None);
    assert_eq!(wrapper_lines(source), [2]);
}

#[test]
fn reference_identity_is_qualified_and_not_a_method_or_basename() {
    let source = r#"<?php
namespace View {
    function render($s) { return format_value($s); }
    class Page { public function render($s) { return format_value($s); } }
}
namespace Other {
    function render($s) { return format_value($s); }
    $callback = \vIEW\RENDER(...);
}
"#;
    assert_eq!(wrapper_lines(source), [4, 7]);
    for (use_site, expected) in [
        ("$cb = namespace\\render(...);", vec![2, 3]),
        ("$cb = render(...);", vec![3]),
        ("$cb = Other\\render(...);", vec![2, 3]),
        ("$cb = \\Other\\render(...);", vec![2, 3]),
        ("$cb = \\render(...);", vec![3]),
        ("use function Other\\render; $cb = render(...);", vec![2, 3]),
        (
            "use function View\\render as page; $cb = PAGE(...);",
            vec![2],
        ),
        (
            "use View\\{function render as page}; $cb = page(...);",
            vec![2],
        ),
        (
            "use function View\\{render as page}; $cb = page(...);",
            vec![2],
        ),
        ("use View as Page; $cb = page\\render(...);", vec![2]),
        ("use const View\\render; $cb = render(...);", vec![3]),
    ] {
        let source = format!(
            "<?php\nnamespace {{ function render($s) {{ return format_value($s); }} }}\nnamespace View {{ function render($s) {{ return format_value($s); }} }}\nnamespace Client {{ {use_site} }}"
        );
        assert_eq!(wrapper_lines(&source), expected, "{source}");
    }
}

#[test]
fn method_callables_keep_only_the_selected_owner() {
    for (use_site, expected) in [
        ("", vec![2, 3, 4]),
        ("$cb = a::M(...);", vec![2, 4]),
        ("$cb = \\B::m(...);", vec![2, 3]),
        ("$cb = m(...);", vec![3, 4]),
        ("$cb = Other::m(...);", vec![2, 3, 4]),
        ("A::m($x); B::m(...$args);", vec![2, 3, 4]),
        ("$cb = [A::$fn(...), B::{NAME}(...)];", vec![2, 3, 4]),
        ("$cb = A::m(?);", vec![2, 4]),
        ("$cb = $object->m(...);", vec![2]),
    ] {
        let source = format!(
            "<?php\nfunction m($v) {{ return ink($v); }}\nclass A {{ static function m($v) {{ return ink($v); }} }}\nclass B {{ static function M($v) {{ return dye($v); }} }}\n{use_site}"
        );
        assert_eq!(wrapper_lines(&source), expected, "{source}");
    }
}

#[test]
fn class_imports_and_namespace_qualification_do_not_use_function_fallback() {
    for (use_site, expected) in [
        ("use A\\Pen as Nib; $cb = nIb::DRAW(...);", vec![3, 4, 5]),
        (
            "use A as Alias; $cb = ALIAS\\pEn::draw(...);",
            vec![3, 4, 5],
        ),
        (
            "use A\\{Pen as Nib, function draw as Nib}; $cb = Nib::draw(...);",
            vec![3, 4, 5],
        ),
        ("$cb = namespace\\Pen::draw(...);", vec![2, 4, 5]),
        ("$cb = Pen::draw(...);", vec![2, 4, 5]),
        ("$cb = \\Pen::draw(...);", vec![2, 3, 5]),
        ("$cb = \\A\\Pen\\draw(...);", vec![2, 3, 4]),
        ("$cb = (new \\A\\Pen())->draw(...);", vec![3, 4, 5]),
    ] {
        let source = format!(
            r#"<?php
namespace A {{ class Pen {{ static function draw($v) {{ return ink($v); }} }} }}
namespace B {{ class Pen {{ static function draw($v) {{ return ink($v); }} }} }}
namespace {{ class Pen {{ static function draw($v) {{ return ink($v); }} }} }}
namespace A\Pen {{ function draw($v) {{ return ink($v); }} }}
namespace B {{ {use_site} }}"#
        );
        assert_eq!(wrapper_lines(&source), expected, "{source}");
    }
    let source = r#"<?php
namespace { class Pen { static function draw($v) { return ink($v); } } }
namespace A { use Pen as Alias; }
namespace A { $cb = [Alias::draw(...), Pen::draw(...)]; }
"#;
    assert_eq!(wrapper_lines(source), [2]);
}

#[test]
fn nonclass_owners_are_not_redeclarations_and_aliases_respect_position() {
    let source = r#"<?php
namespace Color;
interface Tone { public function paint($v); }
trait Fill { public function paint($v) { return ink($v); } }
enum Blue { public static function paint($v) { return ink($v); } }
class Brush { public static function paint($v) { return dye($v); } }
namespace Client;
$before = Hue::paint(...);
use Color\Blue as Hue;
$after = HUE::paint(...);
"#;
    assert_eq!(wrapper_lines(source), [6]);
    let facts = run_clean(Lang::Php, "src/page.php", source).facts;
    let FunctionSymbols::Resolved(symbols) = &facts.function_symbols else {
        panic!("missing PHP callable symbols");
    };
    assert!(symbols.redeclarations.is_empty());
    let targets: Vec<_> = symbols
        .references
        .iter()
        .map(|r| r.declaration.map(|pos| pos.line))
        .collect();
    assert_eq!(targets, [None, Some(5)]);
}

#[test]
fn relative_method_callables_bind_inside_closures_and_anonymous_classes() {
    let source = r#"<?php
class A {
    static function paint($v) { return ink($v); }
    static function splash($v) { return ink($v); }
    function draw($v) { return ink($v); }
    function get() { return [SeLf::PAINT(...), StAtIc::splash(...), fn () => $this->DrAw(...)]; }
}
class B {
    static function paint($v) { return ink($v); }
    static function splash($v) { return ink($v); }
    function draw($v) { return ink($v); }
}
$a = new class { function draw($v) { return ink($v); } function get() { return $this->draw(...); } };
$b = new class { function draw($v) { return ink($v); } };
"#;
    assert_eq!(wrapper_lines(source), [9, 10, 11, 14]);
    let facts = run_clean(Lang::Php, "src/page.php", source).facts;
    let declarations: Vec<_> = references(&facts.function_symbols)
        .iter()
        .map(|reference| reference.declaration.map(|pos| pos.line))
        .collect();
    assert_eq!(declarations, [Some(3), Some(4), Some(5), Some(13)]);
}

#[test]
fn inherited_callable_uses_the_imported_parent_and_receiver_calls_ignore_case() {
    let source = r#"<?php
namespace A { class BasePen { static function draw($v) { return ink($v); } } }
namespace B {
    use A\BasePen as Brush;
    class Pen extends Brush { function get() { return PARENT::draw(...); } }
    class Local {
        static function draw($v) { return ink($v); }
        static function paint($v) { return SeLf::draw($v); }
        static function splash($v) { return Static::draw($v); }
    }
}
"#;
    assert_eq!(wrapper_lines(source), [7]);
}

#[test]
fn semicolon_namespaces_restart_imports_and_local_functions_win_before_global_fallback() {
    let source = r#"<?php
namespace A;
use function B\render as paint;
$factory = PAINT(...);
namespace B;
function render($s) { return format_value($s); }
namespace C;
function paint($s) { return format_value($s); }
function render($s) { return format_value($s); }
$factory = namespace\paint(...);
"#;
    assert_eq!(wrapper_lines(source), [9]);
    let source = r#"<?php
namespace { function render($s) { return format_value($s); } }
namespace View { $cb = render(...); function Render($s) { return format_value($s); } }
"#;
    assert_eq!(wrapper_lines(source), [2]);
}

#[test]
fn callable_creation_has_no_invocation_side_effects() {
    let source = r#"<?php
$callbacks = [getenv(...), assert(...), sleep(...), call_user_func(...)];
try { work(); } catch (Exception $e) { error_log(...); }
"#;
    let facts = run_clean(Lang::Php, "src/page.php", source).facts;
    assert!(facts.ambient.is_empty());
    assert!(facts.assertions.is_empty());
    assert!(facts.blocking_sleeps.is_empty());
    assert!(facts.dynamic_symbols.is_empty());
    assert_eq!(facts.handlers[0].stmts, [sloplint_core::facts::Stmt::Other]);
}

#[test]
fn declaration_initializers_resolve_without_an_enclosing_call() {
    let source = r#"<?php
namespace A;
const HANDLER = namespace\render(...);
function render($s) { return format_value($s); }
class View { public static function paint($s) { return format_value($s); } }
$callback = paint(...);
"#;
    assert_eq!(wrapper_lines(source), [5]);
    let facts = run_clean(Lang::Php, "src/page.php", source).facts;
    let declarations: Vec<_> = references(&facts.function_symbols)
        .iter()
        .map(|reference| reference.declaration.map(|pos| pos.line))
        .collect();
    assert_eq!(declarations, [Some(4), None]);
}

#[test]
fn partial_application_is_a_value_but_malformed_placeholders_are_not() {
    for (expression, expected) in [
        ("render($x, ...)", 1),
        ("render(?, $x)", 1),
        ("render(?, p: ?, ...)", 1),
        ("render(..., ...)", 0),
        ("render(..., $x)", 0),
    ] {
        let source = format!("<?php\nfunction make($x) {{ return {expression}; }}\n");
        let analysis = super::support::run(Lang::Php, "src/page.php", &source);
        assert_eq!(
            references(&analysis.facts.function_symbols).len(),
            expected,
            "{source}"
        );
        assert!(
            analysis
                .facts
                .functions
                .iter()
                .all(|f| f.sole_call.is_none()),
            "{source}"
        );
    }
}

#[test]
fn separate_import_tables_and_redeclarations_preserve_the_right_wrapper() {
    let source = r#"<?php
namespace View;
function render($s) { return format_value($s); }
namespace A;
use function View\render as paint;
namespace B;
function paint($s) { return format_value($s); }
$cb = paint(...);
if ($test) { function copy_value($s) { return format_value($s); } }
else { function COPY_VALUE($s) { return format_value($s); } }
"#;
    assert_eq!(wrapper_lines(source), [3]);
}
