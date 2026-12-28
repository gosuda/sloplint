use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use super::{parse_options, string_values};
use crate::config::Strictness;
use crate::facts::{FileFacts, Import, ImportKind};
use crate::finding::{Confidence, Finding, Level, Severity};
use crate::lang::Lang;
use crate::role::{RolePolicy, Shift};
use crate::rules::{Build, Family, FileRule, Preset, RuleInfo, Settings};

pub(crate) const INFO: RuleInfo = RuleInfo {
    id: "grep/no-rename-import",
    family: Family::Grep,
    summary: "import aliases that hide the original name from text search",
    why: "An alias removes the original name from text search at every use site.",
    confidence: Confidence::Low,
    roles: RolePolicy {
        entry: Shift::Keep,
        test: Shift::Lower1,
        support: Shift::Keep,
        bench: Shift::Lower1,
        example: Shift::Keep,
    },
    preset,
    build: Build::File(build),
};

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Options {
    allow: Vec<String>,
}

struct NoRenameImport {
    allow: Vec<String>,
}

fn preset(strictness: Strictness) -> Preset {
    Preset {
        level: match strictness {
            Strictness::Minimal | Strictness::Basic | Strictness::Standard => Level::Off,
            Strictness::Strict => Level::At(Severity::Info),
        },
        options: fixed_options(),
    }
}

fn fixed_options() -> toml::Table {
    let mut options = toml::Table::new();
    options.insert("allow".to_string(), string_values(&[]));
    options
}

fn build(options: toml::Table, _settings: &Settings) -> Result<Box<dyn FileRule>, String> {
    let options: Options = parse_options(options)?;
    let allow = options.allow;
    Ok(Box::new(NoRenameImport { allow }))
}

impl FileRule for NoRenameImport {
    fn check(&self, facts: &FileFacts<'_>, out: &mut Vec<Finding>) {
        // `import M as N` namespacing and `export X as Y` are the documented
        // Quint module-reuse idioms, so the rule stays off Quint.
        if matches!(facts.lang, Lang::Quint) {
            return;
        }
        let mut everywhere: HashMap<&str, u32> = HashMap::new();
        let mut production: HashMap<&str, u32> = HashMap::new();
        for import in &facts.imports {
            if is_synthetic_nim_reexport(facts.lang, import) {
                continue;
            }
            *everywhere.entry(import.name).or_insert(0) += 1;
            if !import.in_test {
                *production.entry(import.name).or_insert(0) += 1;
            }
        }
        let bound = bound_names(facts);
        for import in &facts.imports {
            if is_synthetic_nim_reexport(facts.lang, import) {
                continue;
            }
            let Some(alias) = import.alias else { continue };
            let visible = if import.in_test {
                &everywhere
            } else {
                &production
            };
            if !matches!(import.kind, ImportKind::Named | ImportKind::Wildcard) {
                continue;
            }
            if alias == import.name
                || alias == "_"
                || !valid_ident(facts.lang, import.name)
                || keeps_searchable(import.name, alias)
                || bound.contains(import.name)
                || visible.get(import.name).is_some_and(|count| *count > 1)
                || self.allowed(import, alias)
            {
                continue;
            }
            out.push(Finding::at(
                facts,
                import.pos,
                INFO.id,
                Severity::Major,
                format!("import alias `{alias}` hides `{}` from text search", import.name),
                format!(
                    "import `{}` under its own name and qualify it with its module where names collide",
                    import.name
                ),
            ));
        }
    }
}

/// Containment keeps the original name searchable only when the contained
/// name is long enough that a text search for it stays specific: `json`
/// inside `simplejson` survives, but `js` inside `json` and `r` inside
/// `requests` match unrelated text and hide the import.
fn keeps_searchable(name: &str, alias: &str) -> bool {
    const MIN_SEARCHABLE_LEN: usize = 3;
    (name.contains(alias) && alias.chars().nth(MIN_SEARCHABLE_LEN - 1).is_some())
        || (alias.contains(name) && name.chars().nth(MIN_SEARCHABLE_LEN - 1).is_some())
}

/// Nim `export` facts are cloned from the visible import, alias included,
/// so the synthetic reexport neither counts as a collision nor emits a
/// second diagnostic beside the genuine import.
fn is_synthetic_nim_reexport(lang: Lang, import: &Import<'_>) -> bool {
    lang == Lang::Nim && import.is_reexport
}

fn bound_names<'s>(facts: &FileFacts<'s>) -> HashSet<&'s str> {
    let mut bound: HashSet<&'s str> = facts.bindings.iter().map(|binding| binding.name).collect();
    bound.extend(facts.types.iter().map(|ty| ty.name));
    for function in &facts.functions {
        bound.insert(function.name);
        bound.extend(function.receiver);
        bound.extend(function.params.iter().map(|param| param.name));
    }
    bound
}

fn valid_ident(lang: Lang, name: &str) -> bool {
    if lang == Lang::Racket {
        return !name.is_empty() && !name.chars().any(char::is_whitespace);
    }
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if lang == Lang::R {
        return (first == '.' || first.is_alphabetic())
            && chars.all(|ch| matches!(ch, '.' | '_') || ch.is_alphanumeric());
    }
    if first != '_' && !first.is_alphabetic() {
        return false;
    }
    chars.all(|next| next == '_' || next.is_alphanumeric())
}

impl NoRenameImport {
    fn allowed(&self, import: &Import<'_>, alias: &str) -> bool {
        if self.allow.is_empty() {
            return false;
        }
        let bare = format!("{} as {alias}", import.name);
        if self.in_allow(&bare) {
            return true;
        }
        for separator in ["::", ".", "/"] {
            let qualified = format!("{}{separator}{} as {alias}", import.module, import.name);
            if self.in_allow(&qualified) {
                return true;
            }
        }
        let module = format!("{} as {alias}", import.module);
        self.in_allow(&module)
    }

    fn in_allow(&self, candidate: &str) -> bool {
        self.allow.iter().any(|entry| entry.as_str() == candidate)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::facts::{
        Function, ImportScope, MutBinding, Param, Pos, PrimitiveKind, TypeDef, Visibility,
    };
    use crate::lang::Lang;
    use crate::role::CodeRole;
    use std::borrow::Cow;

    fn rule() -> NoRenameImport {
        let options: Options =
            parse_options(preset(Strictness::Strict).options).expect("strict preset parses");
        NoRenameImport {
            allow: options.allow,
        }
    }

    fn facts(imports: Vec<Import<'static>>) -> FileFacts<'static> {
        FileFacts {
            lang: Lang::Python,
            path: "pkg/mod.py",
            source: "",
            line_starts: vec![0],
            line_identities: std::collections::HashMap::new(),
            role: CodeRole::Library,
            regions: Vec::new(),
            line_count: 1,
            package: String::new(),
            is_generated: false,
            functions: Vec::new(),
            calls: Vec::new(),
            bindings: Vec::new(),
            imports,
            types: Vec::new(),
            impls: Vec::new(),
            wildcard_arms: Vec::new(),
            handlers: Vec::new(),
            closure_scopes: Vec::new(),
            function_symbols: Default::default(),
            redundant_elses: Vec::new(),
            blocking_sleeps: Vec::new(),
            assertions: Vec::new(),
            field_copies: Vec::new(),
            field_copy_origins: std::collections::HashMap::new(),
            dynamic_symbols: Vec::new(),
            ambient: Vec::new(),
            comments: Vec::new(),
            body_comments: Vec::new(),
            type_module: None,
            barrel: None,
            has_inline_tests: false,
        }
    }

    fn import(
        module: &'static str,
        name: &'static str,
        alias: Option<&'static str>,
    ) -> Import<'static> {
        Import {
            pos: Pos { line: 1, byte: 0 },
            module: Cow::Borrowed(module),
            name,
            alias,
            kind: ImportKind::Named,
            scope: ImportScope::Module,
            in_test: false,
            is_reexport: false,
            external_root: None,
        }
    }

    fn check(rule: &NoRenameImport, imports: Vec<Import<'static>>) -> Vec<Finding> {
        let facts = facts(imports);
        let mut out = Vec::new();
        rule.check(&facts, &mut out);
        out
    }

    fn in_test(mut import: Import<'static>) -> Import<'static> {
        import.in_test = true;
        import
    }

    fn nim_facts(imports: Vec<Import<'static>>) -> FileFacts<'static> {
        let mut file = facts(imports);
        file.lang = Lang::Nim;
        file
    }

    fn reexport_clone() -> Import<'static> {
        Import {
            pos: Pos { line: 2, byte: 0 },
            kind: ImportKind::Wildcard,
            is_reexport: true,
            ..import("helpers", "helpers", Some("h"))
        }
    }

    fn run(facts: &FileFacts<'_>) -> Vec<Finding> {
        let mut out = Vec::new();
        rule().check(facts, &mut out);
        out
    }

    fn binding(name: &'static str) -> MutBinding<'static> {
        MutBinding {
            name,
            pos: Pos { line: 4, byte: 0 },
            end_line: u32::MAX,
            last_write_line: 4,
            first_write_line: 4,
            write_lines: 0,
            loop_depth: 0,
            visibility_bytes: None,
        }
    }

    fn param(name: &'static str) -> Param<'static> {
        Param {
            name,
            ty: None,
            primitive_kind: PrimitiveKind::Other,
            has_default: false,
            bool_default: false,
            keyword_only: false,
            is_variadic: false,
        }
    }

    fn function(name: &'static str, params: Vec<Param<'static>>) -> Function<'static> {
        Function {
            name,
            pos: Pos { line: 3, byte: 0 },
            doc: Vec::new(),
            doc_pos: None,
            visibility: Visibility::Private,
            signature_forced: false,
            entry_point: false,
            in_test: false,
            is_overload: false,
            is_deprecated: false,
            is_decorated: false,
            is_trait_item: false,
            is_method: false,
            receiver: None,
            params,
            return_type: None,
            untyped_throws: false,
            missing_annotations: Vec::new(),
            cognitive: 0,
            max_depth: 0,
            body_start_byte: 0,
            end_byte: u32::MAX,
            shadow_params: Vec::new(),
            deepest_line: 0,
            end_line: 5,
            has_value_return: false,
            sole_call: None,
        }
    }

    fn renamed_runsc() -> Import<'static> {
        import("example.com/shim/runsc", "runsc", Some("rsc"))
    }

    #[test]
    fn alias_of_a_name_the_file_binds_locally_stays_silent() {
        let mut file = facts(vec![renamed_runsc()]);
        file.bindings.push(binding("runsc"));
        let out = run(&file);
        assert!(out.is_empty(), "a local `runsc` needs the alias: {out:?}");
    }

    #[test]
    fn alias_of_a_name_the_file_takes_as_a_parameter_stays_silent() {
        let mut file = facts(vec![renamed_runsc()]);
        file.functions
            .push(function("Start", vec![param("ctx"), param("runsc")]));
        let out = run(&file);
        assert!(
            out.is_empty(),
            "a `runsc` parameter needs the alias: {out:?}"
        );
    }

    #[test]
    fn alias_of_a_name_the_file_declares_as_a_function_stays_silent() {
        let mut file = facts(vec![renamed_runsc()]);
        file.functions.push(function("runsc", Vec::new()));
        let out = run(&file);
        assert!(
            out.is_empty(),
            "a `runsc` function needs the alias: {out:?}"
        );
    }

    #[test]
    fn alias_of_a_name_the_file_declares_as_a_type_stays_silent() {
        let mut file = facts(vec![renamed_runsc()]);
        file.types.push(TypeDef {
            name: "runsc",
            pos: Pos { line: 3, byte: 0 },
            visibility: Visibility::Private,
            abstraction: false,
        });
        let out = run(&file);
        assert!(out.is_empty(), "a `runsc` type needs the alias: {out:?}");
    }

    #[test]
    fn alias_beside_bindings_of_other_names_still_flags() {
        let mut file = facts(vec![renamed_runsc()]);
        file.bindings.push(binding("service"));
        file.functions.push(function("New", vec![param("ctx")]));
        assert_eq!(run(&file).len(), 1, "no local `runsc` exists");
    }

    #[test]
    fn a_test_import_of_the_same_name_does_not_excuse_a_production_alias() {
        let imports = vec![
            import("crate::parser", "Parser", Some("Analyzer")),
            in_test(import("crate::fixtures", "Parser", None)),
        ];
        assert_eq!(check(&rule(), imports).len(), 1);
    }

    #[test]
    fn a_test_alias_beside_a_production_import_of_the_name_stays_silent() {
        let imports = vec![
            import("crate::parser", "Parser", None),
            in_test(import("crate::fixtures", "Parser", Some("Fake"))),
        ];
        assert_eq!(check(&rule(), imports).len(), 0);
    }

    #[test]
    fn an_aliased_wildcard_import_renames_its_module() {
        let opened = Import {
            kind: ImportKind::Wildcard,
            ..import("std/strutils", "strutils", Some("su"))
        };
        let out = check(&rule(), vec![opened]);
        assert_eq!(out.len(), 1, "`strutils` vanishes behind `su`: {out:?}");
    }

    #[test]
    fn a_wildcard_import_without_an_alias_stays_silent() {
        let opened = Import {
            kind: ImportKind::Wildcard,
            ..import("std/strutils", "strutils", None)
        };
        let out = check(&rule(), vec![opened]);
        assert!(out.is_empty(), "nothing is renamed: {out:?}");
    }

    #[test]
    fn identity_alias_stays_silent() {
        let out = check(&rule(), vec![import("os", "path", Some("path"))]);
        assert!(out.is_empty(), "identity aliases stay silent: {out:?}");
    }

    #[test]
    fn containment_alias_stays_silent() {
        let out = check(
            &rule(),
            vec![import("simplejson", "simplejson", Some("json"))],
        );
        assert!(out.is_empty(), "containment aliases stay silent: {out:?}");
    }

    #[test]
    fn racket_keeps_literal_symbol_spelling_in_diagnostics_and_exceptions() {
        let mut file = facts(vec![import("format.rkt", "render-header", Some("paint"))]);
        file.lang = Lang::Racket;
        let found = run(&file);
        assert_eq!(found.len(), 1);
        assert!(found[0].message.contains("`render-header`"));
        let mut allowed = rule();
        allowed.allow.push("render-header as paint".into());
        let mut out = Vec::new();
        allowed.check(&file, &mut out);
        assert!(out.is_empty());
        file.imports[0].alias = Some("render-header-again");
        assert!(run(&file).is_empty());
        file.imports[0].alias = Some("paint");
        file.bindings.push(binding("render-header"));
        assert!(run(&file).is_empty());
    }

    #[test]
    fn short_substring_aliases_flag() {
        for (module, name, alias) in [
            ("json", "json", "js"),
            ("requests", "requests", "r"),
            ("numpy", "numpy", "n"),
            ("palette", "étoile", "ét"),
            ("script", "計算機", "計"),
        ] {
            let out = check(&rule(), vec![import(module, name, Some(alias))]);
            assert_eq!(out.len(), 1, "`{alias}` hides `{name}`: {out:?}");
        }
    }

    #[test]
    fn long_substring_aliases_stay_silent() {
        for (module, name, alias) in [
            ("os", "path", "module_path"),
            ("gettext", "gettext", "translation_gettext"),
        ] {
            let out = check(&rule(), vec![import(module, name, Some(alias))]);
            assert!(out.is_empty(), "`{name}` stays searchable: {out:?}");
        }
    }

    #[test]
    fn underscore_alias_stays_silent() {
        let out = check(&rule(), vec![import("gettext", "gettext", Some("_"))]);
        assert!(out.is_empty(), "underscore aliases stay silent: {out:?}");
    }

    #[test]
    fn non_identifier_target_stays_silent() {
        let out = check(&rule(), vec![import("pkg", "foo-bar", Some("fb"))]);
        assert!(
            out.is_empty(),
            "non-identifier targets stay silent: {out:?}"
        );
    }

    #[test]
    fn true_rename_still_flags() {
        let out = check(&rule(), vec![import("numpy", "numpy", Some("np"))]);
        assert_eq!(out.len(), 1, "strict flags a true rename once: {out:?}");
        assert!(
            out[0].message.contains("`np` hides `numpy`"),
            "the finding names the alias and the hidden import: {}",
            out[0].message
        );
    }

    #[test]
    fn off_at_standard_info_at_strict() {
        assert_eq!(
            preset(Strictness::Minimal).level,
            Level::Off,
            "minimal stays off"
        );
        assert_eq!(
            preset(Strictness::Basic).level,
            Level::Off,
            "basic stays off"
        );
        assert_eq!(
            preset(Strictness::Standard).level,
            Level::Off,
            "standard stays off"
        );
        assert_eq!(
            preset(Strictness::Strict).level,
            Level::At(Severity::Info),
            "strict stays informational"
        );
        assert_eq!(INFO.confidence, Confidence::Low, "confidence stays low");
        let out = check(&rule(), vec![import("numpy", "numpy", Some("np"))]);
        assert_eq!(out.len(), 1, "strict flags a true rename once: {out:?}");
    }

    #[test]
    fn nim_export_of_an_aliased_from_import_keeps_the_original_diagnostic() {
        let alone = run(&nim_facts(vec![import("helpers", "helpers", Some("h"))]));
        let with_reexport = run(&nim_facts(vec![
            import("helpers", "helpers", Some("h")),
            reexport_clone(),
        ]));
        assert_eq!(
            alone.len(),
            1,
            "the genuine aliased import flags once: {alone:?}"
        );
        assert_eq!(alone[0].line, 1, "the diagnostic stays at line 1");
        assert!(
            alone[0].message.contains("`h` hides `helpers`"),
            "the finding names `h` hiding `helpers`: {}",
            alone[0].message
        );
        assert_eq!(
            alone, with_reexport,
            "the synthetic Nim reexport keeps the original diagnostic exactly"
        );
    }

    #[test]
    fn non_nim_reexport_alias_still_flags() {
        let alone = run(&facts(vec![reexport_clone()]));
        assert_eq!(
            alone.len(),
            1,
            "a Python reexport alias still flags once: {alone:?}"
        );
        let collided = run(&facts(vec![
            import("helpers", "helpers", Some("h")),
            reexport_clone(),
        ]));
        assert!(
            collided.is_empty(),
            "a Python genuine import plus its reexport clone still collide to silence: {collided:?}"
        );
    }
}
