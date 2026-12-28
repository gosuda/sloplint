use crate::config::Strictness;

use crate::facts::{FileFacts, Function};
use crate::finding::{Confidence, Finding, Level, Severity};
use crate::lang::Lang;
use crate::role::{RolePolicy, Shift};
use crate::rules::{Build, Family, FileRule, Preset, RuleInfo, Settings};
use crate::rules::{EmptyOptions, parse_options};

const RUST_FIX: &str = "return a crate error enum (thiserror) that names each failure case";
const ZIG_FIX: &str = "declare the failure cases as an explicit error set on the return type";
const SWIFT_FIX: &str = "throw a typed error enum and declare it in the throws clause";
const JAVA_FIX: &str = "declare the specific exception types in the throws clause";
const NIM_FIX: &str = "name the specific exception types in the raises pragma";
const ML_FIX: &str = "replace exn in the result error slot with a named error variant";
const SCALA_FIX: &str = "use a specific error type in the left side of Either";

pub(crate) const INFO: RuleInfo = RuleInfo {
    id: "agent/typed-error-boundary",
    family: Family::Agent,
    summary: "public functions whose return type hides the failure cases",
    why: "An untyped error hides which failures a caller must handle.",
    confidence: Confidence::Low,
    roles: RolePolicy {
        entry: Shift::Off,
        test: Shift::Off,
        support: Shift::Off,
        bench: Shift::Off,
        example: Shift::Off,
    },
    preset,
    build: Build::File(build),
};

fn preset(strictness: Strictness) -> Preset {
    let level = match strictness {
        Strictness::Minimal | Strictness::Basic | Strictness::Standard => Level::Off,
        Strictness::Strict => Level::At(Severity::Info),
    };
    Preset {
        level,
        options: toml::Table::new(),
    }
}

fn build(options: toml::Table, _settings: &Settings) -> Result<Box<dyn FileRule>, String> {
    let _: EmptyOptions = parse_options(options)?;
    Ok(Box::new(TypedErrorBoundary))
}

struct TypedErrorBoundary;

impl FileRule for TypedErrorBoundary {
    fn check(&self, facts: &FileFacts<'_>, out: &mut Vec<Finding>) {
        if !matches!(
            facts.lang,
            Lang::Rust
                | Lang::Zig
                | Lang::Swift
                | Lang::Java
                | Lang::Nim
                | Lang::Ocaml
                | Lang::OcamlInterface
                | Lang::Scala
                | Lang::TypeScript
                | Lang::Tsx
        ) {
            return;
        }
        for function in &facts.functions {
            if !function.exported() || function.entry_point {
                continue;
            }
            let Some((message, fix)) = untyped_boundary(facts.lang, function) else {
                continue;
            };
            out.push(Finding::at(
                facts,
                function.pos,
                INFO.id,
                Severity::Minor,
                message,
                fix.to_string(),
            ));
        }
    }
}

fn untyped_boundary(lang: Lang, function: &Function<'_>) -> Option<(String, &'static str)> {
    let name = function.name;
    if matches!(lang, Lang::Swift | Lang::Java | Lang::Nim) {
        if !function.untyped_throws {
            return None;
        }
        let fix = match lang {
            Lang::Java => JAVA_FIX,
            Lang::Nim => NIM_FIX,
            _ => SWIFT_FIX,
        };
        return Some((format!("public `{name}` throws an untyped error"), fix));
    }
    let return_type = function.return_type?;
    let fix = match lang {
        Lang::Rust if function.untyped_throws => RUST_FIX,
        Lang::Ocaml | Lang::OcamlInterface if function.untyped_throws => ML_FIX,
        Lang::Scala if function.untyped_throws => SCALA_FIX,
        Lang::TypeScript | Lang::Tsx if function.untyped_throws => {
            "use a specific failure type for the error property of the unsuccessful result"
        }
        Lang::Zig if zig_untyped(return_type) => ZIG_FIX,
        _ => return None,
    };
    let message = format!("public `{name}` returns an untyped error (`{return_type}`)");
    Some((message, fix))
}

fn zig_untyped(return_type: &str) -> bool {
    let trimmed = return_type.trim_start();
    trimmed.starts_with("anyerror!") || trimmed == "anyerror" || trimmed.starts_with('!')
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::facts::{Pos, Visibility};
    use crate::finding::line_starts;

    fn facts(lang: Lang, functions: Vec<Function<'_>>) -> FileFacts<'_> {
        let source = "fn f() {}\n";
        FileFacts {
            lang,
            path: "src/lib.rs",
            source,
            line_starts: line_starts(source),
            line_identities: std::collections::HashMap::new(),
            role: crate::role::CodeRole::Library,
            regions: Vec::new(),
            line_count: 0,
            package: String::new(),
            is_generated: false,
            functions,
            calls: Vec::new(),
            bindings: Vec::new(),
            imports: Vec::new(),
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

    fn function<'s>(
        name: &'s str,
        visibility: Visibility,
        return_type: Option<&'s str>,
    ) -> Function<'s> {
        Function {
            name,
            pos: Pos { line: 5, byte: 0 },
            doc: Vec::new(),
            doc_pos: None,
            visibility,
            signature_forced: false,
            entry_point: false,
            in_test: false,
            is_overload: false,
            is_deprecated: false,
            is_decorated: false,
            is_trait_item: false,
            is_method: false,
            receiver: None,
            params: Vec::new(),
            return_type,
            untyped_throws: false,
            has_value_return: false,
            missing_annotations: Vec::new(),
            cognitive: 0,
            max_depth: 0,
            body_start_byte: 0,
            end_byte: u32::MAX,
            shadow_params: Vec::new(),
            deepest_line: 8,
            end_line: 8,
            sole_call: None,
        }
    }

    fn findings(lang: Lang, functions: Vec<Function<'_>>) -> Vec<Finding> {
        let mut out = Vec::new();
        TypedErrorBoundary.check(&facts(lang, functions), &mut out);
        out
    }

    #[test]
    fn rust_uses_the_analysis_fact_and_preserves_the_return_spelling() {
        let mut load = function(
            "load",
            Visibility::Exported,
            Some("Fallible< (Config, u8) >"),
        );
        load.untyped_throws = true;
        let typed = function(
            "typed",
            Visibility::Exported,
            Some("anyhow::Result<Config>"),
        );
        let found = findings(Lang::Rust, vec![load, typed]);
        assert_eq!(found.len(), 1);
        assert_eq!(
            found[0].message,
            "public `load` returns an untyped error (`Fallible< (Config, u8) >`)"
        );
        assert_eq!(found[0].fix, RUST_FIX);
    }

    #[test]
    fn rust_skips_internal_functions_and_entry_points() {
        for visibility in [Visibility::Private, Visibility::Restricted] {
            let mut internal = function("load", visibility, Some("Fallible<()>"));
            internal.untyped_throws = true;
            assert!(findings(Lang::Rust, vec![internal]).is_empty());
        }
        let mut entry = function("main", Visibility::Exported, Some("Fallible<()>"));
        entry.untyped_throws = true;
        entry.entry_point = true;
        assert!(findings(Lang::Rust, vec![entry]).is_empty());
    }

    #[test]
    fn support_region_functions_flag_for_role_lowering() {
        let mut load = function("load", Visibility::Exported, Some("Fallible<Config>"));
        load.untyped_throws = true;
        load.in_test = true;
        assert_eq!(findings(Lang::Rust, vec![load]).len(), 1);
    }

    #[test]
    fn java_uses_the_declared_exception_instead_of_the_return_type() {
        let mut load = function("load", Visibility::Exported, Some("String"));
        assert!(untyped_boundary(Lang::Java, &load).is_none());
        load.untyped_throws = true;
        assert_eq!(
            untyped_boundary(Lang::Java, &load),
            Some(("public `load` throws an untyped error".into(), JAVA_FIX))
        );
    }

    #[test]
    fn swift_reports_untyped_throws_without_a_return_type() {
        let mut load = function("load", Visibility::Exported, None);
        load.untyped_throws = true;
        let typed = function("typed", Visibility::Exported, None);
        let found = findings(Lang::Swift, vec![load, typed]);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].message, "public `load` throws an untyped error");
        assert_eq!(found[0].fix, SWIFT_FIX);
    }

    #[test]
    fn zig_reports_inferred_and_unbounded_but_not_typed_error_sets() {
        for ty in ["!Config", "anyerror!Config", "anyerror"] {
            let typed = function("typed", Visibility::Exported, Some("LoadError!Config"));
            let load = function("load", Visibility::Exported, Some(ty));
            let found = findings(Lang::Zig, vec![typed, load]);
            assert_eq!(found.len(), 1);
            assert_eq!(
                found[0].message,
                format!("public `load` returns an untyped error (`{ty}`)")
            );
            assert_eq!(found[0].fix, ZIG_FIX);
        }
    }

    #[test]
    fn preset_pins_off_at_standard_and_info_at_strict() {
        assert_eq!(
            INFO.confidence,
            Confidence::Low,
            "typed-error-boundary ships at low confidence"
        );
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
        let strict_preset = preset(Strictness::Strict);
        assert_eq!(
            strict_preset.level,
            Level::At(Severity::Info),
            "strict reports at info"
        );
        let rule =
            build(strict_preset.options, &Settings::default()).expect("strict preset builds");
        let mut load = function("load", Visibility::Exported, Some("Fallible<Config>"));
        load.untyped_throws = true;
        let mut out = Vec::new();
        rule.check(&facts(Lang::Rust, vec![load]), &mut out);
        assert_eq!(
            out.len(),
            1,
            "strict flags the untyped boundary on a positive input"
        );
    }
}
