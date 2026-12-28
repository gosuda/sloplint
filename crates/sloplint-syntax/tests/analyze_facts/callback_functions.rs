//! Anonymous callbacks are their own function: control flow inside a callback
//! scores on the callback, callback parameters shadow file-scope names, and
//! writes inside a callback carry that callback as their function.

use sloplint_core::facts::{AmbientKind, Visibility};
use sloplint_core::lang::Lang;

use super::support::run_clean;

const NESTED: &str = "function outer() {\nitems.forEach((x) => {\nif (x) {\nfor (const y of x) {\nif (y) {\ny();\n}\n}\n}\n});\n}\n";

const NAMED_JS: &str = "const handler = (x) => {\nreturn x;\n};\n";
const NAMED_TS: &str = "const handler = (x: number): number => {\nreturn x;\n};\n";

const SHADOWED: &str =
    "let counter = 0;\nfunction f(xs) {\nxs.forEach((counter) => {\ncounter = 1;\n});\n}\n";
const CAPTURED: &str = "let counter = 0;\nxs.forEach(() => {\ncounter++;\n});\n";
const SHADOWED_TOP: &str = "let counter = 0;\nxs.forEach((counter) => {\ncounter++;\n});\n";

fn nested_scores_on_the_callback(lang: Lang, path: &str) {
    let analysis = run_clean(lang, path, NESTED);
    let functions = &analysis.facts.functions;
    assert_eq!(
        functions.len(),
        2,
        "{path}: outer plus one unnamed callback: {}",
        functions.len()
    );
    let outer = functions
        .iter()
        .find(|f| f.name == "outer")
        .unwrap_or_else(|| panic!("{path} keeps a function named outer"));
    assert_eq!(
        outer.cognitive, 0,
        "{path}: the callback nests, outer stays flat"
    );
    let callback = functions
        .iter()
        .find(|f| f.name.is_empty())
        .unwrap_or_else(|| panic!("{path} emits the callback with an empty name"));
    assert!(
        callback.cognitive > outer.cognitive,
        "{path}: the nested score lands on the callback: {}",
        callback.cognitive
    );
    assert!(
        callback.max_depth >= 2,
        "{path}: the callback keeps its own depth: {}",
        callback.max_depth
    );
    let params: Vec<&str> = callback.params.iter().map(|p| p.name).collect();
    assert_eq!(params, ["x"], "{path}: the callback keeps its parameter");
}

#[test]
fn js_nested_callback_scores_on_the_callback() {
    nested_scores_on_the_callback(Lang::JavaScript, "app.js");
}

#[test]
fn ts_nested_callback_scores_on_the_callback() {
    nested_scores_on_the_callback(Lang::TypeScript, "mod.ts");
}

fn named_handler_keeps_its_name(lang: Lang, path: &str, source: &str) {
    let analysis = run_clean(lang, path, source);
    let functions = &analysis.facts.functions;
    assert_eq!(
        functions.len(),
        1,
        "{path}: one bound closure, no extra fact: {}",
        functions.len()
    );
    assert_eq!(
        functions[0].name, "handler",
        "{path}: the bound closure keeps its name"
    );
}

#[test]
fn js_named_handler_is_unchanged() {
    named_handler_keeps_its_name(Lang::JavaScript, "app.js", NAMED_JS);
}

#[test]
fn ts_named_handler_is_unchanged() {
    named_handler_keeps_its_name(Lang::TypeScript, "mod.ts", NAMED_TS);
}

fn global_writes(lang: Lang, path: &str, source: &str) -> (usize, usize) {
    let analysis = run_clean(lang, path, source);
    let mut scoped = 0;
    let mut ambient = 0;
    for site in &analysis.facts.ambient {
        if site.kind == AmbientKind::GlobalWrite {
            if site.in_function.is_some() {
                scoped += 1;
            } else {
                ambient += 1;
            }
        }
    }
    (scoped, ambient)
}

fn shadowed_param_writes_nothing(lang: Lang, path: &str) {
    let analysis = run_clean(lang, path, SHADOWED);
    let callback = analysis
        .facts
        .functions
        .iter()
        .find(|f| f.name.is_empty())
        .unwrap_or_else(|| panic!("{path} emits the callback with an empty name"));
    let params: Vec<&str> = callback.params.iter().map(|p| p.name).collect();
    assert_eq!(
        params,
        ["counter"],
        "{path}: the callback takes the shadowing parameter"
    );
    let (scoped, ambient) = global_writes(lang, path, SHADOWED);
    assert_eq!(
        (scoped, ambient),
        (0, 0),
        "{path}: the parameter shadows the file-scope name"
    );
}

#[test]
fn js_callback_param_shadows_the_global() {
    shadowed_param_writes_nothing(Lang::JavaScript, "app.js");
}

#[test]
fn ts_callback_param_shadows_the_global() {
    shadowed_param_writes_nothing(Lang::TypeScript, "mod.ts");
}

fn captured_mutation_belongs_to_the_callback(lang: Lang, path: &str) {
    let (scoped, ambient) = global_writes(lang, path, CAPTURED);
    assert_eq!(
        (scoped, ambient),
        (1, 0),
        "{path}: the module-scope write lands in the callback"
    );
}

#[test]
fn js_captured_mutation_is_in_function() {
    captured_mutation_belongs_to_the_callback(Lang::JavaScript, "app.js");
}

#[test]
fn ts_captured_mutation_is_in_function() {
    captured_mutation_belongs_to_the_callback(Lang::TypeScript, "mod.ts");
}

const DECORATED_FIELD_JS: &str = "class Svc {\n@dec load = (id) => fetchOne(id);\n}\n";
const PLAIN_FIELD_JS: &str = "class Svc {\nload = (id) => fetchOne(id);\n}\n";
const DECORATED_FIELD_TS: &str =
    "class Svc {\n@Memoize() load = (id: string) => fetchOne(id);\n}\n";
const PLAIN_FIELD_TS: &str = "class Svc {\nload = (id: string) => fetchOne(id);\n}\n";

fn field_arrow(lang: Lang, path: &str, source: &str) -> bool {
    let analysis = run_clean(lang, path, source);
    let function = analysis
        .facts
        .functions
        .iter()
        .find(|f| f.name == "load")
        .unwrap_or_else(|| panic!("{path}: the field arrow keeps its name"));
    function.is_decorated
}

#[test]
fn js_decorated_field_arrow_is_decorated() {
    assert!(
        field_arrow(Lang::JavaScript, "app.js", DECORATED_FIELD_JS),
        "decorators sit on the field, not the arrow"
    );
}

#[test]
fn js_plain_field_arrow_is_not_decorated() {
    assert!(
        !field_arrow(Lang::JavaScript, "app.js", PLAIN_FIELD_JS),
        "the neighbour without a decorator stays plain"
    );
}

#[test]
fn ts_decorated_field_arrow_is_decorated() {
    assert!(
        field_arrow(Lang::TypeScript, "mod.ts", DECORATED_FIELD_TS),
        "decorators sit on the field, not the arrow"
    );
}

#[test]
fn ts_plain_field_arrow_is_not_decorated() {
    assert!(
        !field_arrow(Lang::TypeScript, "mod.ts", PLAIN_FIELD_TS),
        "the neighbour without a decorator stays plain"
    );
}

const NESTED_BOUND: &str = "function outer(xs) {\nconst check = (x) => {\nif (x) {\nif (x.a) {\nif (x.b) {\nreturn 1;\n}\n}\n}\n};\nxs.forEach(check);\n}\n";

fn nested_bound_closure_is_own_function(lang: Lang, path: &str) {
    let analysis = run_clean(lang, path, NESTED_BOUND);
    let functions = &analysis.facts.functions;
    assert_eq!(
        functions.len(),
        2,
        "{path}: a declarator-bound closure is its own function"
    );
    let outer = functions
        .iter()
        .find(|f| f.name == "outer")
        .unwrap_or_else(|| panic!("{path} keeps a function named outer"));
    let check = functions
        .iter()
        .find(|f| f.name == "check")
        .unwrap_or_else(|| panic!("{path} names the bound closure check"));
    assert_eq!(
        check.visibility,
        Visibility::Private,
        "{path}: a block-local binding stays private"
    );
    assert_eq!(
        outer.cognitive, 0,
        "{path}: the nested control flow no longer scores on outer"
    );
    assert!(
        check.cognitive > 0 && check.max_depth >= 2,
        "{path}: the nested control flow scores on the closure"
    );
}

#[test]
fn js_nested_bound_closure_is_own_function() {
    nested_bound_closure_is_own_function(Lang::JavaScript, "app.js");
}

#[test]
fn ts_nested_bound_closure_is_own_function() {
    nested_bound_closure_is_own_function(Lang::TypeScript, "mod.ts");
}

const BOUND_SHADOWED: &str = "let counter = 0;\nfunction f(xs) {\nconst bump = (counter) => {\ncounter = 1;\n};\nbump(xs);\n}\n";

fn bound_param_writes_nothing(lang: Lang, path: &str) {
    let (scoped, ambient) = global_writes(lang, path, BOUND_SHADOWED);
    assert_eq!(
        (scoped, ambient),
        (0, 0),
        "{path}: the bound closure parameter shadows the file-scope name"
    );
}

#[test]
fn js_bound_closure_param_shadows_the_global() {
    bound_param_writes_nothing(Lang::JavaScript, "app.js");
}

#[test]
fn ts_bound_closure_param_shadows_the_global() {
    bound_param_writes_nothing(Lang::TypeScript, "mod.ts");
}

fn top_param_writes_nothing(lang: Lang, path: &str) {
    let analysis = run_clean(lang, path, SHADOWED_TOP);
    let callback = analysis
        .facts
        .functions
        .iter()
        .find(|f| f.name.is_empty())
        .unwrap_or_else(|| panic!("{path} emits the callback with an empty name"));
    let params: Vec<&str> = callback.params.iter().map(|p| p.name).collect();
    assert_eq!(
        params,
        ["counter"],
        "{path}: the callback takes the shadowing parameter"
    );
    let (scoped, ambient) = global_writes(lang, path, SHADOWED_TOP);
    assert_eq!(
        (scoped, ambient),
        (0, 0),
        "{path}: the file-scope parameter shadows the file-scope name"
    );
}

#[test]
fn js_top_callback_param_shadows_the_global() {
    top_param_writes_nothing(Lang::JavaScript, "app.js");
}

#[test]
fn ts_top_callback_param_shadows_the_global() {
    top_param_writes_nothing(Lang::TypeScript, "mod.ts");
}

fn wrapper_reported(lang: Lang, path: &str, source: &str) -> bool {
    let analysis = run_clean(lang, path, source);
    let mut config = sloplint_core::Config::default();
    config.project.strictness = sloplint_core::Strictness::Strict;
    let rules = sloplint_core::RuleSet::new(&config, &sloplint_core::RuleFilter::default())
        .expect("strict rules resolve");
    rules
        .check_file(&analysis.facts)
        .iter()
        .any(|finding| finding.rule.as_ref() == "slop/passthrough-wrapper" && finding.line == 1)
}


#[test]
fn ts_computed_and_numeric_object_callbacks_stay_functions() {
    let source = "const key = 'load';\nconst callbacks = {\n[key]: () => {\nreturn 1;\n},\n0: () => {\nreturn 2;\n},\n};\n";
    let analysis = run_clean(Lang::TypeScript, "mod.ts", source);
    let callbacks: Vec<&sloplint_core::facts::Function<'_>> = analysis
        .facts
        .functions
        .iter()
        .filter(|function| function.name.is_empty())
        .collect();
    assert_eq!(
        callbacks.len(),
        2,
        "computed and numeric object arrows remain anonymous function facts: {:?}",
        analysis.facts.functions
    );
}

#[test]
fn web_callbacks_resolve_captures_before_and_after_sibling_scopes() {
    for (lang, path) in [
        (Lang::JavaScript, "src/app.js"),
        (Lang::TypeScript, "src/app.ts"),
    ] {
        for (scope, report) in [
            (
                "function outer({render}) { return () => consume(render); }",
                true,
            ),
            (
                "function outer({key: [render]}) { return () => consume(render); }",
                true,
            ),
            (
                "function outer({render: other}) { return () => consume(render); }",
                false,
            ),
            (
                "function outer() { const f = () => consume(render); const render = 0; return f; }",
                true,
            ),
            (
                "function outer() { consume(render); if (ready) { var render = 0; } }",
                true,
            ),
            (
                "function outer() { { const render = 0; consume(render); } consume(render); }",
                false,
            ),
            (
                "function outer() { consume(render); { const render = 0; consume(render); } }",
                false,
            ),
            (
                "function outer() { const f = (render) => consume(render); const g = () => consume(render); }",
                false,
            ),
            (
                "function outer(render) { const f = (render) => consume(render); const g = () => consume(render); }",
                true,
            ),
            (
                "function outer() { const f = (render) => consume(render); return render; }",
                false,
            ),
            (
                "function outer() { const f = (render) => () => consume(render); }",
                true,
            ),
        ] {
            let source = format!("function render(s) {{ return format(s); }}\n{scope}\n");
            assert_eq!(
                wrapper_reported(lang, path, &source),
                report,
                "{path}: {source}"
            );
        }
    }
}

#[test]
fn local_arrow_declaration_is_not_a_shadow_of_itself() {
    for declaration in ["const", "var"] {
        let source = format!(
            "function outer() {{ {declaration} render = s => format(s); consume(render); }}\n"
        );
        assert!(
            !wrapper_reported(Lang::JavaScript, "src/app.js", &source),
            "{source}"
        );
    }
}

#[test]
fn local_wrapper_reads_resolve_to_the_innermost_declaration() {
    for (lang, path) in [
        (Lang::JavaScript, "src/app.js"),
        (Lang::TypeScript, "src/app.ts"),
    ] {
        for (source, report) in [
            (
                "function outer() { { const render = s => format(s);\nconsume(render); }\nconst render = 0;\nreturn render;\n}\n",
                false,
            ),
            (
                "function outer() { { const render = s => format(s); }\nconst render = 0;\nreturn render;\n}\n",
                true,
            ),
            (
                "function outer() { { const render = s => format(s); }\nconst render = 0;\nconsume(render);\n}\n",
                true,
            ),
            (
                "function outer() { { const render = s => format(s); consume(render); } const render = 0; return render; }\n",
                false,
            ),
            (
                "function outer(render) { { const render = s => format(s); consume(render); } return render; }\n",
                false,
            ),
            (
                "function outer(render) { { const render = s => format(s); } return consume(render); }\n",
                true,
            ),
            (
                "function outer() { const render = 0; { const render = s => format(s); { consume(render); } } return render; }\n",
                false,
            ),
            (
                "function outer() { { const render = s => format(s); const f = () => consume(render); f(); } const render = 0; }\n",
                false,
            ),
            (
                "function outer() { { const f = () => consume(render); const render = s => format(s); f(); } }\n",
                false,
            ),
            (
                "function outer() { const render = s => format(s); { const render = 0; consume(render); } }\n",
                true,
            ),
            (
                "function outer() { { const render = s => format(s); } consume(render); }\n",
                true,
            ),
            (
                "function outer() { { const render = s => format(s); } const g = () => consume(render); const render = 0; return g; }\n",
                true,
            ),
            (
                "function outer() { { const render = s => format(s); } }\nfunction other() { consume(render); }\n",
                true,
            ),
        ] {
            assert_eq!(
                wrapper_reported(lang, path, source),
                report,
                "{path}: {source}"
            );
        }
    }
}

#[test]
fn body_var_does_not_shadow_a_callback_in_a_parameter_default() {
    let source = "function render(s) { return format(s); }\nfunction outer(callback = render) { var render = 0; return callback; }\n";
    assert!(!wrapper_reported(Lang::JavaScript, "src/app.js", source));
}

#[test]
fn rust_capture_stops_at_function_items_and_closure_ends() {
    for (body, report) in [
        (
            "fn outer() { let a = |render: fn(i32) -> i32| sink(render); let b = || sink(render); }",
            false,
        ),
        (
            "fn outer() { let a = |render: fn(i32) -> i32| sink(render); let b = render; }",
            false,
        ),
        (
            "fn outer(render: fn(i32) -> i32) { let a = |render: fn(i32) -> i32| sink(render); let b = || sink(render); }",
            true,
        ),
        (
            "fn outer(render: fn(i32) -> i32) { let a = || { fn free() { sink(render); } }; }",
            false,
        ),
        ("fn outer() { let render = || sink(render); }", false),
        (
            "fn outer() { let render = || 0; let held = || sink(render); }",
            true,
        ),
    ] {
        let source = format!("fn render(s: i32) -> i32 {{ format(s) }}\n{body}\n");
        assert_eq!(
            wrapper_reported(Lang::Rust, "src/lib.rs", &source),
            report,
            "{source}"
        );
    }
}

#[test]
fn block_parameters_shadow_without_counting_an_extra_function() {
    for (tail, report) in [("", true), ("  display(render)\n", false)] {
        let source = format!(
            "def render(s)\n  format(s)\nend\ndef show\n  [1].each do |render|\n    display(render)\n  end\n{tail}end\n"
        );
        let analysis = run_clean(Lang::Ruby, "src/app.rb", &source);
        assert_eq!(
            analysis.facts.functions.len(),
            2,
            "only the two methods define functions"
        );
        assert_eq!(
            wrapper_reported(Lang::Ruby, "src/app.rb", &source),
            report,
            "{source}"
        );
    }
}
