use super::{EmptyOptions, parse_options};
use crate::config::Strictness;
use crate::facts::{FileFacts, Import, ImportKind, ImportScope};
use crate::finding::{Confidence, Finding, Level, Severity};
use crate::lang::Lang;
use crate::role::{RolePolicy, Shift};
use crate::rules::{Build, Family, FileRule, Preset, RuleInfo, Settings};

pub(crate) const INFO: RuleInfo = RuleInfo {
    id: "grep/no-wildcard-import",
    family: Family::Grep,
    summary: "wildcard imports that hide where each name comes from",
    why: "A wildcard import hides where each name comes from.",
    confidence: Confidence::Low,
    roles: RolePolicy {
        entry: Shift::Keep,
        test: Shift::Off,
        support: Shift::Lower1,
        bench: Shift::Off,
        example: Shift::Lower1,
    },
    preset,
    build: Build::File(build),
};

struct NoWildcardImport;

fn preset(strictness: Strictness) -> Preset {
    Preset {
        level: match strictness {
            Strictness::Minimal | Strictness::Basic | Strictness::Standard => Level::Off,
            Strictness::Strict => Level::At(Severity::Info),
        },
        options: toml::Table::new(),
    }
}

fn build(options: toml::Table, _settings: &Settings) -> Result<Box<dyn FileRule>, String> {
    parse_options::<EmptyOptions>(options)?;
    Ok(Box::new(NoWildcardImport))
}

impl FileRule for NoWildcardImport {
    fn check(&self, facts: &FileFacts<'_>, out: &mut Vec<Finding>) {
        if matches!(facts.lang, Lang::Quint | Lang::Lean | Lang::Nim) {
            return;
        }
        for import in &facts.imports {
            if !opens_names(facts.lang, import)
                || import.scope != ImportScope::Module
                || (facts.lang == Lang::Rust && rust_glob_exempt(&import.module))
            {
                continue;
            }
            out.push(Finding::at(
                facts,
                import.pos,
                INFO.id,
                Severity::Major,
                format!("wildcard import from `{}`", import.module),
                match facts.lang {
                    Lang::Tlaplus => "name the instance and qualify references to its definitions",
                    Lang::Alloy => "name the opened module with `as` and qualify its members",
                    _ => "list the imported names explicitly",
                }
                .to_string(),
            ));
        }
    }
}

fn opens_names(lang: Lang, import: &Import<'_>) -> bool {
    import.kind == ImportKind::Wildcard
        || (matches!(lang, Lang::Dart | Lang::Swift)
            && import.kind == ImportKind::Namespace
            && import.alias.is_none()
            && !import.is_reexport)
}

fn rust_glob_exempt(module: &str) -> bool {
    module == "self"
        || module.starts_with("self::")
        || module
            .split("::")
            .any(|segment| segment == "prelude" || segment.ends_with("_prelude"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::facts::Pos;
    use crate::lang::Lang;
    use crate::role::CodeRole;
    use std::borrow::Cow;

    fn rule() -> NoWildcardImport {
        NoWildcardImport
    }

    fn facts(imports: Vec<Import<'static>>) -> FileFacts<'static> {
        FileFacts {
            lang: Lang::Rust,
            path: "src/lib.rs",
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

    fn import(module: &'static str, scope: ImportScope) -> Import<'static> {
        Import {
            pos: Pos { line: 1, byte: 0 },
            module: Cow::Borrowed(module),
            name: "*",
            alias: None,
            kind: ImportKind::Wildcard,
            scope,
            in_test: false,
            is_reexport: false,
            external_root: None,
        }
    }

    fn check(rule: &NoWildcardImport, imports: Vec<Import<'static>>) -> Vec<Finding> {
        let facts = facts(imports);
        let mut out = Vec::new();
        rule.check(&facts, &mut out);
        out
    }

    #[test]
    fn prelude_glob_stays_silent() {
        let out = check(
            &rule(),
            vec![import("crate::alloc_prelude", ImportScope::Module)],
        );
        assert!(out.is_empty(), "prelude globs stay silent: {out:?}");
    }

    #[test]
    fn rust_glob_exemptions_do_not_apply_to_other_languages() {
        for lang in [Lang::Tlaplus, Lang::Python, Lang::Java] {
            let mut facts = facts(vec![
                import("Registry_prelude", ImportScope::Module),
                import("prelude", ImportScope::Module),
                import("self", ImportScope::Module),
            ]);
            facts.lang = lang;
            let mut out = Vec::new();
            rule().check(&facts, &mut out);
            let messages: Vec<_> = out
                .iter()
                .map(|finding| finding.message.as_str())
                .collect::<Vec<_>>();
            assert_eq!(
                messages,
                vec![
                    "wildcard import from `Registry_prelude`",
                    "wildcard import from `prelude`",
                    "wildcard import from `self`",
                ],
                "Registry_prelude, prelude, and self are ordinary wildcard sources outside Rust: {messages:?}"
            );
        }
    }

    #[test]
    fn function_local_glob_stays_silent() {
        let out = check(
            &rule(),
            vec![import("other_crate", ImportScope::FunctionLocal)],
        );
        assert!(out.is_empty(), "function-local globs stay silent: {out:?}");
    }

    #[test]
    fn self_glob_stays_silent() {
        let out = check(&rule(), vec![import("self::util", ImportScope::Module)]);
        assert!(out.is_empty(), "self globs stay silent: {out:?}");
    }

    #[test]
    fn foreign_glob_still_flags() {
        let out = check(&rule(), vec![import("other_crate", ImportScope::Module)]);
        assert_eq!(out.len(), 1, "foreign globs flag once: {out:?}");
        assert!(
            out[0].message.contains("other_crate"),
            "the finding names the module: {}",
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
        let strict = build(preset(Strictness::Strict).options, &Settings::default())
            .expect("strict preset builds");
        let facts = facts(vec![import("other_crate", ImportScope::Module)]);
        let mut out = Vec::new();
        strict.check(&facts, &mut out);
        assert_eq!(out.len(), 1, "strict flags a foreign glob once: {out:?}");
    }
}
