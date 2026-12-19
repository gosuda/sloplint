//! Racket shapes the pinned tree-sitter-racket 0.25.0 grammar must accept.
//!
//! The vendored grammar under `vendor/tree-sitter-racket` is the
//! published crate unchanged (no patch), so every repro below parses
//! against the published crate too. These tests pin the shapes the
//! sloplint Racket adapter reads: definitions the adapter lowers to
//! functions, comments, and quoted or commented-out datum that must
//! stay transparent.

use std::sync::LazyLock;

use sloplint_core::lang::Lang;
use sloplint_core::role::CodeRole;
use sloplint_syntax::{Analysis, CustomRules, FileInput, Parsers, analyze};

static NO_CUSTOM: LazyLock<CustomRules> =
    LazyLock::new(|| CustomRules::compile(&[]).expect("empty custom rules compile"));

fn run(source: &str) -> Analysis<'_> {
    let input = FileInput {
        lang: Lang::Racket,
        path: "gap.rkt",
        source,
        role: CodeRole::Library,
    };
    analyze(&mut Parsers::new(), &input, &NO_CUSTOM)
}

fn parse_raw(source: &str) -> tree_sitter::Tree {
    let language: tree_sitter::Language = tree_sitter_racket::LANGUAGE.into();
    let mut parser = tree_sitter::Parser::new();
    parser
        .set_language(&language)
        .expect("racket language loads");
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
        "valid Racket must parse cleanly, first error at {:?} in:\n{source}",
        analysis.parse_error
    );
    analysis
}

fn function_names<'a>(analysis: &Analysis<'a>) -> Vec<&'a str> {
    analysis
        .facts
        .functions
        .iter()
        .map(|function| function.name)
        .collect()
}

#[test]
fn lang_line_and_plain_defines_parse() {
    let analysis = run_clean("#lang racket\n(define (square x) (* x x))\n(define plain 42)\n");
    assert_eq!(function_names(&analysis), ["square"]);
}

#[test]
fn lambda_and_named_let_forms_parse() {
    let analysis = run_clean(
        "#lang racket\n(define twice (lambda (x) (+ x x)))\n(define halve (λ (x) (/ x 2)))\n(let loop ([i 0]) (loop i))\n",
    );
    // A `define` around a `lambda` reports both the named definition
    // and the anonymous closure, as with initializers elsewhere.
    assert_eq!(
        function_names(&analysis),
        ["twice", "", "halve", "", "loop"]
    );
}

#[test]
fn branches_loops_imports_and_modules_parse() {
    run_clean(
        "#lang racket\n(require racket/list)\n(provide render)\n(define (render xs) (if (null? xs) '() (for/list ([x xs]) (match x [(list a b) (+ a b)] [_ x]))))\n(module+ test (require rackunit))\n",
    );
}

#[test]
fn comments_and_quoted_datum_parse_without_functions() {
    let analysis = run_clean(
        "#lang racket\n; a line comment\n#| a block comment |#\n#;(define commented-out 1)\n'(define quoted 2)\n`(define quasiquoted ,(datum 3))\n",
    );
    assert!(
        function_names(&analysis).is_empty(),
        "quoted and commented-out defines are datum, not code: {:?}",
        function_names(&analysis)
    );
}

#[test]
fn here_strings_and_reader_forms_parse() {
    run_clean(
        "#lang racket\n(define banner #<<END\nhello\nENDING\nEND\n)\n#s(point 1 2)\n#(1 2 3)\n#hash((a . 1))\n",
    );
}

#[test]
fn contract_and_keyword_params_parse() {
    let analysis = run_clean(
        "#lang racket\n(provide checked)\n(define/contract (checked [x 1] #:flag flag . rest) (->* () () any) (list x flag rest))\n",
    );
    let names = function_names(&analysis);
    assert_eq!(names, ["checked"]);
    let params = &analysis.facts.functions[0].params;
    let rendered: Vec<(&str, bool, bool, bool)> = params
        .iter()
        .map(|param| {
            (
                param.name,
                param.has_default,
                param.keyword_only,
                param.is_variadic,
            )
        })
        .collect();
    assert_eq!(
        rendered,
        [
            ("x", true, false, false),
            ("flag", false, true, false),
            ("rest", false, false, true),
        ],
        "optional, keyword and rest parameters must be classified"
    );
}

#[test]
fn provided_names_are_exported() {
    let analysis =
        run_clean("#lang racket\n(provide shown)\n(define (shown) 1)\n(define (hidden) 2)\n");
    let visibility: Vec<(&str, bool)> = analysis
        .facts
        .functions
        .iter()
        .map(|function| {
            (
                function.name,
                function.visibility == sloplint_core::facts::Visibility::Exported,
            )
        })
        .collect();
    assert_eq!(visibility, [("shown", true), ("hidden", false)]);
}

#[test]
fn unterminated_forms_still_report_a_parse_error() {
    let source = "(define (broken x)\n";
    let analysis = run(source);
    assert!(!analysis.timed_out, "unterminated define timed out");
    assert!(
        parse_raw(source).root_node().has_error(),
        "unterminated define must leave a raw recovery node"
    );
    assert!(
        analysis.parse_error.is_some(),
        "an unterminated define must still be a parse error"
    );
}

#[test]
fn define_contract_lambda_initializer_reports_params() {
    let analysis = run_clean(
        "#lang racket\n(define/contract checked (->* (number?) number?) (lambda (x) (* x 2)))\n",
    );
    let names = function_names(&analysis);
    assert_eq!(names[0], "checked");
    assert_eq!(analysis.facts.functions[0].params[0].name, "x");
}

#[test]
fn curried_defines_report_the_innermost_name_and_params() {
    let analysis = run_clean("#lang racket\n(define ((adder a) b) (+ a b))\n");
    let names = function_names(&analysis);
    assert_eq!(names, ["adder"]);
    let params = &analysis.facts.functions[0].params;
    assert_eq!(params[0].name, "a");
}

#[test]
fn long_form_quote_stays_datum() {
    let analysis = run_clean(
        "#lang racket\n(define (real x) x)\n(quote (define (hidden x) x))\n(quasiquote (define (also-hidden x) x))\n",
    );
    assert_eq!(function_names(&analysis), ["real"]);
}

#[test]
fn nested_defines_are_local_bindings() {
    let analysis = run_clean(
        "#lang racket\n(provide outer)\n(define (outer x) (define (helper y) y) (helper x))\n",
    );
    let vis: Vec<(&str, bool)> = analysis
        .facts
        .functions
        .iter()
        .map(|function| {
            (
                function.name,
                function.visibility == sloplint_core::facts::Visibility::Exported,
            )
        })
        .collect();
    assert_eq!(vis, [("outer", true), ("helper", false)]);
}

#[test]
fn rename_out_exports_the_local_name() {
    let analysis = run_clean(
        "#lang racket\n(provide (rename-out [local exported-alias]))\n(define (local) 1)\n",
    );
    assert_eq!(
        analysis.facts.functions[0].visibility,
        sloplint_core::facts::Visibility::Exported
    );
}

#[test]
fn unquote_escapes_a_quasiquote_back_to_code() {
    // `begin` gives the escape a valid expression-position body.
    let analysis = run_clean(
        "#lang racket\n(quasiquote (a (unquote (begin (define (inside x) x) inside)) (b (unquote (lambda (y) y)))))\n",
    );
    let names = function_names(&analysis);
    assert!(
        names.contains(&"inside"),
        "an unquoted define inside a quasiquote is code: {names:?}"
    );
}

#[test]
fn box_and_calls_keep_code_arguments() {
    // `(box ...)` is an ordinary call, not datum — only `#&` boxes are.
    let analysis =
        run_clean("#lang racket\n(box (lambda (x) x))\n(define f (box (lambda (x) x)))\n");
    let names = function_names(&analysis);
    assert_eq!(
        names.iter().filter(|n| n.is_empty()).count(),
        2,
        "lambdas passed to calls still produce facts: {names:?}"
    );
}

#[test]
fn define_contract_middle_lambda_is_not_the_initializer() {
    // A lambda-headed list in a non-final position (here the contract
    // slot) is not the initializer — only the last code child counts.
    let analysis = run_clean("#lang racket\n(define/contract checked (lambda (x) x) 5)\n");
    assert!(
        !function_names(&analysis).contains(&"checked"),
        "a constant with a contract lambda must not read as a function"
    );
}

#[test]
fn cross_family_escapes_stay_datum() {
    // `unsyntax` does not escape `quasiquote`, and `unquote` does not
    // escape `quasisyntax` — the escaped forms stay literal data.
    let analysis = run_clean(
        "#lang racket\n(quasiquote (a (unsyntax (define (q x) x))))\n(quasisyntax (b (unquote (define (s x) x))))\n",
    );
    let names = function_names(&analysis);
    assert!(
        !names.contains(&"q") && !names.contains(&"s"),
        "cross-family escapes are datum, not code: {names:?}"
    );
}

#[test]
fn escapes_scan_through_cross_family_literals() {
    // A quasi form scans its whole template: an `unquote` nested inside
    // a literal `unsyntax` list still escapes the `quasiquote`, and an
    // `unsyntax` inside `unquote` still escapes the `quasisyntax`.
    let analysis = run_clean(
        "#lang racket\n(quasiquote (a (unsyntax (unquote (begin (define (q x) x))))))\n(quasisyntax (b (unquote (unsyntax (begin (define (s x) x))))))\n",
    );
    let names = function_names(&analysis);
    assert!(
        names.contains(&"q") && names.contains(&"s"),
        "same-family escapes nested in literal wrappers are code: {names:?}"
    );
}

#[test]
fn escapes_inside_a_quoted_quasiquote_stay_datum() {
    // The outer `quote` makes the whole `quasiquote` literal — escapes
    // it would pair with are never evaluated.
    let analysis = run_clean(
        "#lang racket\n(quote (quasiquote (a (unsyntax (unquote (begin (define (q x) x) q))))))\n",
    );
    assert!(
        !function_names(&analysis).contains(&"q"),
        "a quasiquote inside a plain quote is all datum"
    );
}

#[test]
fn unquote_and_unsyntax_without_a_quasi_are_calls() {
    // Outside a template, `unquote`/`unsyntax` are ordinary callee names
    // — their argument expressions are code.
    let analysis = run_clean("#lang racket\n(define (unquote f) f)\n(unquote (lambda (x) x))\n");
    assert!(
        analysis
            .facts
            .functions
            .iter()
            .any(|f| f.params.iter().any(|p| p.name == "x")),
        "the lambda passed to `unquote` is code: {:?}",
        analysis
            .facts
            .functions
            .iter()
            .map(|f| f.name)
            .collect::<Vec<_>>()
    );
}

#[test]
fn an_escape_inside_an_escaped_nested_quasi_is_code() {
    // `(a '(b ,(f `(c ,(lambda (x) x)))))`: the outer unquote escapes
    // back to code, where the inner quasiquote evaluates its own
    // unquote — the lambda is linted.
    let analysis = run_clean(
        "#lang racket\n(quasiquote (a (quote (b (unquote (f (quasiquote (c (unquote (lambda (x) x))))))))))\n",
    );
    assert!(
        analysis
            .facts
            .functions
            .iter()
            .any(|f| f.params.iter().any(|p| p.name == "x")),
        "escapes re-enter code through nested quasis: {:?}",
        analysis
            .facts
            .functions
            .iter()
            .map(|f| f.name)
            .collect::<Vec<_>>()
    );
}

#[test]
fn a_literal_wrapping_the_pairing_escape_stays_code() {
    // `(a '(b ,(c ,L)))`: the outer unquote pairs through the quote,
    // its body `(c ,L)` is code — the quote wraps the escape form, not
    // the escape's body — so the inner unquote's argument is linted.
    let analysis = run_clean(
        "#lang racket\n(define (c q) q)\n(quasiquote (a (quote (b (unquote (c (unquote (lambda (x) x))))))))\n",
    );
    assert!(
        analysis
            .facts
            .functions
            .iter()
            .any(|f| f.params.iter().any(|p| p.name == "x")),
        "a literal above the paired escape cannot hide its body: {:?}",
        analysis
            .facts
            .functions
            .iter()
            .map(|f| f.name)
            .collect::<Vec<_>>()
    );
}

#[test]
fn a_syntax_literal_wrapping_the_pairing_unsyntax_stays_code() {
    // The syntax-family mirror: `#`(... 'syntax ... #,(c #,L))` — the
    // outer unsyntax pairs through `syntax`, so L is code.
    let analysis = run_clean(
        "#lang racket\n(define (c q) q)\n(quasisyntax (a (syntax (b (unsyntax (c (unsyntax (lambda (x) x))))))))\n",
    );
    assert!(
        analysis
            .facts
            .functions
            .iter()
            .any(|f| f.params.iter().any(|p| p.name == "x")),
        "a literal above the paired escape cannot hide its body: {:?}",
        analysis
            .facts
            .functions
            .iter()
            .map(|f| f.name)
            .collect::<Vec<_>>()
    );
}

#[test]
fn hash_literal_contents_stay_datum() {
    // This `unquote`-shaped key in the dotted entry
    // `(((unquote ...) . 1))` of the quasiquoted `#hash` stays datum.
    let analysis = run_clean(
        "#lang racket\n(quasiquote (list #hash(((unquote (let () (define (h x) x) h)) . 1))))\n",
    );
    assert!(
        !function_names(&analysis).contains(&"h"),
        "the dotted-entry key of the quasiquoted `#hash` stays datum"
    );
}

#[test]
fn quasiquoted_hash_key_stays_datum_but_value_is_code() {
    let key_analysis = run_clean("#lang racket\n`#hash((,(let () (define (key x) x) key) . 1))\n");
    assert!(
        !function_names(&key_analysis).contains(&"key"),
        "a quasiquoted `#hash` key stays datum: {:?}",
        function_names(&key_analysis)
    );
    let value_analysis =
        run_clean("#lang racket\n`#hash((k . ,(let () (define (used x) x) used)))\n");
    assert!(
        function_names(&value_analysis).contains(&"used"),
        "a quasiquoted `#hash` value escape is code: {:?}",
        function_names(&value_analysis)
    );
    let call_analysis = run_clean("#lang racket\n`#hash((k . ,(add1 1)))\n");
    assert!(
        callees(&call_analysis).contains(&"add1"),
        "a quasiquoted `#hash` value escape is a call: {:?}",
        callees(&call_analysis)
    );
}

#[test]
fn ordinary_hash_literal_contents_stay_datum() {
    let analysis =
        run_clean("#lang racket\n#hash((k . ,(let () (define (ordinary x) x) ordinary)))\n");
    assert!(
        !function_names(&analysis).contains(&"ordinary"),
        "an ordinary literal hash contributes no functions from its contents: {:?}",
        function_names(&analysis)
    );
}

#[test]
fn unsyntax_escapes_a_quasisyntax_back_to_code() {
    let analysis = run_clean(
        "#lang racket\n(quasisyntax (a (unsyntax (begin (define (inside x) x) inside))))\n",
    );
    assert!(
        function_names(&analysis).contains(&"inside"),
        "an unsyntax define inside a quasisyntax is code"
    );
}

#[test]
fn splicing_let_definitions_are_provided() {
    let analysis =
        run_clean("#lang racket\n(provide checked)\n(splicing-let () (define (checked) 1))\n");
    let checked = analysis
        .facts
        .functions
        .iter()
        .find(|function| function.name == "checked")
        .expect("spliced define is a function");
    assert_eq!(
        checked.visibility,
        sloplint_core::facts::Visibility::Exported
    );
}

#[test]
fn submodule_define_does_not_inherit_the_parent_export() {
    // `local` is provided at file level; the same name inside a
    // submodule is a different binding and stays private.
    let analysis = run_clean(
        "#lang racket\n(provide (rename-out [local alias]))\n(define (local) 1)\n(module sub racket\n  (define (local) 2))\n",
    );
    let vis: Vec<bool> = analysis
        .facts
        .functions
        .iter()
        .filter(|function| function.name == "local")
        .map(|function| function.visibility == sloplint_core::facts::Visibility::Exported)
        .collect();
    assert_eq!(vis, [true, false]);
}

fn callees<'a>(analysis: &Analysis<'a>) -> Vec<&'a str> {
    analysis
        .facts
        .calls
        .iter()
        .map(|call| call.callee)
        .collect()
}

#[test]
fn only_evaluated_operands_become_calls() {
    let analysis = run_clean(concat!(
        "#lang racket/base\n",
        "(require racket/match)\n",
        "(define (run v)\n",
        "  '(sleep 1)\n",
        "  `(f ,(g 1))\n",
        "  #(h 1)\n",
        "  (quote (k 2))\n",
        "  (let ([x (p 1)]) (q x))\n",
        "  (cond [(even? v) (r v)] [else v])\n",
        "  (lambda (s [t (u)]) s)\n",
        "  (match v [(list a b) (z a)] [_ v]))\n",
        "(define-syntax-rule (m y) (n y))\n",
    ));
    assert_eq!(
        callees(&analysis),
        ["g", "p", "q", "even?", "r", "u", "z"],
        "data, binding clauses, formals, patterns and macro templates are not applications"
    );
}

#[test]
fn local_bindings_shadow_module_variables() {
    let analysis = run_clean(concat!(
        "#lang racket/base\n",
        "(define count 0)\n",
        "(define (inner) (define count 1) (set! count 2) count)\n",
        "(define (clause) (let ([count 1]) (set! count 2) count))\n",
        "(define (param count) (set! count 2) count)\n",
        "(define (global) (set! count 3))\n",
    ));
    let writes: Vec<u32> = analysis
        .facts
        .ambient
        .iter()
        .filter(|site| site.kind == sloplint_core::facts::AmbientKind::GlobalWrite)
        .map(|site| site.pos.line)
        .collect();
    assert_eq!(
        writes,
        [6],
        "only the unshadowed set! writes the module variable"
    );
}

#[test]
fn typed_racket_binders_carry_their_types() {
    let analysis = run_clean(
        "#lang typed/racket\n(define (route [origin : String] [hops : Integer 3]) : String origin)\n",
    );
    let params: Vec<(
        &str,
        Option<&str>,
        sloplint_core::facts::PrimitiveKind,
        bool,
    )> = analysis.facts.functions[0]
        .params
        .iter()
        .map(|param| {
            (
                param.name,
                param.ty,
                param.primitive_kind,
                param.has_default,
            )
        })
        .collect();
    assert_eq!(
        params,
        [
            (
                "origin",
                Some("String"),
                sloplint_core::facts::PrimitiveKind::Str,
                false
            ),
            (
                "hops",
                Some("Integer"),
                sloplint_core::facts::PrimitiveKind::Int,
                true
            ),
        ]
    );
}

#[test]
fn malformed_forms_lower_to_nothing() {
    let analysis = run_clean("#lang racket/base\n(define)\n(define x)\n(let ([]) 1)\n()\n(set!)\n");
    assert!(
        analysis.facts.functions.is_empty() && analysis.facts.calls.is_empty(),
        "incomplete forms are neither definitions nor applications"
    );
}
