//! Valid Scala that the published tree-sitter-scala 0.26.3 grammar rejected.
//!
//! Every repro is valid input for `scalac 3.10.0 -Ystop-after:parser`. The
//! vendored grammar under `vendor/tree-sitter-scala` accepts it; the published
//! crate reports a parse error for each fix case. The control tests read facts
//! from the parsed tree, so a node-shape regression changes a fact and not only
//! the error status.

use std::sync::LazyLock;

use sloplint_core::facts::{CallKind, TypeSource};
use sloplint_core::lang::Lang;
use sloplint_core::role::CodeRole;
use sloplint_syntax::{Analysis, CustomRules, FileInput, Parsers, analyze};

static NO_CUSTOM: LazyLock<CustomRules> =
    LazyLock::new(|| CustomRules::compile(&[]).expect("empty custom rules compile"));

fn run(source: &str) -> Analysis<'_> {
    let input = FileInput {
        lang: Lang::Scala,
        path: "gap.scala",
        source,
        role: CodeRole::Library,
    };
    analyze(&mut Parsers::new(), &input, &NO_CUSTOM)
}

/// first_error_pos cannot see hidden MISSING recovery nodes, so a clean
/// `parse_error` alone could false-green; the raw tree must be healthy too.
fn assert_raw_clean(source: &str) {
    let language: tree_sitter::Language = tree_sitter_scala::LANGUAGE.into();
    let mut parser = tree_sitter::Parser::new();
    parser
        .set_language(&language)
        .expect("scala language loads");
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
        "valid Scala must parse cleanly, first error at {:?} in:\n{source}",
        analysis.parse_error
    );
    analysis
}

fn callees<'a>(analysis: &Analysis<'a>) -> Vec<&'a str> {
    analysis.facts.calls.iter().map(|c| c.callee).collect()
}

fn function_names<'a>(analysis: &Analysis<'a>) -> Vec<&'a str> {
    analysis.facts.functions.iter().map(|f| f.name).collect()
}

#[test]
fn typed_term_parameter_polymorphic_function_still_parses() {
    let analysis = run_clean("object O:\n  val c: [T] => T => T = [T] => (x: T) => x\n");
    assert!(
        analysis.facts.calls.is_empty(),
        "polymorphic function value records no calls: {:?}",
        analysis.facts.calls
    );
}

#[test]
fn dangling_polymorphic_function_body_still_errors() {
    let analysis = run("object T:\n  val f = lift([X] =>)\n");
    assert!(
        analysis.parse_error.is_some(),
        "a missing polymorphic function body must not parse"
    );
}

#[test]
fn split_applied_if_condition_parses() {
    let source = concat!(
        "val x = Some(10)\n",
        "def f =\n",
        "   if x.exists\n",
        "         (x => x == 10) then\n",
        "      println(\"Yes\")\n",
        "   else\n",
        "      println(\"No\")\n",
    );
    let analysis = run_clean(source);
    assert!(
        callees(&analysis).contains(&"x.exists"),
        "applied if condition calls x.exists: {:?}",
        callees(&analysis)
    );
    assert_eq!(function_names(&analysis), ["f"]);
}

#[test]
fn single_line_applied_if_condition_still_parses() {
    let source = concat!(
        "val x = Some(10)\n",
        "def f =\n",
        "   if x.exists(x => x == 10) then\n",
        "      println(\"Yes\")\n",
        "   else\n",
        "      println(\"No\")\n",
    );
    let analysis = run_clean(source);
    assert!(
        callees(&analysis).contains(&"x.exists"),
        "applied if condition calls x.exists: {:?}",
        callees(&analysis)
    );
    assert_eq!(function_names(&analysis), ["f"]);
}

#[test]
fn empty_new_template_with_end_marker_parses() {
    let source = "trait Foo\nval foo =\n  new Foo:\n  end new\n";
    let analysis = run_clean(source);
    assert!(
        analysis
            .facts
            .calls
            .iter()
            .any(|c| c.callee == "Foo" && c.kind == CallKind::New),
        "the `new Foo` instance call must surface, callees: {:?}",
        callees(&analysis)
    );
}

#[test]
fn comment_only_new_template_with_end_marker_parses() {
    let source = "trait Foo\nval foo =\n  new Foo:\n    // comment\n  end new\n";
    let analysis = run_clean(source);
    assert!(
        analysis
            .facts
            .calls
            .iter()
            .any(|c| c.callee == "Foo" && c.kind == CallKind::New),
        "the `new Foo` instance call must surface, callees: {:?}",
        callees(&analysis)
    );
}

#[test]
fn nonempty_new_template_with_end_marker_still_parses() {
    run_clean("trait Foo\nval foo =\n  new Foo:\n    val x = 1\n  end new\n");
}

#[test]
fn empty_new_template_without_end_marker_still_errors() {
    let source = concat!(
        "object T:\n",
        "  trait A:\n",
        "    val x = new Foo:\n",
        "  val y = 2\n",
        "  trait Foo\n",
    );
    let analysis = run(source);
    assert!(
        analysis.parse_error.is_some(),
        "a marker-less empty `new:` template must not parse"
    );
}

#[test]
fn infix_star_extractor_patterns_parse() {
    let source = concat!(
        "object Test:\n",
        "  case class *(a: Int, b: Int)\n",
        "  case class P(a: Int, b: Any)\n",
        "  def m(p: P, v: *): Unit =\n",
        "    val x * y = v\n",
        "    val P(a, b * c) = p\n",
        "    println(a)\n",
    );
    let analysis = run_clean(source);
    assert_eq!(function_names(&analysis), ["m"]);
    assert!(
        callees(&analysis).contains(&"println"),
        "infix star extractor calls println: {:?}",
        callees(&analysis)
    );
}

#[test]
fn star_repeat_and_vararg_still_parse() {
    let source = concat!(
        "object Test:\n",
        "  def f(xs: Int*) = xs\n",
        "  def g(s: Any): Int =\n",
        "    s match\n",
        "      case Array(a: Int, _@_*) => a\n",
    );
    let analysis = run_clean(source);
    assert_eq!(function_names(&analysis), ["f", "g"]);
}

#[test]
fn slash_tail_operator_names_parse() {
    // breeze / twitter-algebird define mul-level operators that end in `/`
    // after a slash-led head, e.g. `def /:/`. The external scanner never
    // claims a `/`-led token, so the regex partition must accept it.
    let source = concat!(
        "trait Foldable[F[_]] {\n",
        "  def /:/[B](b: B)(f: (B, B) => B): B\n",
        "  def |/[B](b: B): B\n",
        "  def +/[B](b: B): B\n",
        "}\n",
    );
    // Operator names land as `operator_identifier` heads, not `identifier`
    // function names; the contract is that the definitions parse cleanly.
    run_clean(source);
}

#[test]
fn unparenthesized_typed_lambda_parses() {
    // scalding writes `case c => a: Array[Long] => new W(a)`: a typed
    // parameter is a lambda in expression position, not an ascription —
    // the `=> new` tail cannot parse as a type.
    let source = concat!(
        "class W[A](a: A)\n",
        "object W {\n",
        "  def m(xs: Any) = xs match {\n",
        "    case c if classOf[Array[Long]].equals(c) =>\n",
        "      a: Array[Long] => new W(a)\n",
        "    case w => w\n",
        "  }\n",
        "  val f = (a: Long) => a\n",
        "}\n",
    );
    let analysis = run_clean(source);
    assert_eq!(function_names(&analysis), ["m"]);
}

#[test]
fn wildcard_typed_lambda_parses() {
    // algebird Aggregator: `{ _: Any => () }` — a wildcard may carry a type
    // ascription inside a braced lambda.
    let source = concat!(
        "object O {\n",
        "  def const[T](t: T) = prepareMonoid { _: Any => () }.andThenPresent(_ => t)\n",
        "  def prepareMonoid[A, B](f: A => B) = f\n",
        "}\n",
    );
    let analysis = run_clean(source);
    assert_eq!(function_names(&analysis), ["const", "prepareMonoid"]);
}

#[test]
fn lambda_binders_exclude_wildcards_and_types() {
    let source = concat!(
        "object O {\n",
        "  val f = [T] => (Upper: T, _: Int, _value: Int, `wrapped`: Int) => Upper\n",
        "  val g: Int => Int = _ => 1\n",
        "  val h = { _: Int => 2 }\n",
        "}\n",
    );
    let analysis = run_clean(source);
    assert!(analysis.facts.functions.is_empty());
    let [scope] = analysis.facts.closure_scopes.as_slice() else {
        panic!(
            "only f has named term parameters: {:?}",
            analysis.facts.closure_scopes
        );
    };
    assert_eq!(scope.names, ["Upper", "_value", "wrapped"]);
}

#[test]
fn lambda_parameters_shadow_only_inside_their_closure() {
    let mut config = sloplint_core::Config::default();
    config.project.strictness = sloplint_core::Strictness::Strict;
    let rules = sloplint_core::RuleSet::new(&config, &sloplint_core::RuleFilter::default())
        .expect("strict rules resolve");
    for (usage, report) in [
        ("val f = (wrapper: Int) => sink(wrapper)", true),
        ("val f: Int => Int = wrapper => sink(wrapper)", true),
        (
            "val f: ((Int, Int)) => Int = (x, wrapper) => sink(wrapper)",
            true,
        ),
        ("val f = { wrapper: Int => sink(wrapper) }", true),
        (
            "def outer(a: Int): Int = { val f = (wrapper: Int) => {\n    sink(wrapper)\n  }; f(a) }",
            true,
        ),
        ("val f: Int => Int = _ => sinkFn(wrapper)", false),
        ("val f = (_: Int) => sinkFn(wrapper)", false),
        ("val f = (x: Int) => sinkFn(wrapper)", false),
        (
            "def outer(a: Int): Int = { val f = (wrapper: Int) => sink(wrapper); sinkFn(wrapper) }",
            false,
        ),
    ] {
        let source = format!(
            "object O {{\n  def callee(x: Int): Int = x + 1\n  def wrapper(x: Int): Int = callee(x)\n  def sink(x: Int): Int = x\n  def sinkFn(f: Int => Int): Int = f(1)\n  {usage}\n}}\n"
        );
        let analysis = run_clean(&source);
        let reported = rules.check_file(&analysis.facts).iter().any(|finding| {
            finding.rule.as_ref() == "slop/passthrough-wrapper" && finding.line == 3
        });
        assert_eq!(reported, report, "{source}");
    }
}

#[test]
fn keyword_and_operator_symbol_literals_parse() {
    // scalding writes `'row, 'col, 'val` column literals and `x == '*)`:
    // a quote head can name `val` or an operator.
    let source = concat!(
        "object M {\n",
        "  implicit def symbolToFields(x: Symbol) =\n",
        "    if (x == '*) x else x\n",
        "  val m = new Matrix('row, 'col, 'val, p)\n",
        "}\n",
        "class Matrix(a: Any, b: Any, c: Any, d: Any)\n",
    );
    let analysis = run_clean(source);
    assert_eq!(function_names(&analysis), ["symbolToFields"]);
}

#[test]
fn stray_semicolons_after_package_parse() {
    // breeze ships `package breeze.plot;;;` — scalac skips the extra `;`.
    let source = concat!("package breeze.plot;;;\n", "\n", "trait Dataset\n");
    run_clean(source);
}

#[test]
fn private_objects_block_resolution_even_with_unrepresentable_siblings() {
    let hidden = "private object Hidden { export Origin.value }";
    for (before, after) in [
        ("", ""),
        ("object `a.b` {}", ""),
        ("", "object `a.b` {}"),
        ("package partial.`a.b` { object Leaked {} }", ""),
    ] {
        let source = format!("package app\n{before}\n{hidden}\n{after}\n");
        let analysis = run_clean(&source);
        let module = analysis
            .facts
            .type_module
            .as_ref()
            .expect("namespace facts");
        assert!(module.package.is_empty(), "{source}");
        assert!(module.declarations.is_empty(), "{source}");
        let mut names: Vec<&str> = module
            .sources
            .iter()
            .map(|s| match s {
                TypeSource::ScalaNamespace(name) => name.as_ref(),
                _ => panic!("private object exposed an export in {source}"),
            })
            .collect();
        names.sort_unstable();
        assert_eq!(names, ["app", "app.Hidden"], "{source}");
    }
}

#[test]
fn unrepresentable_unbraced_package_does_not_expose_descendants() {
    let analysis = run_clean("package app.`a.b`\nobject Leaked { val x = 1 }\n");
    assert!(analysis.facts.type_module.is_none());
}

#[test]
fn wildcard_self_type_in_new_template_parses() {
    // `new T { _: (A, B) => }` declares a wildcard self-type, not a lambda:
    // the template body's self_type must win over the block-argument read.
    let source = concat!(
        "trait T\n",
        "class K {\n",
        "  val m = new T { _: (Any, Any) => }\n",
        "  val n = new T { _: (Any, Any) => go() }\n",
        "}\n",
    );
    let analysis = run_clean(source);
    assert!(
        analysis.facts.calls.iter().any(|c| c.callee == "go"),
        "the self-type body keeps its statement calls: {:?}",
        analysis.facts.calls
    );
}

#[test]
fn spaced_quote_operator_still_errors() {
    // `' +` is not a symbol literal — the quote's operator name must be
    // adjacent to the `'`.
    let source = "object O {\n  val s = ' +\n}\n";
    assert!(
        run(source).parse_error.is_some(),
        "a spaced quote operator must not parse as a symbol literal"
    );
}

#[test]
fn multi_pattern_val_and_var_definitions_parse() {
    // scalameta's Issue1872 semanticdb fixture binds a name and a pattern in a
    // single definition: `val a2_1, List(a2_2) = …`.
    let source = concat!(
        "object Test {\n",
        "  val a2_1, List(a2_2) = List(1, 2)\n",
        "  var e, List(f) = List(1, 2)\n",
        "  val a, b = (1, 2)\n",
        "}\n",
    );
    let analysis = run_clean(source);
    assert!(
        analysis.parse_error.is_none(),
        "multi-pattern val/var definitions must parse: {:?}",
        analysis.parse_error
    );
}

#[test]
fn multi_pattern_var_registers_each_binding() {
    // `var whole, Some(count) = …` repeats the `pattern` field; both names
    // must bind or later writes to `count` go untracked. `counters` in
    // `Some(counters.Zero)` is a stable reference, not a new local — a
    // phantom binding would split write tracking for a real `counters`.
    let source = "object O {\n  def f() = {\n    var whole, Some(count) = Some(0)\n    val pick, Some(counters.Zero) = (1, Some(0))\n    count += 1\n    count\n  }\n}\n";
    let analysis = run_clean(source);
    let names: Vec<_> = analysis.facts.bindings.iter().map(|b| b.name).collect();
    assert!(
        names.contains(&"whole") && names.contains(&"count"),
        "every pattern field binds its names: {names:?}"
    );
    assert!(
        !names.contains(&"counters"),
        "stable references in patterns are not locals: {names:?}"
    );
    let count = analysis
        .facts
        .bindings
        .iter()
        .find(|b| b.name == "count")
        .expect("count binds");
    assert!(
        count.write_lines >= 1 && count.last_write_line == 5,
        "the += write tracks onto the pattern binding: {count:?}"
    );
}

#[test]
fn var_binds_uppercase_and_backquoted_names() {
    // A val/var's top-level pattern identifier is always a binder, however
    // it is spelled — `var Count = 0` and ``var `a-b` = 0`` both introduce
    // write-tracked locals, registered under the unquoted name so an
    // unquoted write resolves to the backquoted binding. The
    // lowercase/stable-reference rule only governs identifiers nested
    // inside compound patterns.
    let source = "object O {\n  def f() = {\n    var Count = 0\n    var `a-b` = 0\n    Count = 1\n    `a-b` = 2\n    Count\n  }\n}\n";
    let analysis = run_clean(source);
    let names: Vec<_> = analysis.facts.bindings.iter().map(|b| b.name).collect();
    assert!(
        names.contains(&"Count") && names.contains(&"a-b"),
        "uppercase and backquoted var names bind: {names:?}"
    );
    let count = analysis
        .facts
        .bindings
        .iter()
        .find(|b| b.name == "Count")
        .expect("Count binds");
    assert!(
        count.last_write_line == 5,
        "the plain write tracks onto the uppercase binding: {count:?}"
    );
}

#[test]
fn bare_infix_in_pattern_list_still_errors() {
    // `val a, b | c = 1` — a `|` alternative needs parens in a PatDef
    // comma list; `(b | c)` and `(b :: c)` stay legal.
    let source = "object O {\n  val a, b | c = 1\n}\n";
    assert!(
        run(source).parse_error.is_some(),
        "an unparenthesized | must not parse in a comma pattern list"
    );
    run_clean("object O {\n  val a, (b | c) = (1, 2)\n}\n");
}

#[test]
fn keyword_named_arguments_and_parameter_names_parse() {
    // jackson-module-scala's `@JsonDeserialize(using = classOf[...])` and
    // filodb's `given: Int` parameter name — Scala 3 keywords used as Scala 2
    // names.
    let source = concat!(
        "case class Foo(@JsonDeserialize(using = classOf[MyDeserializer]) myVal: BigDecimal)\n",
        "case class WrongNumberArguments(given: Int, expected: Int)\n",
        "object X {\n",
        "  def f(using: Int, given: String) = 0\n",
        "  val z = f(using = 3, given = \"x\")\n",
        "}\n",
    );
    let analysis = run_clean(source);
    assert!(
        analysis.parse_error.is_none(),
        "keyword named arguments and parameter names must parse: {:?}",
        analysis.parse_error
    );
}

#[test]
fn context_function_parameter_types_parse() {
    // Scala 3 context function types `(using T) ?=> R`, including a
    // `using`-rooted stable type (`using.Context`). The `?=>` arrow is the
    // only valid one: `(using T) => R` is not a function type.
    let source = concat!(
        "def f(x: (using Context) ?=> Int, y: (using using.Context) ?=> Int) = x\n",
        "def g(f: (using Int, String) ?=> Boolean) = f\n",
        // The standard `FunArgTypes ?=> Type` form takes no `using` marker.
        "def h(f: (Int, String) ?=> Boolean) = f\n",
    );
    let analysis = run_clean(source);
    assert_eq!(function_names(&analysis), ["f", "g", "h"]);
}

#[test]
fn context_function_parameter_types_with_plain_arrow_still_error() {
    // `(using T) => R` is not a valid Scala 3 context function type.
    let source = "def f(x: (using Context) => Int) = x\n";
    let analysis = run(source);
    assert!(
        analysis.parse_error.is_some(),
        "(using T) => R must stay a parse error"
    );
}

#[test]
fn braced_lambda_wildcard_and_eol_colon_call() {
    // `{ name: T => body }` and `{ (_: T) => body }` are typed lambdas, while
    // `{ f:` at end of line is the fewer-braces colon call whose callback
    // indents below; `{ _: Int => go() }` reads `_` ascribed to `Int => go()`.
    let language: tree_sitter::Language = tree_sitter_scala::LANGUAGE.into();
    let mut parser = tree_sitter::Parser::new();
    parser
        .set_language(&language)
        .expect("scala language loads");
    let source = concat!(
        "val e = { (_: Int) => go() }\n",
        "val f = accept { f:\n  cb => y }\n",
        "val g = forAll { int: Int => int.asJson }\n",
    );
    let tree = parser.parse(source, None).expect("parser returns a tree");
    let sexp = tree.root_node().to_sexp();
    assert!(!tree.root_node().has_error(), "sexp: {sexp}");
    assert!(
        sexp.matches("lambda_expression").count() == 3,
        "three lambdas expected, sexp: {sexp}"
    );
    assert!(
        sexp.contains("colon_argument") && sexp.contains("indented_block"),
        "the EOL colon call must nest an indented block, sexp: {sexp}"
    );
}

#[test]
fn decimal_continuations_preserve_the_whole_identifier() {
    let analysis = run_clean("object Words { def x𝟏 = 1; def y١ = 2; def z１ = s\"$x𝟏$y١\" }\n");
    assert_eq!(function_names(&analysis), ["x𝟏", "y١", "z１"]);
    let bad = run("object Words { def ١x = 1 }\n");
    assert!(bad.parse_error.is_some() && !bad.timed_out);
}

#[test]
fn char_literal_and_comment_colon_and_unicode_symbol() {
    // `'/'` is a character literal, `x:/*note*/ T` still opens a typed
    // lambda colon, and `'op` quote names accept Unicode operator chars.
    let language: tree_sitter::Language = tree_sitter_scala::LANGUAGE.into();
    let mut parser = tree_sitter::Parser::new();
    parser
        .set_language(&language)
        .expect("scala language loads");
    let source = concat!(
        "val a = path.split('/')\n",
        "val b = { x:/*note*/ Int => produce() }\n",
        "val c = '+/\u{d7}\n",
        "val d = '\u{d7}/\n",
        "val e = x :/= y\n",
        "val f = x :/ y\n",
    );
    let tree = parser.parse(source, None).expect("parser returns a tree");
    let sexp = tree.root_node().to_sexp();
    assert!(!tree.root_node().has_error(), "sexp: {sexp}");
    assert!(
        sexp.contains("character_literal"),
        "`'/'` must stay a character literal, sexp: {sexp}"
    );
    assert!(
        sexp.contains("lambda_expression"),
        "the comment-cut colon must keep the typed lambda, sexp: {sexp}"
    );
}

#[test]
fn parenthesized_using_argument_records_no_phantom_call() {
    // `f(using (ctx))` passes a context argument; the grammar reads
    // `using (ctx)` as a call to the soft keyword, but no callee named
    // `using` may be recorded.
    let source = concat!(
        "object O {\n",
        "  val ctx = 1\n",
        "  def f(x: Int) = x\n",
        "  val n = f(using (ctx))\n",
        "}\n",
    );
    let analysis = run_clean(source);
    assert_eq!(callees(&analysis), ["f"]);
}

#[test]
fn nested_using_call_after_first_argument_stays_a_call() {
    // A context-argument marker must start the argument list, so `using(2)`
    // after a comma is an ordinary call to a method named `using`, not the
    // marker. Both callees are recorded.
    let source = concat!(
        "object O {\n",
        "  def using(x: Int) = x\n",
        "  def twice(a: Int, b: Int) = a\n",
        "  val n = twice(0, using(2))\n",
        "}\n",
    );
    let analysis = run_clean(source);
    assert_eq!(callees(&analysis), ["twice", "using"]);
}

#[test]
fn ordinary_update_receiver_keeps_nested_call() {
    // `update` as an ordinary receiver: the nested callback call inside
    // `update onSuccess { ... }` must still be recorded.
    let source = "object X { def f() = { update onSuccess { watcher.process(_) } } }";
    let analysis = run_clean(source);
    assert_eq!(function_names(&analysis), ["f"]);
    assert!(
        callees(&analysis).contains(&"watcher.process"),
        "nested call inside update receiver must surface: {:?}",
        callees(&analysis)
    );
}

#[test]
fn rooted_java_thread_imports_keep_one_blocking_sleep_in_either_order() {
    for import in [
        "import _root_.java.lang.Thread",
        "import _root_.java.lang.{Thread}",
        "import _root_.java.lang.Thread, scala.util.Try",
        "import scala.util.Try, _root_.java.lang.Thread",
        "import _root_.java.lang.{Thread}, scala.util.Try",
        "import scala.util.Try, _root_.java.lang.{Thread}",
    ] {
        let source = format!("{import}\nobject Clock {{ def pause(): Unit = Thread.sleep(10) }}\n");
        let analysis = run_clean(&source);
        assert_eq!(callees(&analysis), ["Thread.sleep"], "{import}");
        assert_eq!(
            analysis.facts.blocking_sleeps,
            [analysis.facts.calls[0].pos],
            "{import}"
        );
    }
}

#[test]
fn rooted_application_thread_imports_still_shadow_java_lang_thread() {
    for import in [
        "import _root_.application.java.lang.Thread",
        "import _root_.application.java.lang.{Thread}",
    ] {
        let source = format!("{import}\nobject Clock {{ def pause(): Unit = Thread.sleep(10) }}\n");
        let analysis = run_clean(&source);
        assert_eq!(callees(&analysis), ["Thread.sleep"], "{import}");
        assert!(analysis.facts.blocking_sleeps.is_empty(), "{import}");
    }
}

#[test]
fn update_receiver_in_infix_chain_keeps_nested_call() {
    // An `update` receiver in an infix chain keeps the innermost nested
    // call in its callback.
    let source = "object X { def f() = broker ! result onSuccess { _ => update onSuccess { _ => setWatch() } } }";
    let analysis = run_clean(source);
    assert_eq!(function_names(&analysis), ["f"]);
    assert!(
        callees(&analysis).contains(&"setWatch"),
        "nested call inside infix update receiver must surface: {:?}",
        callees(&analysis)
    );
}

#[test]
fn update_modifier_def_in_class_still_registers() {
    // `update def put` is a modifier definition, not an infix receiver:
    // both it and the following plain `def` must register as functions.
    let source =
        "class C {\n  update def put(x: Int): Unit = ()\n  def drop(x: Int): Unit = ()\n}\n";
    let analysis = run_clean(source);
    assert_eq!(function_names(&analysis), ["put", "drop"]);
}

#[test]
fn unbalanced_update_receiver_still_errors() {
    // Dropping the final object closing brace from the ordinary update
    // receiver source must not parse.
    let source = "object X { def f() = { update onSuccess { watcher.process(_) } }";
    assert!(
        run(source).parse_error.is_some(),
        "an unbalanced update receiver must not parse"
    );
}

#[test]
fn soft_names_in_an_operator_position_keep_the_callback() {
    for operator in ["given", "enum", "export"] {
        let source =
            format!("object X {{ def f() = {{ update {operator} {{ x => useIt(x) }} }} }}");
        let analysis = run_clean(&source);
        assert!(callees(&analysis).contains(&"useIt"), "{source}");
    }
    let analysis = run_clean("object X { def f() = { update enum next; useIt() } }");
    assert!(callees(&analysis).contains(&"useIt"));
    run_clean("open enum Status { case Good, Empty }");
    run_clean("transparent case /* note */ class Foo(x: Int)");
    run_clean("open enum Status(val id: Int) { case Good extends Status(0) }");
    for expr in [
        "update enum next(1)",
        "update enum next { x => useIt(x) }",
        "update given(1)",
    ] {
        let source = format!("object X {{ def f() = {{ {expr} }} }}");
        let analysis = run_clean(&source);
        assert!(
            !analysis.facts.types.iter().any(|item| item.name == "next"),
            "{expr}"
        );
    }
}

#[test]
fn a_line_comment_does_not_erase_a_parameter_modifier() {
    let analysis = run_clean("def f(erased // note\nctx: Ctx) = report(ctx)\n");
    assert_eq!(function_names(&analysis), ["f"]);
    assert_eq!(callees(&analysis), ["report"]);
}

#[test]
fn the_next_case_does_not_turn_a_result_into_a_modifier() {
    let source = "object X { def f(p: Int) = p match {\n  case erased if erased > 0 =>\n    erased\n  case _ => 0\n} }\n";
    assert_eq!(function_names(&run_clean(source)), ["f"]);
}

#[test]
fn repeated_if_guards_without_semicolons_keep_both_guard_calls() {
    let source = concat!(
        "object GuardCheck {\n",
        "  def run(values: List[Int]) = for (value <- values if keepPositive(value) if belowLimit(value)) yield report(value)\n",
        "}\n",
    );
    let analysis = run_clean(source);
    assert_eq!(function_names(&analysis), ["run"]);
    assert_eq!(callees(&analysis), ["keepPositive", "belowLimit", "report"]);
    let bad = concat!(
        "object GuardCheck {\n",
        "  def run(values: List[Int]) = for (value <- values if keepPositive(value) if) yield report(value)\n",
        "}\n",
    );
    assert!(
        run(bad).parse_error.is_some(),
        "a guard missing its expression after the second if must not parse"
    );
}
