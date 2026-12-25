//! Shared config keys route one custom rule to every file spelling of a language.

use sloplint_core::lang::Lang;
use sloplint_core::role::CodeRole;
use sloplint_core::{Confidence, ConfigError, CustomRuleSpec, Severity};
use sloplint_syntax::{CustomRules, FileInput, Parsers, analyze};

fn rule(language: &str, query: &str) -> CustomRuleSpec {
    CustomRuleSpec {
        id: "custom/probe".to_string(),
        language: language.to_string(),
        grammar: None,
        severity: Severity::Minor,
        confidence: Confidence::Medium,
        message: "m".to_string(),
        why: "w".to_string(),
        fix: "f".to_string(),
        query: query.to_string(),
        include: Vec::new(),
        exclude: Vec::new(),
    }
}

fn rule_grammar(language: &str, grammar: &str, query: &str) -> CustomRuleSpec {
    let mut spec = rule(language, query);
    spec.grammar = Some(grammar.to_string());
    spec
}

type ObservedHit<'s> = (u32, u32, Vec<(&'s str, &'s str)>);

fn observed<'s>(
    custom: &'s CustomRules,
    lang: Lang,
    path: &'s str,
    source: &'s str,
) -> Vec<ObservedHit<'s>> {
    let mut parsers = Parsers::new();
    let input = FileInput {
        lang,
        path,
        source,
        role: CodeRole::Library,
    };
    let analysis = analyze(&mut parsers, &input, custom);
    assert!(analysis.parse_error.is_none(), "{path} must parse");
    let mut hits: Vec<_> = analysis
        .custom_hits
        .iter()
        .map(|hit| {
            let mut captures = hit.captures.to_vec();
            captures.sort_unstable();
            (hit.pos.line, hit.pos.byte, captures)
        })
        .collect();
    hits.sort_unstable();
    hits
}

#[test]
fn an_unknown_config_key_is_a_typed_error() {
    let Err(error) = CustomRules::compile(&[rule("cobol", "(_) @match")]) else {
        panic!("an unknown language must be rejected");
    };
    let ConfigError::UnknownLanguage { value } = &error else {
        panic!("expected an unknown language error, got: {error}");
    };
    assert_eq!(value, "cobol");
}

#[test]
fn shared_config_keys_run_against_every_file_spelling() {
    let typescript = CustomRules::compile(&[rule(
        "typescript",
        "(lexical_declaration (variable_declarator name: (identifier) @name) @match)",
    )])
    .unwrap_or_else(|e| panic!("typescript rule failed to compile: {e}"));
    let ocaml = CustomRules::compile(&[rule(
        "ocaml",
        "(value_definition (let_binding pattern: (value_name) @name)) @match
(value_specification (value_name) @name) @match",
    )])
    .unwrap_or_else(|e| panic!("ocaml rule failed to compile: {e}"));
    assert_eq!(
        observed(
            &typescript,
            Lang::TypeScript,
            "a.ts",
            "// header\nconst x: number = 1;\n"
        ),
        [(2, 16, vec![("match", "x: number = 1"), ("name", "x")])]
    );
    assert_eq!(
        observed(
            &typescript,
            Lang::Tsx,
            "a.tsx",
            "// header\nconst x = <div />;\n"
        ),
        [(2, 16, vec![("match", "x = <div />"), ("name", "x")])]
    );
    assert_eq!(
        observed(&ocaml, Lang::Ocaml, "a.ml", "(* header *)\nlet x = 1\n"),
        [(2, 13, vec![("match", "let x = 1"), ("name", "x")])]
    );
    assert_eq!(
        observed(
            &ocaml,
            Lang::OcamlInterface,
            "a.mli",
            "(* header *)\nval x : int\n"
        ),
        [(2, 13, vec![("match", "val x : int"), ("name", "x")])]
    );
    let rust = CustomRules::compile(&[rule("rust", "(_) @match")])
        .unwrap_or_else(|e| panic!("rust rule failed to compile: {e}"));
    assert_eq!(
        observed(&rust, Lang::Ocaml, "a.ml", "let x = 1\n"),
        Vec::new()
    );
}

#[test]
fn a_tsx_qualified_query_matches_tsx_once_and_never_typescript() {
    let spec = rule_grammar("typescript", "tsx", "(jsx_element) @match");
    let tsx = CustomRules::compile(&[spec])
        .unwrap_or_else(|e| panic!("tsx-qualified rule failed to compile: {e}"));
    assert_eq!(
        observed(
            &tsx,
            Lang::Tsx,
            "src/cell.tsx",
            "const row = <td>{1}</td>;\n"
        ),
        [(1, 12, vec![("match", "<td>{1}</td>")])]
    );
    assert_eq!(
        observed(&tsx, Lang::TypeScript, "src/cell.ts", "const x = 1;\n"),
        Vec::new()
    );
}

#[test]
fn a_typescript_qualified_query_never_compiles_against_tsx_only_nodes() {
    let spec = rule_grammar("typescript", "typescript", "(jsx_element) @match");
    let Err(error) = CustomRules::compile(&[spec]) else {
        panic!("the typescript grammar must reject a tsx-only node");
    };
    let ConfigError::CustomRule { id, message } = &error else {
        panic!("expected a custom rule error, got: {error}");
    };
    assert_eq!(id, "custom/probe");
    assert!(
        message.contains("typescript"),
        "the diagnostic must name the rejecting grammar: {message}"
    );
}

#[test]
fn an_unqualified_query_names_the_grammar_that_rejected_it() {
    let spec = rule("typescript", "(jsx_element) @match");
    let Err(error) = CustomRules::compile(&[spec]) else {
        panic!("the unqualified shared-key rule must fail on the typescript grammar");
    };
    let ConfigError::CustomRule { message, .. } = &error else {
        panic!("expected a custom rule error, got: {error}");
    };
    assert!(
        message.contains("typescript"),
        "the diagnostic must name the rejecting grammar: {message}"
    );
}

#[test]
fn grammar_qualified_rules_run_only_on_their_spelling() {
    let typescript = CustomRules::compile(&[rule_grammar(
        "typescript",
        "typescript",
        "(lexical_declaration (variable_declarator name: (identifier) @name) @match)",
    )])
    .unwrap_or_else(|e| panic!("typescript-qualified rule failed to compile: {e}"));
    let tsx = CustomRules::compile(&[rule_grammar(
        "typescript",
        "tsx",
        "(lexical_declaration (variable_declarator name: (identifier) @name) @match)",
    )])
    .unwrap_or_else(|e| panic!("tsx-qualified rule failed to compile: {e}"));
    assert_eq!(
        observed(
            &typescript,
            Lang::TypeScript,
            "a.ts",
            "// header\nconst x: number = 1;\n"
        ),
        [(2, 16, vec![("match", "x: number = 1"), ("name", "x")])]
    );
    assert_eq!(
        observed(&typescript, Lang::Tsx, "a.tsx", "// header\nconst x = 1;\n"),
        Vec::new()
    );
    assert_eq!(
        observed(&tsx, Lang::Tsx, "a.tsx", "// header\nconst x = 1;\n"),
        [(2, 16, vec![("match", "x = 1"), ("name", "x")])]
    );
    assert_eq!(
        observed(&tsx, Lang::TypeScript, "a.ts", "// header\nconst x = 1;\n"),
        Vec::new()
    );
}

#[test]
fn ocaml_grammar_qualifiers_select_implementation_and_interface() {
    let interface = CustomRules::compile(&[rule_grammar(
        "ocaml",
        "ocaml-interface",
        "(value_specification (value_name) @name) @match",
    )])
    .unwrap_or_else(|e| panic!("ocaml-interface-qualified rule failed to compile: {e}"));
    let implementation = CustomRules::compile(&[rule_grammar(
        "ocaml",
        "ocaml",
        "(value_definition (let_binding pattern: (value_name) @name)) @match",
    )])
    .unwrap_or_else(|e| panic!("ocaml-qualified rule failed to compile: {e}"));
    assert_eq!(
        observed(
            &interface,
            Lang::OcamlInterface,
            "a.mli",
            "(* header *)\nval x : int\n"
        ),
        [(2, 13, vec![("match", "val x : int"), ("name", "x")])]
    );
    assert_eq!(
        observed(&interface, Lang::Ocaml, "a.ml", "(* header *)\nlet x = 1\n"),
        Vec::new()
    );
    assert_eq!(
        observed(
            &implementation,
            Lang::Ocaml,
            "a.ml",
            "(* header *)\nlet x = 1\n"
        ),
        [(2, 13, vec![("match", "let x = 1"), ("name", "x")])]
    );
    assert_eq!(
        observed(
            &implementation,
            Lang::OcamlInterface,
            "a.mli",
            "(* header *)\nval x : int\n"
        ),
        Vec::new()
    );
}

#[test]
fn an_incompatible_language_and_grammar_pair_is_rejected() {
    let Err(error) = CustomRules::compile(&[rule_grammar("rust", "tsx", "(_) @match")]) else {
        panic!("tsx is not a variant of rust and must be rejected");
    };
    let ConfigError::CustomRule { id, message } = &error else {
        panic!("expected a custom rule error, got: {error}");
    };
    assert_eq!(id, "custom/probe");
    let expected = "grammar `tsx` is not a variant of language `rust`";
    assert_eq!(message, expected);
    let Err(error) = CustomRules::compile(&[rule_grammar("typescript", "cobol", "(_) @match")])
    else {
        panic!("an unknown grammar must be rejected");
    };
    let ConfigError::CustomRule { message, .. } = &error else {
        panic!("expected a custom rule error, got: {error}");
    };
    assert_eq!(message, "unknown grammar `cobol`");
}
