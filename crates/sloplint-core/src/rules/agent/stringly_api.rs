use serde::{Deserialize, Serialize};

use crate::config::Strictness;
use crate::facts::{FileFacts, Param, PrimitiveKind, powershell_primitive};
use crate::finding::{Confidence, Finding, Level, Severity};
use crate::lang::Lang;
use crate::role::{RolePolicy, Shift};
use crate::rules::{Build, Family, FileRule, Preset, RuleInfo, Settings, Thresholds};
use crate::rules::{parse_options, threshold_options};

const FIX: &str = "wrap these parameters in distinct newtypes or one named struct";

pub(crate) const INFO: RuleInfo = RuleInfo {
    id: "agent/stringly-api",
    family: Family::Agent,
    summary: "runs of consecutive primitive parameters of swappable types",
    why: "Adjacent primitive parameters of one type can be swapped without a compile error.",
    confidence: Confidence::Low,
    roles: RolePolicy {
        entry: Shift::Lower1,
        test: Shift::Off,
        support: Shift::Lower1,
        bench: Shift::Off,
        example: Shift::Off,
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

struct StringlyApi {
    thresholds: Thresholds,
}

fn preset(strictness: Strictness) -> Preset {
    let (level, minor_at, major_at, critical_at, blocker_at) = match strictness {
        Strictness::Minimal => (Level::Off, 3, 4, 6, 8),
        Strictness::Basic => (Level::Off, 3, 4, 6, 8),
        Strictness::Standard => (Level::Off, 3, 4, 6, 8),
        Strictness::Strict => (Level::At(Severity::Info), 3, 4, 6, 8),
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
    Ok(Box::new(StringlyApi { thresholds }))
}

impl FileRule for StringlyApi {
    fn check(&self, facts: &FileFacts<'_>, out: &mut Vec<Finding>) {
        // Consecutive same-type binders are conventional proof statements
        // in Dafny and Lean; bundling them would change how lemmas apply.
        if matches!(facts.lang, Lang::Dafny | Lang::Lean) {
            return;
        }
        for function in &facts.functions {
            if !function.actionable_api() || function.is_overload {
                continue;
            }
            let Some((start, len)) = longest_run(facts.lang, &function.params) else {
                continue;
            };
            let Some(severity) = self
                .thresholds
                .grade(u32::try_from(len).unwrap_or(u32::MAX))
            else {
                continue;
            };
            let names = function.params[start..start + len]
                .iter()
                .map(|param| param.name)
                .collect::<Vec<_>>()
                .join(", ");
            let name = function.name;
            let minor_at = self.thresholds.minor_at;
            let major_at = self.thresholds.major_at;
            let critical_at = self.thresholds.critical_at;
            let blocker_at = self.thresholds.blocker_at;
            let message = format!(
                "`{name}` takes {len} consecutive primitive parameters ({names}) that callers can swap (minor at {minor_at}, major at {major_at}, critical at {critical_at}, blocker at {blocker_at})"
            );
            out.push(Finding::at(
                facts,
                function.pos,
                INFO.id,
                severity,
                message,
                FIX.to_string(),
            ));
        }
    }
}

fn longest_run(lang: Lang, params: &[Param<'_>]) -> Option<(usize, usize)> {
    let mut best = (0usize, 0usize);
    let mut start = 0usize;
    let mut open = None;
    for (index, param) in params.iter().enumerate() {
        let next = counts(param).then(|| (param.primitive_kind, run_type(lang, param)));
        if open == next {
            continue;
        }
        if open.is_some() {
            best = longer(best, (start, index - start));
        }
        start = index;
        open = next;
    }
    if open.is_some() {
        best = longer(best, (start, params.len() - start));
    }
    (best.1 > 0).then_some(best)
}

fn run_type<'s>(lang: Lang, param: &Param<'s>) -> Option<&'s str> {
    if lang == Lang::PowerShell {
        param.ty.map(|ty| powershell_primitive(ty).0)
    } else {
        param.ty
    }
}

fn longer(current: (usize, usize), candidate: (usize, usize)) -> (usize, usize) {
    if candidate.1 > current.1 {
        candidate
    } else {
        current
    }
}

fn counts(param: &Param<'_>) -> bool {
    !param.is_variadic
        && !param.keyword_only
        && !param.has_default
        && param.primitive_kind != PrimitiveKind::Other
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::facts::{Function, Pos, Visibility};
    use crate::finding::line_starts;
    use crate::lang::Lang;

    fn param(
        name: &str,
        primitive_kind: PrimitiveKind,
        has_default: bool,
        keyword_only: bool,
        is_variadic: bool,
    ) -> Param<'_> {
        Param {
            name,
            ty: None,
            primitive_kind,
            has_default,
            bool_default: has_default,
            keyword_only,
            is_variadic,
        }
    }

    fn plain(name: &str, primitive_kind: PrimitiveKind) -> Param<'_> {
        param(name, primitive_kind, false, false, false)
    }

    fn typed(
        name: &'static str,
        primitive_kind: PrimitiveKind,
        ty: &'static str,
    ) -> Param<'static> {
        Param {
            name,
            ty: Some(ty),
            primitive_kind,
            has_default: false,
            bool_default: false,
            keyword_only: false,
            is_variadic: false,
        }
    }

    fn function<'s>(name: &'s str, params: Vec<Param<'s>>) -> Function<'s> {
        Function {
            name,
            pos: Pos { line: 9, byte: 0 },
            doc: Vec::new(),
            doc_pos: None,
            visibility: Visibility::Exported,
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
            has_value_return: false,
            missing_annotations: Vec::new(),
            cognitive: 0,
            max_depth: 0,
            body_start_byte: 0,
            end_byte: u32::MAX,
            shadow_params: Vec::new(),
            deepest_line: 12,
            end_line: 12,
            sole_call: None,
        }
    }

    fn strict() -> Box<dyn FileRule> {
        let preset = preset(Strictness::Strict);
        build(preset.options, &Settings::default()).expect("strict preset builds")
    }

    fn names(lang: Lang, rule: &dyn FileRule, functions: Vec<Function<'_>>) -> Vec<String> {
        let source = "fn f() {}\n";
        let facts = FileFacts {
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
        };
        let mut out = Vec::new();
        rule.check(&facts, &mut out);
        out.into_iter().map(|finding| finding.message).collect()
    }

    fn triple() -> Vec<Param<'static>> {
        vec![
            plain("a", PrimitiveKind::Int),
            plain("b", PrimitiveKind::Int),
            plain("c", PrimitiveKind::Int),
        ]
    }

    #[test]
    fn same_kind_triple_flags_while_mixed_and_pairs_stay_silent() {
        let rule = strict();
        let found = names(
            Lang::Rust,
            rule.as_ref(),
            vec![
                function(
                    "mixed",
                    vec![
                        plain("a", PrimitiveKind::Str),
                        plain("b", PrimitiveKind::Str),
                        plain("c", PrimitiveKind::Int),
                    ],
                ),
                function(
                    "pair",
                    vec![
                        plain("message", PrimitiveKind::Str),
                        plain("fix", PrimitiveKind::Str),
                    ],
                ),
                function("triple", triple()),
            ],
        );
        assert_eq!(found.len(), 1);
        assert!(found[0].starts_with("`triple` takes 3 consecutive"));
    }

    #[test]
    fn bigint_and_rust_widths_break_the_run_while_identical_text_joins() {
        let rule = strict();
        let mixed = names(
            Lang::Rust,
            rule.as_ref(),
            vec![
                function(
                    "ts_mixed",
                    vec![
                        typed("a", PrimitiveKind::Int, "number"),
                        typed("b", PrimitiveKind::Int, "bigint"),
                        typed("c", PrimitiveKind::Int, "number"),
                    ],
                ),
                function(
                    "rust_mixed",
                    vec![
                        typed("a", PrimitiveKind::Int, "i32"),
                        typed("b", PrimitiveKind::Int, "u64"),
                        typed("c", PrimitiveKind::Int, "i32"),
                    ],
                ),
            ],
        );
        assert!(mixed.is_empty());
        let found = names(
            Lang::Rust,
            rule.as_ref(),
            vec![function(
                "same_text",
                vec![
                    typed("a", PrimitiveKind::Int, "number"),
                    typed("b", PrimitiveKind::Int, "number"),
                    typed("c", PrimitiveKind::Int, "number"),
                ],
            )],
        );
        assert_eq!(found.len(), 1);
        assert!(found[0].starts_with("`same_text` takes 3 consecutive"));
    }

    #[test]
    fn only_powershell_joins_mixed_case_aliases_and_qualified_primitives() {
        let rule = strict();
        for (kind, first, second, third) in [
            (
                PrimitiveKind::Str,
                "[String]",
                "[SYSTEM.String]",
                "[string]",
            ),
            (
                PrimitiveKind::Int,
                "[System.Int32]",
                "[INT]",
                "[system.int32]",
            ),
            (PrimitiveKind::Bool, "[BOOL]", "[System.Boolean]", "[bool]"),
            (PrimitiveKind::Int, "[int]", "[Int32]", "[System.Int32]"),
            (PrimitiveKind::Int, "[LONG]", "[Int64]", "[System.Int64]"),
            (PrimitiveKind::Int, "[Int16]", "[short]", "[System.Int16]"),
            (
                PrimitiveKind::Bool,
                "[bool]",
                "[BOOLEAN]",
                "[System.Boolean]",
            ),
            (
                PrimitiveKind::Bool,
                "[switch]",
                "[SWITCH]",
                "[System.Management.Automation.SwitchParameter]",
            ),
        ] {
            for ty in [first, second, third] {
                assert_eq!(powershell_primitive(ty).1, kind, "{ty}");
            }
            let signature = || {
                function(
                    "Set-Values",
                    vec![
                        typed("First", kind, first),
                        typed("Second", kind, second),
                        typed("Third", kind, third),
                    ],
                )
            };
            let found = names(Lang::PowerShell, rule.as_ref(), vec![signature()]);
            assert!(
                matches!(found.as_slice(), [message] if message.contains("First, Second, Third")),
                "{first}, {second}, {third}: {found:?}"
            );
            assert!(names(Lang::Rust, rule.as_ref(), vec![signature()]).is_empty());
        }
    }

    #[test]
    fn powershell_switch_and_wider_integers_break_alias_runs() {
        let rule = strict();
        let found = names(
            Lang::PowerShell,
            rule.as_ref(),
            vec![
                function(
                    "Set-Flags",
                    vec![
                        typed("Visible", PrimitiveKind::Bool, "[bool]"),
                        typed("Force", PrimitiveKind::Bool, "[switch]"),
                        typed("Enabled", PrimitiveKind::Bool, "[System.Boolean]"),
                    ],
                ),
                function(
                    "Set-Range",
                    vec![
                        typed("Start", PrimitiveKind::Int, "[System.Int32]"),
                        typed("Offset", PrimitiveKind::Int, "[System.Int64]"),
                        typed("End", PrimitiveKind::Int, "[int]"),
                    ],
                ),
                function(
                    "Set-Limits",
                    vec![
                        typed("Min", PrimitiveKind::Int, "[Int16]"),
                        typed("Value", PrimitiveKind::Int, "[int]"),
                        typed("Max", PrimitiveKind::Int, "[short]"),
                    ],
                ),
            ],
        );
        assert!(found.is_empty(), "{found:?}");
    }

    #[test]
    fn powershell_arrays_are_not_scalar_parameters() {
        for ty in [
            "[string[]]",
            "[Int32[]]",
            "[System.Boolean[,]]",
            "[switch[]]",
        ] {
            assert_eq!(powershell_primitive(ty), (ty, PrimitiveKind::Other));
        }
    }
    #[test]
    fn defaulted_keyword_and_overload_params_break_the_run() {
        let rule = strict();
        let mut defaulted: Vec<Param<'_>> = vec![plain("prog", PrimitiveKind::Str)];
        defaulted.push(param("var", PrimitiveKind::Str, true, false, false));
        defaulted.push(param("instruction", PrimitiveKind::Str, true, false, false));
        let mut keyword: Vec<Param<'_>> = vec![plain("a", PrimitiveKind::Str)];
        keyword.push(param("b", PrimitiveKind::Str, false, true, false));
        keyword.push(param("c", PrimitiveKind::Str, false, true, false));
        let mut overloaded = function("overloaded", triple());
        overloaded.is_overload = true;
        let found = names(
            Lang::Rust,
            rule.as_ref(),
            vec![
                function("defaulted", defaulted),
                function("keyword", keyword),
                overloaded,
            ],
        );
        assert!(found.is_empty());
    }
    #[test]
    fn preset_pins_off_at_standard_and_info_at_strict() {
        assert_eq!(
            INFO.confidence,
            Confidence::Low,
            "stringly-api ships at low confidence"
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
        assert_eq!(
            preset(Strictness::Strict).level,
            Level::At(Severity::Info),
            "strict reports at info"
        );
        let rule = strict();
        let found = names(
            Lang::Rust,
            rule.as_ref(),
            vec![function("triple", triple())],
        );
        assert_eq!(
            found.len(),
            1,
            "strict flags the triple on a positive input"
        );
    }
}
