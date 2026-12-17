//! Type-syntax gaps in the vendored TypeScript/TSX grammars (upstream
//! tree-sitter-typescript 0.23.2): `import("m")` inside type arguments,
//! generic tagged templates, import type suffixes, and asserted assignment targets.

use super::javascript_typescript::{TS_LANGS, captures, run_clean};
use sloplint_core::facts::AmbientKind;

#[test]
fn import_calls_inside_call_type_arguments_parse() {
    // upstream 0.23.2 bug: in `foo<T>()`, `typeof import("m")` and a bare
    // `import("m")` type argument died in the merged type/expression state;
    // vitest's `importOriginal<typeof import("...")>` hits it.
    let sources = [
        "const a = foo<typeof import(\"m\")>();\n",
        "const a = foo<import(\"m\")>();\n",
        "const a = foo<typeof import(\"m\").T>();\n",
        "const a = foo<import(\"m\").T>();\n",
        "const a = foo<typeof import(\"m\"), number>();\n",
        "const a = await foo<typeof import(\"m\")>();\n",
        "const a: Foo<Bar<typeof bar>> = x;\n",
    ];
    for (lang, path) in TS_LANGS {
        for source in sources {
            run_clean(lang, path, source);
        }
    }
}

#[test]
fn import_call_type_argument_keeps_call_shape() {
    let query = "(call_expression function: (import) @name) @match";
    for (lang, path) in TS_LANGS {
        assert_eq!(
            captures(lang, path, "const a = foo<import(\"m\")>();\n", query),
            ["import"],
            "{lang:?}: the bare import() type argument is a call"
        );
    }
}

#[test]
fn instantiation_expression_tagged_template_parses() {
    // upstream 0.23.2 bug: `foo<T>\`tpl\`` demanded a non-null `!` before the
    // template; styled-components `styled(Link)<P>\`...\`` and drizzle
    // `sql<T>\`...\`` hit it.
    let sources = [
        "const n = styled(Link)<{ active: boolean }>`color: red;`;\n",
        "const r = sql<typeof projects.$inferSelect.meta>`null`;\n",
        "const n = f<T>!`x`;\n",
    ];
    for (lang, path) in TS_LANGS {
        for source in sources {
            run_clean(lang, path, source);
        }
    }
}

#[test]
fn import_type_array_suffix_parses() {
    // upstream 0.23.2 bug: `import("m").T[]` — the `[]` suffix could not attach
    // to the in-annotation import member chain.
    let sources = [
        "let e: import(\"node:fs\").Dirent[];\n",
        "function f(d: string): import(\"node:fs\").Dirent[] { return []; }\n",
        "let e: import(\"m\").T.U[];\n",
    ];
    for (lang, path) in TS_LANGS {
        for source in sources {
            run_clean(lang, path, source);
        }
    }
}

#[test]
fn generic_import_types_keep_module_references_without_extra_calls() {
    let source = concat!(
        "type C<T> = import('./connect.js').Config<T>;\n",
        "type M<T> = import('m').N.K<T>[];\n",
        "type L<T, K> = import('lookup').Options<T>[K];\n",
        "type P<K> = import('plain').Options[K];\n",
        "type Q<T> = typeof import('query').factory<T>;\n",
        "load<number>();\n",
    );
    let imports = "(call_expression function: (import)) @name @match";
    for (lang, path) in TS_LANGS {
        let analysis = run_clean(lang, path, source);
        assert_eq!(
            captures(lang, path, source, imports),
            [
                "import('./connect.js')",
                "import('m')",
                "import('lookup')",
                "import('plain')",
                "import('query')",
            ],
            "{lang:?}: type arguments and suffixes stay outside the import"
        );
        let mut calls = analysis
            .facts
            .calls
            .iter()
            .map(|call| call.callee)
            .filter(|callee| *callee != "import");
        assert_eq!(calls.next(), Some("load"), "{lang:?}: runtime callee");
        assert_eq!(calls.next(), None, "{lang:?}: no calls from type arguments");
    }
}

#[test]
fn keyof_and_template_types_keep_only_the_import_reference() {
    let sources = [
        "type K = keyof import('m').T;",
        "type K = `${import('m').T}`;",
        r#"type K = `Use \`${import('m').T}\` and \${literal}`;"#,
    ];
    for (lang, path) in TS_LANGS {
        for source in sources {
            let analysis = run_clean(lang, path, source);
            assert_eq!(
                captures(
                    lang,
                    path,
                    source,
                    "(call_expression function: (import)) @name @match"
                ),
                ["import('m')"],
                "{lang:?}: {source}"
            );
            let calls = &analysis.facts.calls;
            assert!(
                calls.len() <= 1 && calls.iter().all(|call| call.callee == "import"),
                "{lang:?}: unexpected runtime call in {source}"
            );
        }
    }
}

#[test]
fn asserted_array_elements_remain_assignment_targets() {
    let source = concat!(
        "[x as any] = values;\n",
        "[v as any, o.p as string] = values;\n",
        "[[x as import('m').N.K<typeof item>['value'][]]] = rows;\n",
    );
    let targets = "(assignment_expression left: (_) @name) @match";
    for (lang, path) in TS_LANGS {
        let analysis = run_clean(lang, path, source);
        assert_eq!(
            captures(lang, path, source, targets),
            [
                "[x as any]",
                "[v as any, o.p as string]",
                "[[x as import('m').N.K<typeof item>['value'][]]]",
            ],
            "{lang:?}: each assignment keeps its entire left side"
        );
        assert_eq!(
            captures(lang, path, source, "(call_expression) @name @match"),
            ["import('m')"],
            "{lang:?}: only the module reference is a call expression"
        );
        assert!(
            analysis
                .facts
                .calls
                .iter()
                .all(|call| call.callee == "import"),
            "{lang:?}: the asserted type must not introduce runtime calls"
        );
    }
}

#[test]
fn asserted_array_writes_only_target_the_value_not_the_type() {
    let sources = [
        "let counter: any; function store(v:any[]) { [counter] = v; }",
        "let counter: any; function store(v:any[]) { [counter as any] = v; }",
        concat!(
            "let counter: any; let T: any; type T = number; ",
            "function store(v:any[]) { [counter as T] = v; }",
        ),
        concat!(
            "let counter: any; let item: any; ",
            "function store(v:any[]) { [[counter as import('m').N.K<typeof item>['value'][]]] = v; }",
        ),
    ];
    for (lang, path) in TS_LANGS {
        for source in sources {
            let analysis = run_clean(lang, path, source);
            let mut writes = analysis
                .facts
                .ambient
                .iter()
                .filter(|site| site.kind == AmbientKind::GlobalWrite)
                .map(|site| (site.name, site.in_function.is_some()));
            assert_eq!(writes.next(), Some(("counter", true)), "{lang:?}: {source}");
            assert_eq!(writes.next(), None, "{lang:?}: {source}");
        }
    }
}

#[test]
fn asserted_destructuring_targets_write_only_the_global_in_update() {
    let sources = [
        "let x = 0; export function update(rows: number[][]) { for ([x as any] of rows) {} }",
        "let x = 0; export function update(v: number[]) { [x as any = 0] = v; }",
        "let x: number[]; export function update(v: number[]) { [...x as any] = v; }",
        "let x = 0; export function update(obj: { a: number }) { ({a: x as any} = obj); }",
    ];
    for (lang, path) in TS_LANGS {
        for source in sources {
            let analysis = run_clean(lang, path, source);
            let mut writes = analysis
                .facts
                .ambient
                .iter()
                .filter(|site| site.kind == AmbientKind::GlobalWrite)
                .map(|site| {
                    let owner = site.in_function.map(|i| {
                        let index = usize::try_from(i).expect("index into facts.functions");
                        analysis.facts.functions[index].name
                    });
                    (site.name, owner)
                });
            assert_eq!(
                writes.next(),
                Some(("x", Some("update"))),
                "{lang:?}: {source}"
            );
            assert_eq!(writes.next(), None, "{lang:?}: {source}");
        }
    }
}

#[test]
fn asserted_default_and_final_rest_write_both_targets() {
    let source = concat!(
        "let x: number; let ys: number[];\n",
        "export function update(v: number[] = []) {\n",
        "[x as any = 0, ...ys] = v;\n",
        "}\n",
    );
    for (lang, path) in TS_LANGS {
        run_clean(lang, path, "const [x = 0, ...ys] = v;");
        let analysis = run_clean(lang, path, source);
        let mut writes = analysis
            .facts
            .ambient
            .iter()
            .filter(|site| site.kind == AmbientKind::GlobalWrite)
            .map(|site| (site.name, site.in_function.is_some()));
        let mut targets = [writes.next(), writes.next()];
        targets.sort_unstable();
        assert_eq!(
            targets,
            [Some(("x", true)), Some(("ys", true))],
            "{lang:?}: {source}"
        );
        assert_eq!(writes.next(), None, "{lang:?}: {source}");
    }
}

#[test]
fn callback_parameter_names_are_not_type_annotations() {
    let source = concat!(
        "type Props = { change: (string) => void; update: (value: string) => boolean; };\n",
        "type Another = (unknown, number) => void;\n",
        "type Remaining = (any, boolean, symbol, never, object) => string;\n",
        "type U = (undefined) => undefined;\n",
        "type Name = (string);\n",
    );
    for (lang, path) in TS_LANGS {
        run_clean(lang, path, source);
        assert_eq!(
            captures(
                lang,
                path,
                source,
                "(required_parameter pattern: (identifier) @name) @match"
            ),
            [
                "string", "value", "unknown", "number", "any", "boolean", "symbol", "never",
                "object"
            ],
            "{lang:?}"
        );
        assert_eq!(
            captures(
                lang,
                path,
                source,
                "(required_parameter pattern: (undefined) @name) @match"
            ),
            ["undefined"],
            "{lang:?}"
        );
        assert_eq!(
            captures(
                lang,
                path,
                source,
                "(function_type return_type: (literal_type (undefined) @name)) @match"
            ),
            ["undefined"],
            "{lang:?}"
        );
        assert_eq!(
            captures(
                lang,
                path,
                source,
                "(required_parameter type: (type_annotation (predefined_type) @name)) @match"
            ),
            ["string"],
            "{lang:?}"
        );
        assert_eq!(
            captures(
                lang,
                path,
                source,
                "(parenthesized_type (predefined_type) @name) @match"
            ),
            ["string"],
            "{lang:?}"
        );
    }
}

#[test]
fn class_members_type_arguments_and_assignments_reject_invalid_neighbors() {
    for (dialect, language) in [
        ("TypeScript", tree_sitter_typescript::LANGUAGE_TYPESCRIPT),
        ("TSX", tree_sitter_typescript::LANGUAGE_TSX),
    ] {
        let mut parser = tree_sitter::Parser::new();
        parser
            .set_language(&language.into())
            .expect("TypeScript grammar loads");
        for source in [
            "type Bad = [string?, type?: ];",
            "type Bad<out out T> = { value: T };",
            "type Bad<out in T> = { value: T };",
            "function consume<in T>(x: T): T { return x; }",
            "type Bad = (string) =>;",
            "type Bad = (void) => void;",
            "type Bad = (unique symbol) => void;",
            "type C<T> = import('m').Config<T;",
            "const [x as any] = values;",
            "const [[x as import('m').N.K<typeof item>['value'][]]] = rows;",
            "[x + y] = values;",
            "[x + y as any] = values;",
            "type K = keyof import('m').;",
            "type K = `${import('m').T`;",
            "for (const [x as any] of rows) {}",
            "for ([x + y as any] of rows) {}",
            "for ([x as any] of) {}",
            "const [x as any = 0] = v;",
            "[x + y as any = 0] = v;",
            "[x as any = ] = v;",
            "const [...x as any] = v;",
            "[...x + y as any] = v;",
            "[...x as] = v;",
            "[...ys, x as any] = v;",
            "[x as any, ...ys, z] = v;",
            "[x as any, ...ys,] = v;",
            "[x as any, ...ys as any, z] = v;",
            "const {a: x as any} = obj;",
            "({a: x + y as any} = obj);",
            "({a: x as} = obj);",
            "class Row { static accessor item = ; }",
            "class Row { static accessor item: ; }",
            "class Row { accessor item: number = 0, count = 1; }",
            "class Row { static x: string, }",
            "abstract class Row { abstract x(): void, abstract y(): void }",
            "abstract class Row { abstract override accessor value: ; }",
        ] {
            let tree = parser.parse(source, None).expect("parser returns a tree");
            assert!(
                tree.root_node().has_error(),
                "{dialect} accepted {source:?}"
            );
        }
    }
}

#[test]
fn instantiation_tagged_template_keeps_call_shape() {
    let query = "(call_expression function: (instantiation_expression) @name arguments: (template_string)) @match";
    for (lang, path) in TS_LANGS {
        let got = captures(lang, path, "const n = f<T>`x`;\n", query);
        assert_eq!(
            got,
            ["f<T>"],
            "{lang:?}: instantiation tag wraps the template call"
        );
    }
}

#[test]
fn abstract_as_member_name_is_not_a_modifier() {
    // ts-keywords46 / verified-edge46/keyword.ts: `abstract` used as a
    // member name, like its `static`/`readonly`/`const` neighbours, is
    // not the abstract modifier.
    let source = concat!(
        "interface Required { abstract: boolean; }\n",
        "interface Optional { abstract?: boolean; }\n",
        "interface Method { abstract(): string; }\n",
        "interface OptionalMethod { abstract?(): string; }\n",
        "type ObjectMember = { abstract: boolean };\n",
        "interface Neighbors { static?: true; readonly?: true; abstract?: true; const?: true; }\n",
        "interface ReadonlyMember { readonly abstract: boolean; }\n",
        "class WithStaticAbstract { static abstract = 0; }\n",
        "abstract class Control { abstract m(): string; }\n",
    );
    for (lang, path) in TS_LANGS {
        run_clean(lang, path, source);
        assert_eq!(
            captures(lang, path, source, "(property_identifier) @name @match")
                .into_iter()
                .filter(|name| *name == "abstract")
                .count(),
            8,
            "{lang:?}: abstract member names are property identifiers"
        );
        assert_eq!(
            captures(
                lang,
                path,
                source,
                "(abstract_method_signature name: (property_identifier) @name) @match"
            ),
            ["m"],
            "{lang:?}: the modifier in the control is not a member name"
        );
        assert_eq!(
            captures(
                lang,
                path,
                source,
                "(abstract_class_declaration name: (type_identifier) @name) @match"
            ),
            ["Control"],
            "{lang:?}: the abstract class modifier is not a member name"
        );
    }
}

#[test]
fn auto_accessors_keep_field_names_initializers_and_method_boundaries() {
    let source = concat!(
        "class Row { public static accessor item = load(); }\n",
        "class State { static accessor\ncurrent = read(); }\n",
        "class Slot { static accessor() {} accessor() {} }\n",
        "abstract class Base { abstract accessor value: number; }\n",
        "abstract class Child extends Base { abstract override accessor value: number; }\n",
        "abstract class Parent { abstract readonly id: number; }\n",
        "abstract class Box extends Parent { abstract override readonly id: number; }\n",
        "class Key { accessor accessor = 2; }\n",
    );
    for (lang, path) in TS_LANGS {
        let analysis = run_clean(lang, path, source);
        assert_eq!(
            analysis
                .facts
                .calls
                .iter()
                .map(|call| call.callee)
                .collect::<Vec<_>>(),
            ["load", "read"],
            "{lang:?}"
        );
        assert_eq!(
            captures(
                lang,
                path,
                source,
                "(public_field_definition name: (_) @name) @match"
            ),
            [
                "item", "accessor", "current", "value", "value", "id", "id", "accessor"
            ],
            "{lang:?}"
        );
        assert_eq!(
            captures(
                lang,
                path,
                source,
                "(method_definition name: (_) @name) @match"
            ),
            ["accessor", "accessor"],
            "{lang:?}"
        );
    }
}

#[test]
fn class_separators_preserve_nested_commas_and_ambient_signatures() {
    for (lang, path) in TS_LANGS {
        run_clean(
            lang,
            path,
            "class Result { static accessor item = combine(a, b); [key: string]: number, }",
        );
        run_clean(lang, path, "interface Row { id: number, name: string }");
        run_clean(
            lang,
            path,
            "declare class Row { id: number, read(): string, }",
        );
    }
}

#[test]
fn contextual_tuple_names_do_not_capture_qualified_types() {
    let source = concat!(
        "namespace type { export type Key = string; export namespace Inner { export type Tag = number } }\n",
        "type Keys = [type.Key, type.Inner.Tag];\n",
        "type Words = [type: type.Key, import: string, false?: boolean];\n",
        "type Optional = [string?, undefined?, false?];\n",
    );
    for (lang, path) in TS_LANGS {
        run_clean(lang, path, source);
        assert_eq!(
            captures(
                lang,
                path,
                source,
                "(nested_type_identifier module: (_) @name) @match"
            ),
            ["type", "type.Inner", "type"]
        );
        assert_eq!(
            captures(
                lang,
                path,
                source,
                "(required_parameter name: (identifier) @name) @match"
            ),
            ["type", "import"]
        );
        assert_eq!(
            captures(
                lang,
                path,
                source,
                "(optional_parameter name: (identifier) @name) @match"
            ),
            ["false"]
        );
    }
}

#[test]
fn declaration_variance_and_contextual_tuple_labels_preserve_names() {
    let source = concat!(
        "type Rows = readonly (readonly [type: string, function?: number])[];\n",
        "type Pipe<in Input, out Output> = (x: Input) => Output;\n",
        "interface Channel<in out Value> { get(): Value; set(v: Value): void }\n",
        "type Getter<out> = () => out;\n",
        "type Read<in out> = (value: out) => void;\n",
        "type Optional = [string?, number?];\n",
    );
    for (lang, path) in TS_LANGS {
        run_clean(lang, path, source);
        assert_eq!(
            captures(
                lang,
                path,
                source,
                "(type_parameter name: (type_identifier) @name) @match"
            ),
            ["Input", "Output", "Value", "out", "out"]
        );
        assert_eq!(
            captures(
                lang,
                path,
                source,
                "(required_parameter name: (identifier) @name) @match"
            ),
            ["type"]
        );
        assert_eq!(
            captures(
                lang,
                path,
                source,
                "(optional_parameter name: (identifier) @name) @match"
            ),
            ["function"]
        );
    }
}

#[test]
fn declared_type_name_keeps_reference_captures() {
    let source = concat!(
        "type type<T = string> = T;\n",
        "interface Card { prop: type<string> }\n",
        "type Box<T> = {tag:T};\n",
        "type Holder = Box<type<string>>;\n",
        "let direct: type<number>;\n",
        "let plain: type;\n",
    );
    let qualified_source = concat!(
        "namespace type { export type Key = string; export type Rest = number; }\n",
        "type Row = [type.Key, ...type.Rest[]];\n",
    );
    let alias = "(type_alias_declaration name: (type_identifier) @name) @match";
    let generic = "(generic_type name: (type_identifier) @name) @match";
    let bare = "(type_annotation (type_identifier) @name) @match";
    let qualified = "(nested_type_identifier module: (_) @name) @match";
    for (lang, path) in TS_LANGS {
        run_clean(lang, path, source);
        run_clean(lang, path, qualified_source);
        assert_eq!(
            captures(lang, path, source, alias),
            ["type", "Box", "Holder"]
        );
        assert_eq!(
            captures(lang, path, source, generic),
            ["type", "Box", "type", "type"]
        );
        assert_eq!(captures(lang, path, source, bare), ["T", "type"]);
        assert_eq!(
            captures(lang, path, qualified_source, qualified),
            ["type", "type"]
        );
    }
}

#[test]
fn predicate_named_type_keeps_identifier_capture() {
    let source = concat!(
        "function isString(type: unknown): type is string { return typeof type === \"string\"; }\n",
        "const isText = (type: unknown): type is string => typeof type === \"string\";\n",
        "function isValue(value: unknown): value is string { return typeof value === \"string\"; }\n",
    );
    let predicate = "(type_predicate name: (identifier) @name) @match";
    let parameter = "(required_parameter pattern: (identifier) @name) @match";
    for (lang, path) in TS_LANGS {
        run_clean(lang, path, source);
        assert_eq!(
            captures(lang, path, source, predicate),
            ["type", "type", "value"]
        );
        assert_eq!(
            captures(lang, path, source, parameter),
            ["type", "type", "value"]
        );
    }
}

#[test]
fn contextual_predicate_names_other_than_type_proof() {
    let names = [
        "readonly",
        "abstract",
        "keyof",
        "infer",
        "unique",
        "undefined",
        "asserts",
    ];
    let predicate_name = "(type_predicate name: (identifier) @name) @match";
    let predicate_text = "(type_predicate) @name @match";
    let asserts_text = "(asserts) @name @match";
    for (lang, path) in TS_LANGS {
        for name in names {
            let guard = format!(
                "function guard({name}: unknown): {name} is string {{ return typeof {name} === 'string'; }}\n"
            );
            let arrow = format!(
                "const guard = ({name}: unknown): {name} is string => typeof {name} === 'string';\n"
            );
            for source in [&guard, &arrow] {
                run_clean(lang, path, source);
                assert_eq!(
                    captures(lang, path, source, predicate_text),
                    [format!("{name} is string")],
                    "{lang:?}: predicate name changed or recovered in {source}"
                );
                assert_eq!(
                    captures(lang, path, source, predicate_name),
                    [name],
                    "{lang:?}: predicate name is not the parameter identifier in {source}"
                );
            }
        }
        let ensure = "function ensure(unique: unknown): asserts unique is string { if (typeof unique !== 'string') throw Error(); }\n";
        run_clean(lang, path, ensure);
        assert_eq!(
            captures(lang, path, ensure, predicate_name),
            ["unique"],
            "{lang:?}: predicate parameter changed in {ensure}"
        );
        assert_eq!(
            captures(lang, path, ensure, asserts_text),
            ["asserts unique is string"],
            "{lang:?}: assertion prefix stolen or predicate recovered"
        );
    }
}

#[test]
fn qualified_tuple_spread_stays_a_nested_type() {
    for (lang, path) in TS_LANGS {
        for name in ["accessor", "module", "async", "override"] {
            let source = format!(
                "namespace {name} {{ export type Head = string; export type Rest = number; }}\n\
                 type Key = [{name}.Head,...{name}.Rest[]];\n\
                 type Named = [...items: string[]];\n"
            );
            run_clean(lang, path, &source);
            assert_eq!(
                captures(
                    lang,
                    path,
                    &source,
                    "(nested_type_identifier module: (_) @name) @match"
                ),
                [name, name],
                "{lang:?}: qualified tuple spread keeps {name} as the module"
            );
            assert_eq!(
                captures(
                    lang,
                    path,
                    &source,
                    "(required_parameter name: (rest_pattern) @name) @match"
                ),
                ["...items"],
                "{lang:?}: named rest tuple member keeps its label"
            );
        }
    }
}

#[test]
fn export_type_as_name_requires_declare_to_stay_an_alias() {
    use sloplint_core::role::CodeRole;
    use sloplint_syntax::{CustomRules, FileInput, Parsers, analyze};

    let custom = CustomRules::compile(&[]).expect("empty custom rules compile");
    for (lang, path) in TS_LANGS {
        for source in [
            "type as = string;",
            "export declare type as = string;",
            "export type { as };",
            "export interface as {}",
        ] {
            run_clean(lang, path, source);
        }
        for source in [
            "export type as = string;",
            "export type as<T> = T;",
            "export type /* comment */ as = string;",
            "export type as /* comment */ = string;",
            "export type\nas = string;",
        ] {
            let input = FileInput {
                lang,
                path,
                source,
                role: CodeRole::Library,
            };
            let analysis = analyze(&mut Parsers::new(), &input, &custom);
            assert!(
                analysis.parse_error.is_some() && !analysis.timed_out,
                "{lang:?}: must reject {source:?}"
            );
        }
    }
}

#[test]
fn contextual_type_alias_names_keep_type_roles() {
    let source = concat!(
        "type as<T> = T;\n",
        "type satisfies<T> = T;\n",
        "type abstract<T> = T;\n",
        "type Bag = as<satisfies<abstract<string>>>;\n",
    );
    for (lang, path) in TS_LANGS {
        run_clean(lang, path, source);
        assert_eq!(
            captures(
                lang,
                path,
                source,
                "(type_alias_declaration name: (type_identifier) @name) @match"
            ),
            ["as", "satisfies", "abstract", "Bag"],
            "{lang:?}"
        );
        assert_eq!(
            captures(
                lang,
                path,
                source,
                "(generic_type name: (type_identifier) @name) @match"
            ),
            ["as", "satisfies", "abstract"],
            "{lang:?}"
        );
    }
}

#[test]
fn intrinsic_direct_alias_tails_reject_but_qualified_and_nested_uses_parse() {
    use sloplint_core::role::CodeRole;
    use sloplint_syntax::{CustomRules, FileInput, Parsers, analyze};

    let rejected = [
        "type X = intrinsic[];\n",
        "type X = intrinsic<number>;\n",
        "type X = intrinsic | string;\n",
        "type X = intrinsic['x'];\n",
        "type X = intrinsic extends string ? 1 : 2;\n",
        "type X = intrinsic /*gap*/ [1];\n",
        "type X = intrinsic /*\n*/ [keyof T];\n",
    ];
    let valid = [
        "type X = intrinsic;\n",
        "type X = intrinsic.T;\n",
        "let x: intrinsic<number>;\n",
        "type X = (intrinsic[]);\n",
        "type X = A<intrinsic<number>>;\n",
        "type X = string | intrinsic[];\n",
        "type X = | intrinsic | string;\n",
        "type X = intrinsic /*gap*/ .T[];\n",
        "type X = intrinsicSuffix<number>;\n",
        "type X = intrinsic /*\n*/ [1];\n",
        "type X = intrinsic /*\r\n*/ [1];\n",
        "type X = intrinsic /*\n*/ [1][0];\n",
        "type X = intrinsic /*\n*/ [];\n",
        "type X = intrinsic /*\n*/ [][0];\n",
    ];
    let custom = CustomRules::compile(&[]).expect("empty custom rules compile");
    for (lang, path) in TS_LANGS {
        for source in rejected {
            let input = FileInput {
                lang,
                path,
                source,
                role: CodeRole::Library,
            };
            let analysis = analyze(&mut Parsers::new(), &input, &custom);
            assert!(
                !analysis.timed_out,
                "{lang:?}: timed out on rejected {source:?}"
            );
            let error = analysis
                .parse_error
                .expect("rejected source must produce a parse error");
            let intrinsic_start = source
                .find("intrinsic")
                .expect("rejected source contains intrinsic");
            let tail_end = source[intrinsic_start..]
                .find('\n')
                .map_or(source.len(), |index| intrinsic_start + index);
            let error_byte = usize::try_from(error.byte).expect("error byte fits usize");
            assert!(
                (intrinsic_start..=tail_end).contains(&error_byte),
                "{lang:?}: error at {error:?} is not in the intrinsic value or its tail in {source:?}"
            );
        }
        for source in valid {
            run_clean(lang, path, source);
        }
    }
}

#[test]
fn bigint_primitive_rejects_type_arguments_but_keeps_contextual_names() {
    for (dialect, language) in [
        ("TypeScript", tree_sitter_typescript::LANGUAGE_TYPESCRIPT),
        ("TSX", tree_sitter_typescript::LANGUAGE_TSX),
    ] {
        let mut parser = tree_sitter::Parser::new();
        parser
            .set_language(&language.into())
            .expect("TypeScript grammar loads");
        for source in [
            "type T = bigint<number>;\n",
            "type T = ReadonlyArray<bigint<string>>;\n",
        ] {
            let tree = parser.parse(source, None).expect("parser returns a tree");
            assert!(
                tree.root_node().has_error(),
                "{dialect} accepted {source:?}"
            );
        }
    }
    let guard = "function guard(bigint: unknown): bigint is bigint { return typeof bigint === 'bigint'; }\n";
    let labeled = "type Shape = [bigint: bigint];\n";
    let qualified = concat!(
        "namespace bigint { export type Key = number; }\n",
        "type Keys = [bigint.Key,...bigint.Key[]];\n",
    );
    for (lang, path) in TS_LANGS {
        run_clean(lang, path, guard);
        run_clean(lang, path, labeled);
        run_clean(lang, path, qualified);
        assert_eq!(
            captures(
                lang,
                path,
                guard,
                "(required_parameter pattern: (identifier) @name) @match"
            ),
            ["bigint"],
            "{lang:?}"
        );
        assert_eq!(
            captures(
                lang,
                path,
                guard,
                "(type_predicate name: (identifier) @name) @match"
            ),
            ["bigint"],
            "{lang:?}"
        );
        assert_eq!(
            captures(
                lang,
                path,
                guard,
                "(type_predicate (predefined_type) @name) @match"
            ),
            ["bigint"],
            "{lang:?}"
        );
        assert_eq!(
            captures(
                lang,
                path,
                labeled,
                "(required_parameter name: (identifier) @name) @match"
            ),
            ["bigint"],
            "{lang:?}"
        );
        assert_eq!(
            captures(
                lang,
                path,
                labeled,
                "(required_parameter type: (type_annotation (predefined_type) @name)) @match"
            ),
            ["bigint"],
            "{lang:?}"
        );
        assert_eq!(
            captures(
                lang,
                path,
                qualified,
                "(nested_type_identifier module: (_) @name) @match"
            ),
            ["bigint", "bigint"],
            "{lang:?}"
        );
    }
}

#[test]
fn as_namespace_name_keeps_module_and_type_captures() {
    let source = "namespace as {export type T=string;} type X=as.T;\n";
    let dotted = concat!(
        "declare namespace foo.as { export const x: number; }\n",
        "declare namespace as.foo { export const y: number; }\n",
    );
    let guard = "function ensure(x: unknown): asserts x is string | number {return;}\n";
    for (lang, path) in TS_LANGS {
        run_clean(lang, path, source);
        assert_eq!(
            captures(
                lang,
                path,
                source,
                "(internal_module name: (_) @name) @match"
            ),
            ["as"],
            "{lang:?}"
        );
        assert_eq!(
            captures(
                lang,
                path,
                source,
                "(nested_type_identifier module: (_) @name) @match"
            ),
            ["as"],
            "{lang:?}"
        );
        run_clean(lang, path, dotted);
        assert_eq!(
            captures(lang, path, dotted, "(nested_identifier) @name @match"),
            ["foo.as", "as.foo"],
            "{lang:?}"
        );
        run_clean(lang, path, guard);
        let predicates = captures(lang, path, guard, "(type_predicate) @name @match");
        assert_eq!(predicates.len(), 1, "{lang:?}: {guard}");
        assert!(
            predicates[0].ends_with("x is string | number"),
            "{lang:?}: {}",
            predicates[0]
        );
    }
}

#[test]
fn intermediate_contextual_names_keep_qualified_type_modules() {
    for (lang, path) in TS_LANGS {
        for name in ["as", "satisfies", "abstract", "type"] {
            let source = format!(
                "declare namespace foo.{name} {{ export type T = string; }} \
                 type X = foo.{name}.T; type Y = [...foo.{name}.T[]];"
            );
            run_clean(lang, path, &source);
            assert_eq!(
                captures(
                    lang,
                    path,
                    &source,
                    "(internal_module name: (nested_identifier) @name) @match"
                ),
                [format!("foo.{name}")],
                "{lang:?}"
            );
            assert_eq!(
                captures(
                    lang,
                    path,
                    &source,
                    "(nested_type_identifier module: (_) @name) @match"
                ),
                [format!("foo.{name}"), format!("foo.{name}")],
                "{lang:?}"
            );
        }
        let repeated = "type Z = A.as.B.type.C<string>;";
        run_clean(lang, path, repeated);
        assert_eq!(
            captures(
                lang,
                path,
                repeated,
                "(generic_type name: (nested_type_identifier module: (_) @name)) @match"
            ),
            ["A.as.B.type"],
            "{lang:?}"
        );
    }
}

#[test]
fn export_inside_object_type_rejects_but_member_and_namespace_exports_parse() {
    use sloplint_core::role::CodeRole;
    use sloplint_syntax::{CustomRules, FileInput, Parsers, analyze};

    let custom = CustomRules::compile(&[]).expect("empty custom rules compile");
    for (lang, path) in TS_LANGS {
        for source in [
            "type T={ export type X=number; };",
            "type T={export const x:number;};",
            "interface T { export type X = string; }",
            "type T={ export { X }; };",
        ] {
            let input = FileInput {
                lang,
                path,
                source,
                role: CodeRole::Library,
            };
            let analysis = analyze(&mut Parsers::new(), &input, &custom);
            assert!(
                analysis.parse_error.is_some() && !analysis.timed_out,
                "{lang:?}: must reject {source:?}"
            );
        }
        let members = concat!(
            "type Props = { export: string; };\n",
            "interface Methods { export(x: number): string; }\n",
            "type Optional = { export?: number; };\n",
        );
        run_clean(lang, path, members);
        assert_eq!(
            captures(lang, path, members, "(property_identifier) @name @match")
                .into_iter()
                .filter(|name| *name == "export")
                .count(),
            3,
            "{lang:?}: export member names are property identifiers"
        );
        let namespace = "declare namespace Ns { export type X = string; }";
        run_clean(lang, path, namespace);
        assert_eq!(
            captures(
                lang,
                path,
                namespace,
                "(type_alias_declaration name: (type_identifier) @name) @match"
            ),
            ["X"],
            "{lang:?}"
        );
    }
}
