use serde::{Deserialize, Serialize};

use crate::config::Strictness;
use crate::facts::{FileFacts, Function};
use crate::finding::{Confidence, Finding, Level, Severity};
use crate::lang::Lang;
use crate::role::{RolePolicy, Shift};
use crate::rules::{Build, Family, FileRule, Preset, RuleInfo, Settings, Thresholds};
use crate::rules::{parse_options, threshold_options};

pub(crate) const INFO: RuleInfo = RuleInfo {
    id: "complexity/param-count",
    family: Family::Complexity,
    summary: "functions that declare too many parameters",
    why: "A long parameter list is easy to pass in the wrong order and hides which values belong together.",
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

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Options {
    minor_at: u32,
    major_at: u32,
    critical_at: u32,
    blocker_at: u32,
}

struct ParamCount {
    thresholds: Thresholds,
}

fn preset(strictness: Strictness) -> Preset {
    let (level, minor_at, major_at, critical_at, blocker_at) = match strictness {
        Strictness::Minimal => (Level::Off, 12, 15, 18, 24),
        Strictness::Basic => (Level::Off, 10, 13, 16, 22),
        Strictness::Standard => (Level::Off, 9, 12, 15, 20),
        Strictness::Strict => (Level::At(Severity::Info), 8, 10, 13, 18),
    };
    Preset {
        level,
        options: threshold_options(minor_at, major_at, critical_at, blocker_at),
    }
}

fn build(options: toml::Table, _settings: &Settings) -> Result<Box<dyn FileRule>, String> {
    let parsed: Options = parse_options(options)?;
    let thresholds = Thresholds::new(
        parsed.minor_at,
        parsed.major_at,
        parsed.critical_at,
        parsed.blocker_at,
    )?;
    Ok(Box::new(ParamCount { thresholds }))
}

/// The function decides its own parameter list.
fn owns_signature(function: &Function<'_>) -> bool {
    // The adapter points a bodiless declaration's body at its name.
    let declared_only = function.body_start_byte == function.pos.byte;
    !function.name.is_empty()
        && !function.signature_forced
        && !function.is_overload
        && (!declared_only || function.is_trait_item)
}

/// Declared parameters that a caller can pass by position.
fn declared(lang: Lang, function: &Function<'_>) -> usize {
    let mut count = 0;
    let mut pattern: Option<&str> = None;
    // A keyword-only parameter cannot be passed in the wrong position.
    for param in function.params.iter().filter(|param| !param.keyword_only) {
        // The Rust adapter emits one entry per name a pattern binds, all with the pattern's type slice.
        let same_pattern = lang == Lang::Rust
            && matches!((pattern, param.ty), (Some(seen), Some(ty)) if std::ptr::eq(seen, ty));
        count += usize::from(!same_pattern);
        pattern = param.ty;
    }
    count
}

impl FileRule for ParamCount {
    fn check(&self, facts: &FileFacts<'_>, out: &mut Vec<Finding>) {
        for function in &facts.functions {
            if !owns_signature(function) {
                continue;
            }
            let count = u32::try_from(declared(facts.lang, function)).unwrap_or(u32::MAX);
            let Some(severity) = self.thresholds.grade(count) else {
                continue;
            };
            let name = function.name;
            let minor_at = self.thresholds.minor_at;
            let major_at = self.thresholds.major_at;
            let critical_at = self.thresholds.critical_at;
            let blocker_at = self.thresholds.blocker_at;
            let message = format!(
                "`{name}` takes {count} parameters (minor at {minor_at}, major at {major_at}, critical at {critical_at}, blocker at {blocker_at})"
            );
            let fix = format!(
                "group the parameters of `{name}` that travel together into one value, or split the function, until it takes fewer than {minor_at}; keyword-only parameters do not count"
            );
            out.push(Finding::at(
                facts,
                function.pos,
                INFO.id,
                severity,
                message,
                fix,
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::facts::{Param, Pos, PrimitiveKind, Visibility};
    use crate::finding::line_starts;
    use crate::lang::Lang;
    use crate::role::CodeRole;

    fn severities(functions: Vec<Function<'_>>) -> Vec<Severity> {
        let source = "fn f() {}\n";
        let facts = FileFacts {
            lang: Lang::Rust,
            path: "src/lib.rs",
            source,
            line_starts: line_starts(source),
            line_identities: std::collections::HashMap::new(),
            role: CodeRole::Library,
            regions: Vec::new(),
            line_count: 1,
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
        };
        let rule = build(preset(Strictness::Strict).options, &Settings::default())
            .expect("strict preset builds");
        let mut out = Vec::new();
        rule.check(&facts, &mut out);
        out.into_iter().map(|finding| finding.severity).collect()
    }

    fn taking(count: usize) -> Function<'static> {
        let param = Param {
            name: "value",
            ty: None,
            primitive_kind: PrimitiveKind::Other,
            has_default: false,
            bool_default: false,
            keyword_only: false,
            is_variadic: false,
        };
        Function {
            name: "f",
            pos: Pos { line: 1, byte: 3 },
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
            params: vec![param; count],
            return_type: None,
            untyped_throws: false,
            missing_annotations: Vec::new(),
            cognitive: 0,
            max_depth: 0,
            body_start_byte: 7,
            end_byte: 9,
            shadow_params: Vec::new(),
            deepest_line: 1,
            end_line: 1,
            has_value_return: false,
            sole_call: None,
        }
    }

    #[test]
    fn grades_by_declared_parameters() {
        assert!(severities(vec![taking(7)]).is_empty());
        assert_eq!(
            severities(vec![taking(8), taking(10), taking(13), taking(18)]),
            [
                Severity::Minor,
                Severity::Major,
                Severity::Critical,
                Severity::Blocker
            ]
        );
    }

    #[test]
    fn keyword_only_parameters_do_not_count() {
        let mut named = taking(12);
        for param in named.params.iter_mut().skip(7) {
            param.keyword_only = true;
        }
        assert!(severities(vec![named]).is_empty());
    }

    #[test]
    fn names_bound_by_one_rust_pattern_are_one_parameter() {
        let tuple = "(u8, u8, u8, u8, u8, u8, u8, u8)";
        let mut destructured = taking(8);
        for param in &mut destructured.params {
            param.ty = Some(tuple);
        }
        assert_eq!(declared(Lang::Rust, &destructured), 1);
        // Go writes `a, b, c int` for three parameters that share one type.
        assert_eq!(declared(Lang::Go, &destructured), 8);
        let types = "u8 u8";
        let mut plain = taking(2);
        plain.params[0].ty = Some(&types[..2]);
        plain.params[1].ty = Some(&types[3..]);
        assert_eq!(declared(Lang::Rust, &plain), 2);
    }

    #[test]
    fn a_signature_set_elsewhere_stays_silent() {
        let mut forced = taking(9);
        forced.signature_forced = true;
        let mut overload = taking(9);
        overload.is_overload = true;
        let mut callback = taking(9);
        callback.name = "";
        let mut declared = taking(9);
        declared.body_start_byte = declared.pos.byte;
        assert!(severities(vec![forced, overload, callback, declared]).is_empty());
    }

    #[test]
    fn a_bodiless_trait_item_owns_its_signature() {
        let mut item = taking(9);
        item.body_start_byte = item.pos.byte;
        item.is_trait_item = true;
        assert_eq!(severities(vec![item]), [Severity::Minor]);
    }

    #[test]
    fn off_through_standard_then_info_at_strict() {
        for strictness in [Strictness::Minimal, Strictness::Basic, Strictness::Standard] {
            assert_eq!(preset(strictness).level, Level::Off, "{strictness:?}");
        }
        assert_eq!(preset(Strictness::Strict).level, Level::At(Severity::Info));
    }
}
