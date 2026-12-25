//! Valid JavaScript and TypeScript that the published tree-sitter grammars rejected.
//!
//! Each source here is valid code. The vendored grammars (`vendor/tree-sitter-javascript`,
//! `vendor/tree-sitter-typescript`) must parse it with no error node, keep the tree shapes
//! the language adapters read, and still reject code that is invalid.

use sloplint_core::facts::{AmbientKind, ImportKind, Visibility};
use sloplint_core::lang::Lang;
use sloplint_core::role::CodeRole;
use sloplint_core::{Confidence, CustomRuleSpec, Severity};
use sloplint_syntax::{Analysis, CustomRules, FileInput, Parsers, analyze};
use std::sync::LazyLock;

/// JavaScript, TypeScript and TSX: every grammar that parses a script.
const SCRIPT_LANGS: [(Lang, &str); 3] = [
    (Lang::JavaScript, "a.js"),
    (Lang::TypeScript, "a.ts"),
    (Lang::Tsx, "a.tsx"),
];

/// The TypeScript grammars only.
pub(super) const TS_LANGS: [(Lang, &str); 2] = [(Lang::TypeScript, "a.ts"), (Lang::Tsx, "a.tsx")];

static NO_CUSTOM: LazyLock<CustomRules> =
    LazyLock::new(|| CustomRules::compile(&[]).expect("empty custom rules compile"));

fn analyze_with<'s>(
    custom: &'s CustomRules,
    lang: Lang,
    path: &'s str,
    source: &'s str,
) -> Analysis<'s> {
    let input = FileInput {
        lang,
        path,
        source,
        role: CodeRole::Library,
    };
    analyze(&mut Parsers::new(), &input, custom)
}

fn run<'s>(lang: Lang, path: &'s str, source: &'s str) -> Analysis<'s> {
    analyze_with(&NO_CUSTOM, lang, path, source)
}

/// first_error_pos cannot see hidden MISSING recovery nodes, so a clean
/// `parse_error` alone could false-green; the raw tree must be healthy too.
fn parse_raw(lang: Lang, source: &str) -> tree_sitter::Tree {
    let language: tree_sitter::Language = match lang {
        Lang::TypeScript => tree_sitter_typescript::LANGUAGE_TYPESCRIPT,
        Lang::Tsx => tree_sitter_typescript::LANGUAGE_TSX,
        Lang::JavaScript => tree_sitter_javascript::LANGUAGE,
        other => panic!("parse_raw: unexpected {other:?}"),
    }
    .into();
    let mut parser = tree_sitter::Parser::new();
    parser
        .set_language(&language)
        .expect("js/ts language loads");
    parser.parse(source, None).expect("parser returns a tree")
}

fn assert_raw_clean(lang: Lang, source: &str) {
    let tree = parse_raw(lang, source);
    let root = tree.root_node();
    assert!(
        !root.has_error() && !root.to_sexp().contains("MISSING"),
        "raw tree must be error-free, sexp: {}",
        root.to_sexp()
    );
}

fn raw_node_texts(lang: Lang, source: &str, kind: &str) -> Vec<String> {
    let tree = parse_raw(lang, source);
    let root = tree.root_node();
    assert!(
        !root.has_error() && !root.to_sexp().contains("MISSING"),
        "{lang:?} raw tree must be error-free, sexp: {}",
        root.to_sexp()
    );
    let mut out = Vec::new();
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        if node.kind() == kind {
            out.push(source[node.byte_range()].to_string());
        }
        let mut cursor = node.walk();
        let children: Vec<_> = node.children(&mut cursor).collect();
        for child in children.into_iter().rev() {
            stack.push(child);
        }
    }
    out
}

pub(super) fn run_clean<'s>(lang: Lang, path: &'s str, source: &'s str) -> Analysis<'s> {
    assert_raw_clean(lang, source);
    let analysis = run(lang, path, source);
    assert!(
        analysis.parse_error.is_none(),
        "{lang:?} must parse {source:?} cleanly, first error at {:?}",
        analysis.parse_error
    );
    analysis
}

fn assert_parse_error(lang: Lang, path: &str, source: &str) {
    let tree = parse_raw(lang, source);
    let root = tree.root_node();
    assert!(
        root.has_error(),
        "{lang:?} raw tree must reject the invalid source {source:?}, sexp: {}",
        root.to_sexp()
    );
    let analysis = run(lang, path, source);
    assert!(
        analysis.parse_error.is_some(),
        "{lang:?} must reject the invalid source {source:?}"
    );
}

fn query_spec(language: &str, query: &str) -> CustomRuleSpec {
    CustomRuleSpec {
        id: "custom/probe".to_string(),
        language: language.to_string(),
        grammar: None,
        severity: Severity::Minor,
        confidence: Confidence::Medium,
        message: "probe".to_string(),
        why: "probe".to_string(),
        fix: "probe".to_string(),
        query: query.to_string(),
        include: Vec::new(),
        exclude: Vec::new(),
    }
}

/// Texts captured as `@name` by `query` on a clean parse of `source`, in match order.
pub(super) fn captures(lang: Lang, path: &str, source: &str, query: &str) -> Vec<String> {
    let key = if lang == Lang::JavaScript {
        "javascript"
    } else {
        "typescript"
    };
    let custom = CustomRules::compile(&[query_spec(key, query)]).expect("probe query compiles");
    let analysis = analyze_with(&custom, lang, path, source);
    assert!(
        analysis.parse_error.is_none(),
        "{lang:?} must parse {source:?} cleanly, first error at {:?}",
        analysis.parse_error
    );
    analysis
        .custom_hits
        .iter()
        .flat_map(|hit| {
            hit.captures
                .iter()
                .filter(|(name, _)| *name == "name")
                .map(|(_, text)| (*text).to_string())
        })
        .collect()
}

#[test]
fn tagged_template_invalid_escapes_parse_in_every_script_grammar() {
    let sources = [
        "const a = String.raw`[0]\\x`;\n",
        "const a = String.raw`.\\undefined`;\n",
        "const a = String.raw`\\u`;\n",
        "const a = String.raw`\\u{`;\n",
        "const a = String.raw`\\u{12`;\n",
        "const a = String.raw`\\x4`;\n",
        "const a = String.raw`\\u12`;\n",
        "const a = String.raw`\\xZ and \\u{ and \\u1`;\n",
    ];
    for (lang, path) in SCRIPT_LANGS {
        for source in sources {
            run_clean(lang, path, source);
        }
    }
}

#[test]
fn template_escapes_keep_the_escape_sequence_node() {
    for (lang, path) in TS_LANGS {
        let source = r#"type Label = `Pay \x and \${literal}`;"#;
        let query = "(template_literal_type (escape_sequence) @name) @match";
        assert_eq!(captures(lang, path, source, query), [r"\x", r"\$"]);
    }
    let query = "(template_string (escape_sequence) @name) @match";
    for (lang, path) in SCRIPT_LANGS {
        let invalid = captures(lang, path, "String.raw`[0]\\x`;\n", query);
        assert_eq!(invalid, ["\\x"], "{lang:?}: invalid hex escape");
        let word = captures(lang, path, "String.raw`.\\undefined`;\n", query);
        assert_eq!(word, ["\\u"], "{lang:?}: \\u before letters");
        let valid = captures(
            lang,
            path,
            "const t = `a\\x41\\u0041\\u{1F600}\\101\\n${x}`;\n",
            query,
        );
        assert_eq!(
            valid,
            ["\\x41", "\\u0041", "\\u{1F600}", "\\101", "\\n"],
            "{lang:?}: valid escapes are unchanged"
        );
    }
}

#[test]
fn tagged_template_argument_shape_ignores_escape_validity() {
    for (lang, path) in SCRIPT_LANGS {
        let invalid = run_clean(lang, path, "tag`aaaa\\x bbbbbb`;\n");
        let valid = run_clean(lang, path, "tag`aaaa\\n bbbbbb`;\n");
        assert_eq!(invalid.facts.calls.len(), 1, "{lang:?}: one tagged call");
        assert_eq!(valid.facts.calls.len(), 1, "{lang:?}: one tagged call");
        assert_eq!(invalid.facts.calls[0].callee, "tag");
        assert_eq!(
            invalid.facts.calls[0].args, valid.facts.calls[0].args,
            "{lang:?}: the template argument shape depends on the escape only by validity"
        );
    }
}

#[test]
fn string_literals_keep_strict_escapes() {
    for (lang, path) in SCRIPT_LANGS {
        assert_parse_error(lang, path, "const s = '\\x';\n");
        assert_parse_error(lang, path, "const s = \"\\u\";\n");
    }
}

#[test]
fn using_declarations_are_declarations() {
    let source = "using file = getFile();\nawait using conn = open();\nusing a = 1, b = 2;\n";
    let decl = "(using_declaration (variable_declarator name: (identifier) @name)) @match";
    for (lang, path) in TS_LANGS {
        run_clean(lang, path, source);
        assert_eq!(
            captures(lang, path, source, decl),
            ["file", "conn", "a", "b"],
            "{lang:?}: every binding is a using_declaration declarator"
        );
        assert!(
            captures(lang, path, source, "(assignment_expression) @name @match").is_empty(),
            "{lang:?}: `using x = f()` is not an assignment"
        );
    }
}

#[test]
fn using_declarations_with_type_annotations_parse() {
    let source =
        "using file: Disposable = getFile();\nawait using conn: AsyncDisposable = open();\n";
    for (lang, path) in TS_LANGS {
        run_clean(lang, path, source);
    }
}

#[test]
fn using_in_for_heads_parses() {
    let heads = [
        "for (using r of xs) { r.go(); }\n",
        "for (await using r of xs) { r.go(); }\n",
        "for await (await using r of xs) { r.go(); }\n",
        "for (using d1 = open(), d2 = null;;) { break; }\n",
    ];
    for (lang, path) in TS_LANGS {
        for head in heads {
            run_clean(lang, path, head);
        }
    }
    let of_heads = "for (using r of xs) {}\nfor (await using s of ys) {}\n";
    for (lang, path) in TS_LANGS {
        assert_eq!(
            captures(
                lang,
                path,
                of_heads,
                "(for_in_statement \"using\" left: (identifier) @name) @match"
            ),
            ["r", "s"],
            "{lang:?}: the loop variable keeps the left field"
        );
    }
}

#[test]
fn using_declarations_do_not_disturb_function_and_binding_facts() {
    let source = "let top = 1;\nfunction f() {\n  let n = 0;\n  using h = open();\n  n += 1;\n  return h;\n}\n";
    for (lang, path) in TS_LANGS {
        let analysis = run_clean(lang, path, source);
        let names: Vec<_> = analysis.facts.functions.iter().map(|f| f.name).collect();
        assert_eq!(names, ["f"], "{lang:?}: function facts");
        let bound: Vec<_> = analysis.facts.bindings.iter().map(|b| b.name).collect();
        assert_eq!(
            bound,
            ["n"],
            "{lang:?}: using is immutable, only `let` is tracked"
        );
        let globals: Vec<_> = analysis
            .facts
            .ambient
            .iter()
            .filter(|a| a.kind == sloplint_core::facts::AmbientKind::GlobalMutable)
            .map(|a| a.name)
            .collect();
        assert_eq!(
            globals,
            ["top"],
            "{lang:?}: only the top-level `let` is a mutable global"
        );
    }
}

#[test]
fn using_still_works_as_an_identifier_in_expressions() {
    let source = "const z = using + 1;\n";
    for (lang, path) in SCRIPT_LANGS {
        run_clean(lang, path, source);
    }
}

#[test]
fn reserved_words_after_optional_chaining_parse() {
    let source = "a?.delete(b);\nm?.class;\nm?.a.delete(1);\nm?.[0];\nm?.(x);\nx.delete(y);\n";
    for (lang, path) in SCRIPT_LANGS {
        run_clean(lang, path, source);
    }
    for (lang, path) in TS_LANGS {
        run_clean(lang, path, "A?.<B>();\n");
    }
}

#[test]
fn reserved_words_as_type_query_properties_parse() {
    let source = "type A = import('x').default;\ntype B = typeof Map.prototype.delete;\nlet c: typeof Promise.prototype.finally;\n";
    for (lang, path) in TS_LANGS {
        run_clean(lang, path, source);
    }
}

#[test]
fn module_attributes_stay_attached_across_line_breaks() {
    let source = "export { default as catalog }\nfrom './items.json' /*\n*/ with { type: 'json' }\nconst next = 1\n";
    for (lang, path) in SCRIPT_LANGS {
        run_clean(lang, path, source);
        assert_eq!(
            raw_node_texts(lang, source, "import_attribute"),
            ["with { type: 'json' }"]
        );
        assert_eq!(
            raw_node_texts(lang, source, "lexical_declaration"),
            ["const next = 1"]
        );
        let star = "export * from './items.json' with { type: 'json' }\n[0];";
        run_clean(lang, path, star);
        assert_eq!(
            raw_node_texts(lang, star, "import_attribute"),
            ["with { type: 'json' }"]
        );
        assert_eq!(raw_node_texts(lang, star, "expression_statement"), ["[0];"]);
        for invalid in [
            "export * from './items.json' with { type: 42 };",
            "import {,} from 'm';",
            "export {,} from 'm';",
            "export * from 'm' assert { type: 'json' };",
            "export * from 'm' with {} [0];",
            "import 'm' with { ...opts };",
            "import 'm'\nassert { type: 'json' };",
        ] {
            assert_parse_error(lang, path, invalid);
        }
    }
}

#[test]
fn type_reexports_keep_attributes_and_namespace_aliases() {
    let source = concat!(
        "export type * from 'pkg' with { 'resolution-mode': 'import' };\n",
        "export type * as NS from 'pkg' with {};\n",
        "export type { Settings }\nfrom 'pkg'\nwith { type: 'json' }\n[0];",
    );
    for (lang, path) in TS_LANGS {
        let analysis = run_clean(lang, path, source);
        let exports: Vec<_> = analysis
            .facts
            .imports
            .iter()
            .filter(|import| import.is_reexport && import.module == "pkg")
            .map(|import| (import.name, import.kind))
            .collect();
        assert_eq!(
            exports,
            [
                ("*", ImportKind::Wildcard),
                ("NS", ImportKind::Namespace),
                ("Settings", ImportKind::Named),
            ]
        );
        assert_eq!(
            raw_node_texts(lang, source, "import_attribute"),
            [
                "with { 'resolution-mode': 'import' }",
                "with {}",
                "with { type: 'json' }"
            ]
        );
        assert_eq!(
            raw_node_texts(lang, source, "namespace_export"),
            ["* as NS"]
        );
        assert_eq!(
            raw_node_texts(lang, source, "expression_statement"),
            ["[0];"]
        );
        assert_parse_error(lang, path, "export type * with {};");
        assert_parse_error(lang, path, "type A = number;\nexport type { A }\nfrom();");
    }
}

#[test]
fn reserved_words_as_export_and_import_names_parse() {
    let source = "export { a as null, b as function, c as instanceof };\nexport { function, default } from './x';\nimport { instanceof as x } from './y';\n";
    for (lang, path) in SCRIPT_LANGS {
        run_clean(lang, path, source);
    }
}

#[test]
fn source_phase_imports_preserve_the_binding_and_dynamic_operand() {
    let lang = Lang::JavaScript;
    let path = "source.mjs";
    let source = concat!(
        "import source payload from './chunk.wasm';\n",
        "import source from './ordinary.js';\n",
        "const compiled = await import.source(specifier);\n",
        "const url = import.meta.url;\n",
    );
    let analysis = run_clean(lang, path, source);
    let imports: Vec<_> = analysis
        .facts
        .imports
        .iter()
        .map(|i| (i.name, i.module.as_ref()))
        .collect();
    assert_eq!(
        imports,
        [("payload", "./chunk.wasm"), ("source", "./ordinary.js")]
    );
    let [call] = analysis.facts.calls.as_slice() else {
        panic!("{:?}", analysis.facts.calls)
    };
    assert_eq!((call.callee, call.args.len()), ("import.source", 1));
    for invalid in [
        "import source {decode} from './m.wasm';",
        "import source w from './m.wasm' with { type: 'webassembly' };",
        "import.source();",
        "import.source(name,);",
        "import.source(name, opts);",
        "import.source(...args);",
        "import.other(name);",
        "const broken = import.source;",
    ] {
        assert_parse_error(lang, path, invalid);
    }
}

#[test]
fn deferred_imports_keep_the_namespace_and_optional_options() {
    let source = concat!(
        "import defer * as lazy from './work.js';\n",
        "import defer from './regular.js';\n",
        "const task = import.defer(name, { with: { type: 'json' } });\n",
        "const other = import.defer('./payload.js',);\n",
    );
    for (lang, path) in TS_LANGS {
        let analysis = run_clean(lang, path, source);
        let imports: Vec<_> = analysis
            .facts
            .imports
            .iter()
            .map(|i| (i.kind, i.name, i.module.as_ref()))
            .collect();
        assert_eq!(
            imports,
            [
                (ImportKind::Namespace, "lazy", "./work.js"),
                (ImportKind::Named, "defer", "./regular.js"),
            ]
        );
        let calls: Vec<_> = analysis
            .facts
            .calls
            .iter()
            .map(|c| (c.callee, c.args.len()))
            .collect();
        assert_eq!(calls, [("import.defer", 2), ("import.defer", 1)]);
        for invalid in [
            "import defer item from './work.js';",
            "import defer {value} from './work.js';",
            "import type defer * as lazy from './work.js';",
            "import.defer();",
            "import.defer(moduleName, {}, {});",
            "import.defer(...args);",
            "const unsupported = import.source(name);",
        ] {
            assert_parse_error(lang, path, invalid);
        }
    }
}

#[test]
fn import_facts_keep_keyword_names() {
    let source = "import { default as d, instanceof as i, defer as runLater, plain } from './m';\n";
    for (lang, path) in SCRIPT_LANGS {
        let analysis = run_clean(lang, path, source);
        let named: Vec<_> = analysis
            .facts
            .imports
            .iter()
            .map(|import| (import.name, import.alias))
            .collect();
        assert_eq!(
            named,
            [
                ("default", Some("d")),
                ("instanceof", Some("i")),
                ("defer", Some("runLater")),
                ("plain", None)
            ],
            "{lang:?}: import facts"
        );
    }
}

#[test]
fn exported_names_skip_anonymous_keyword_exports() {
    let source = "export function shown() {}\nfunction hidden() {}\nexport { shown, default };\n";
    for (lang, path) in TS_LANGS {
        let analysis = run_clean(lang, path, source);
        let names: Vec<_> = analysis
            .facts
            .functions
            .iter()
            .map(|f| (f.name, f.visibility == Visibility::Exported))
            .collect();
        assert_eq!(
            names,
            [("shown", true), ("hidden", false)],
            "{lang:?}: the anonymous `default` export must not mark `hidden` public"
        );
    }
}

#[test]
fn of_is_a_valid_variable_name() {
    let source = "for (var of;;) {}\nvar of = 1;\nlet of2 = of;\n";
    for (lang, path) in SCRIPT_LANGS {
        run_clean(lang, path, source);
    }
}

#[test]
fn await_with_a_parenthesized_callee_is_not_a_call_to_await() {
    let source = "async function g() {\n  const a = await (f ?? h)(x);\n  const b = await (await fetch(u)).json();\n}\n";
    for (lang, path) in SCRIPT_LANGS {
        let analysis = run_clean(lang, path, source);
        let callees: Vec<_> = analysis.facts.calls.iter().map(|c| c.callee).collect();
        assert!(
            !callees.contains(&"await"),
            "{lang:?}: `await (..)` must build an await expression, calls: {callees:?}"
        );
        assert_eq!(
            callees,
            ["(f ?? h)", "(await fetch(u)).json", "fetch"],
            "{lang:?}: call facts"
        );
    }
}

#[test]
fn reserved_words_as_jsx_names_parse() {
    let source = "const a = <div class=\"x\" for=\"y\" default=\"z\" />;\nconst b = <Foo.default.return />;\n";
    for (lang, path) in [(Lang::JavaScript, "a.js"), (Lang::Tsx, "a.tsx")] {
        run_clean(lang, path, source);
    }
}

#[test]
fn jsx_ampersands_keep_complete_entities_distinct() {
    let source = concat!(
        r#"const a = <a href="?x=1&lang=en&amp;y=2&&&#128512;&#0000038;&#X1F600;&CounterClockwiseContourIntegral;&sup2;&frac12;&#;&#x;&123;" "#,
        r#"title='A&B&&&&#128512;&#x00000026;&CounterClockwiseContourIntegral;&there4;&'>"#,
        r#"A & B &&amp; &#38; &#x26; &#128512; &#0000038; &#X1F600; &CounterClockwiseContourIntegral; &sup2; &frac12; &#; &#x; &123;"#,
        r#"</a>;"#,
    );
    let expected_refs = [
        "&amp;",
        "&#128512;",
        "&#0000038;",
        "&#X1F600;",
        "&CounterClockwiseContourIntegral;",
        "&sup2;",
        "&frac12;",
        "&#128512;",
        "&#x00000026;",
        "&CounterClockwiseContourIntegral;",
        "&there4;",
        "&amp;",
        "&#38;",
        "&#x26;",
        "&#128512;",
        "&#0000038;",
        "&#X1F600;",
        "&CounterClockwiseContourIntegral;",
        "&sup2;",
        "&frac12;",
    ];
    let boundary_source = r#"const b = <a title="&&amp;" alt='A&B&&&#128512;'>&&amp; &amp;</a>;"#;
    let amps = "&".repeat(256);
    let prefix = &amps[..amps.len() - 1];
    let dense_literal = format!("const c = <a title=\"{amps}\" alt='{amps}'>{amps}</a>;");
    let dense_before_entity = format!(
        "const d = <a title=\"{amps}amp;\" alt='{amps}#128512;'>{amps}CounterClockwiseContourIntegral;</a>;"
    );
    let spaced = "a & ".repeat(64);
    let dense_spaced = format!("const e = <a title=\"{spaced}\" alt='{spaced}'>{spaced}</a>;");

    let invalid_probes = [
        r#"const a = <a href="x&y />;"#,
        r#"const a = <a href="x&amp;y />;"#,
        r#"const a = <a href='x&y>text</a>;"#,
        r#"const a = <a href="x&y">A & B</a"#,
        r#"const a = <a href="x&y">A & <</a>;"#,
        r#"const a = <a href="x&y">A & }</a>;"#,
    ];

    for (lang, path) in [(Lang::JavaScript, "a.jsx"), (Lang::Tsx, "a.tsx")] {
        run_clean(lang, path, source);
        assert_eq!(
            raw_node_texts(lang, source, "html_character_reference"),
            expected_refs,
            "{lang:?}: html_character_reference captures"
        );

        run_clean(lang, path, boundary_source);
        assert_eq!(
            raw_node_texts(lang, boundary_source, "html_character_reference"),
            ["&amp;", "&#128512;", "&amp;", "&amp;"],
            "{lang:?}: ampersand boundary entities"
        );
        assert_eq!(
            raw_node_texts(lang, boundary_source, "string_fragment"),
            ["&", "A&B&&"],
            "{lang:?}: ampersand boundary string fragments"
        );
        assert_eq!(
            raw_node_texts(lang, boundary_source, "jsx_text"),
            ["&", " "],
            "{lang:?}: ampersand boundary jsx_text"
        );

        run_clean(lang, path, &dense_literal);
        assert!(
            raw_node_texts(lang, &dense_literal, "html_character_reference").is_empty(),
            "{lang:?}: dense literal ampersands must not lex as entities"
        );
        assert_eq!(
            raw_node_texts(lang, &dense_literal, "string_fragment"),
            vec![amps.clone(), amps.clone()],
            "{lang:?}: dense literal ampersand attributes must stay grouped"
        );
        assert_eq!(
            raw_node_texts(lang, &dense_literal, "jsx_text"),
            vec![amps.clone()],
            "{lang:?}: dense literal ampersand text must stay grouped"
        );

        run_clean(lang, path, &dense_before_entity);
        assert_eq!(
            raw_node_texts(lang, &dense_before_entity, "html_character_reference"),
            ["&amp;", "&#128512;", "&CounterClockwiseContourIntegral;"],
            "{lang:?}: dense ampersands before entity must leave final & for entity"
        );
        assert_eq!(
            raw_node_texts(lang, &dense_before_entity, "string_fragment"),
            vec![prefix.to_string(), prefix.to_string()],
            "{lang:?}: dense ampersand prefix before attribute entity must stay grouped"
        );
        assert_eq!(
            raw_node_texts(lang, &dense_before_entity, "jsx_text"),
            vec![prefix.to_string()],
            "{lang:?}: dense ampersand prefix before text entity must stay grouped"
        );

        run_clean(lang, path, &dense_spaced);
        assert!(
            raw_node_texts(lang, &dense_spaced, "html_character_reference").is_empty(),
            "{lang:?}: repeated spaced ampersands must not lex as entities"
        );
        assert_eq!(
            raw_node_texts(lang, &dense_spaced, "string_fragment"),
            vec![spaced.clone(), spaced.clone()],
            "{lang:?}: repeated spaced ampersand attributes must stay grouped"
        );
        assert_eq!(
            raw_node_texts(lang, &dense_spaced, "jsx_text"),
            vec![spaced.clone()],
            "{lang:?}: repeated spaced ampersand text must stay grouped"
        );

        for probe in invalid_probes {
            assert_parse_error(lang, path, probe);
        }
    }

    assert_eq!(
        captures(
            Lang::JavaScript,
            "a.jsx",
            source,
            "(html_character_reference) @name @match",
        ),
        expected_refs
    );
}

#[test]
fn parenthesized_decorator_with_super_parses() {
    let source = "class C extends B {\n  @(super.decorate)\n  method() {}\n}\n";
    for (lang, path) in TS_LANGS {
        run_clean(lang, path, source);
    }
}

#[test]
fn plain_declarations_keep_their_shapes() {
    let source = "export const mode = 1;\nlet total = 0;\nfunction add(a: number): number {\n  total += a;\n  return total;\n}\n";
    for (lang, path) in TS_LANGS {
        let analysis = run_clean(lang, path, source);
        let names: Vec<_> = analysis.facts.functions.iter().map(|f| f.name).collect();
        assert_eq!(names, ["add"], "{lang:?}: function facts");
        let globals: Vec<_> = analysis
            .facts
            .ambient
            .iter()
            .filter(|a| a.kind == AmbientKind::GlobalMutable)
            .map(|a| a.name)
            .collect();
        assert_eq!(
            globals,
            ["total"],
            "{lang:?}: `let` is the only mutable global"
        );
    }
}

#[test]
fn environment_writes_normalize_to_the_environment_object() {
    let cases = [
        ("dot", "process.env.TOKEN = 'x';\n"),
        ("bracket", "process.env['TOKEN'] = 'x';\n"),
        ("import_meta", "import.meta.env.VAR = 'x';\n"),
    ];
    for (lang, path) in SCRIPT_LANGS {
        for (shape, source) in cases {
            let analysis = run_clean(lang, path, source);
            let writes: Vec<_> = analysis
                .facts
                .ambient
                .iter()
                .filter(|a| a.kind == AmbientKind::GlobalWrite)
                .map(|a| a.name)
                .collect();
            assert_eq!(
                writes,
                ["process.env"],
                "{lang:?}: {shape} write reports the environment object"
            );
        }
    }
}

#[test]
fn env_shaped_target_that_is_not_the_environment_stays_silent() {
    let source = "config.env.TOKEN = 'x';\n";
    for (lang, path) in SCRIPT_LANGS {
        let analysis = run_clean(lang, path, source);
        assert!(
            analysis.facts.ambient.is_empty(),
            "{lang:?}: `config.env` is not an environment object"
        );
    }
}

fn environment_facts(lang: Lang, path: &str, source: &str) -> Vec<(AmbientKind, String)> {
    let analysis = run_clean(lang, path, source);
    analysis
        .facts
        .ambient
        .iter()
        .map(|a| (a.kind, a.name.to_string()))
        .collect()
}

fn assert_environment_write(langs: &[(Lang, &str)], sources: &[&str]) {
    for &(lang, path) in langs {
        for source in sources {
            assert_eq!(
                environment_facts(lang, path, source),
                [(AmbientKind::GlobalWrite, "process.env".to_string())],
                "{lang:?}: `{source}` is one write to the environment object"
            );
        }
    }
}

#[test]
fn loop_targets_write_existing_globals_but_do_not_escape_local_bindings() {
    let source = "let cursor = 0;
export function advance(rows) {
  for (cursor of rows) {}
  for ([cursor] of rows) {}
  for (const cursor of rows) {}
  for (let [cursor] of rows) {}
}
export function shadow(rows, cursor) { for (cursor of rows) {} }
export function local(rows) { for (var cursor in rows) {} }
";
    for (lang, path) in SCRIPT_LANGS {
        let analysis = run_clean(lang, path, source);
        let writes: Vec<_> = analysis
            .facts
            .ambient
            .iter()
            .filter(|site| site.kind == AmbientKind::GlobalWrite)
            .map(|site| (site.name, site.pos.line))
            .collect();
        assert_eq!(writes, [("cursor", 3), ("cursor", 4)], "{lang:?}");
    }
}

#[test]
fn loop_and_assignment_patterns_write_each_global_at_its_target() {
    let source = "let obj = {prop: 0};
let key = 0;
export function load(rows) {
  for (obj.prop of rows) {}
  for ([obj.prop] of rows) {}
  for ([
    obj.prop,
    key
  ] of rows) {}
  [obj.prop] = rows[0];
  [
    obj.prop,
    key
  ] = rows[0];
  ({value: [obj.prop]} = rows[0]);
}
";
    for (lang, path) in SCRIPT_LANGS {
        let analysis = run_clean(lang, path, source);
        let mut writes: Vec<_> = analysis
            .facts
            .ambient
            .iter()
            .filter(|site| site.kind == AmbientKind::GlobalWrite)
            .map(|site| (site.name, site.pos.line))
            .collect();
        writes.sort_unstable_by_key(|&(_, line)| line);
        assert_eq!(
            writes,
            [
                ("obj", 4),
                ("obj", 5),
                ("obj", 7),
                ("key", 8),
                ("obj", 10),
                ("obj", 12),
                ("key", 13),
                ("obj", 15),
            ],
            "{lang:?}: a sibling identifier must not hide a member write"
        );
    }
}

#[test]
fn pattern_keys_and_defaults_are_not_global_write_targets() {
    let source = "let key = 0;
let obj = {prop: 0};
export function load(rows, first, second) {
  for ({key: first = obj.prop, [obj.prop]: second = key} of rows) {}
  ({key: first = obj.prop, [key]: second = obj.prop} = rows[0]);
}
";
    for (lang, path) in SCRIPT_LANGS {
        let analysis = run_clean(lang, path, source);
        let writes: Vec<_> = analysis
            .facts
            .ambient
            .iter()
            .filter(|site| site.kind == AmbientKind::GlobalWrite)
            .map(|site| (site.name, site.pos.line))
            .collect();
        assert!(writes.is_empty(), "{lang:?}: unexpected writes {writes:?}");
    }
}

#[test]
fn environment_loop_target_is_one_write_at_the_member_and_not_a_read() {
    let source = "export function f(rows) {
  for (
    process.env.TOKEN of rows
  ) {}
}
";
    for (lang, path) in SCRIPT_LANGS {
        let analysis = run_clean(lang, path, source);
        let sites: Vec<_> = analysis
            .facts
            .ambient
            .iter()
            .map(|site| (site.kind, site.name, site.pos.line))
            .collect();
        assert_eq!(
            sites,
            [(AmbientKind::GlobalWrite, "process.env", 3)],
            "{lang:?}: the loop assigns the environment property"
        );
    }
}

#[test]
fn wrapped_environment_targets_are_environment_writes() {
    assert_environment_write(
        &SCRIPT_LANGS,
        &[
            "(process.env).TOKEN = 'x';\n",
            "(process.env.TOKEN) = 'x';\n",
        ],
    );
    assert_environment_write(
        &TS_LANGS,
        &[
            "process.env!.TOKEN = 'x';\n",
            "(process.env as Record<string, string>).TOKEN = 'x';\n",
        ],
    );
}

#[test]
fn host_rooted_process_env_is_an_environment_write() {
    assert_environment_write(
        &SCRIPT_LANGS,
        &[
            "globalThis.process.env.TOKEN = 'x';\n",
            "window.process.env['TOKEN'] = 'x';\n",
        ],
    );
}

#[test]
fn destructuring_into_the_environment_is_an_environment_write() {
    assert_environment_write(
        &SCRIPT_LANGS,
        &[
            "({ TOKEN: process.env.TOKEN } = source);\n",
            "[process.env.TOKEN] = values;\n",
        ],
    );
}

#[test]
fn environment_near_misses_stay_reads_or_silent() {
    let read = [(AmbientKind::EnvRead, "process.env".to_string())];
    let default_read = "({ TOKEN: token = process.env.TOKEN } = source);\n";
    for (lang, path) in SCRIPT_LANGS {
        let plain = environment_facts(lang, path, "const token = process.env.TOKEN;\n");
        assert_eq!(plain, read, "{lang:?}: a plain read stays a read");
        let default = environment_facts(lang, path, default_read);
        assert_eq!(default, read, "{lang:?}: a destructuring default is a read");
        let foreign = environment_facts(lang, path, "my.process.env.TOKEN = 'x';\n");
        assert!(
            foreign.is_empty(),
            "{lang:?}: `my.process` is not the process"
        );
    }
}

#[test]
fn invalid_code_still_reports_a_parse_error() {
    for (lang, path) in TS_LANGS {
        assert_parse_error(lang, path, r#"type Label = `Pay \`;"#);
    }
    for (lang, path) in SCRIPT_LANGS {
        assert_parse_error(lang, path, "function (\n");
        assert_parse_error(lang, path, "const = 1;\n");
        assert_parse_error(lang, path, "for (using of xs) {\n");
    }
    for (lang, path) in TS_LANGS {
        assert_parse_error(lang, path, "using x f();\n");
        assert_parse_error(lang, path, "await using = 1 2;\n");
    }
}
