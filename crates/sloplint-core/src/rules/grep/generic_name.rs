use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use super::{parse_options, string_values};
use crate::config::Strictness;
use crate::facts::{FileFacts, Function, Visibility};
use crate::finding::{Confidence, Finding, Level, Severity};
use crate::lang::Lang;
use crate::role::{RolePolicy, Shift};
use crate::rules::{Build, Family, FileRule, Preset, RuleInfo, Settings};
use crate::text::identifier_words;

const DEFAULT_NAMES: &[&str] = &[
    "process",
    "handle",
    "manage",
    "perform",
    "do_work",
    "do_it",
    "get_data",
    "parse_data",
    "run_task",
    "process_data",
    "handle_data",
    "helper",
    "util",
];

pub(crate) const INFO: RuleInfo = RuleInfo {
    id: "grep/generic-name",
    family: Family::Grep,
    summary: "public functions whose names are too generic to search for",
    why: "Generic names match unrelated code in every search.",
    confidence: Confidence::Low,
    roles: RolePolicy {
        entry: Shift::Lower1,
        test: Shift::Off,
        support: Shift::Keep,
        bench: Shift::Off,
        example: Shift::Off,
    },
    preset,
    build: Build::File(build),
};

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Options {
    names: Vec<String>,
}

struct GenericName {
    names: HashSet<String>,
}

fn preset(strictness: Strictness) -> Preset {
    Preset {
        level: match strictness {
            Strictness::Minimal | Strictness::Basic => Level::Off,
            Strictness::Standard | Strictness::Strict => Level::At(Severity::Minor),
        },
        options: fixed_options(),
    }
}

fn fixed_options() -> toml::Table {
    let mut options = toml::Table::new();
    options.insert("names".to_string(), string_values(DEFAULT_NAMES));
    options
}

fn build(options: toml::Table, _settings: &Settings) -> Result<Box<dyn FileRule>, String> {
    let options: Options = parse_options(options)?;
    let mut names = HashSet::new();
    for name in &options.names {
        names.insert(normalized(name));
    }
    Ok(Box::new(GenericName { names }))
}

fn normalized(name: &str) -> String {
    identifier_words(name).collect::<Vec<_>>().join("_")
}

/// The component a declaration introduces. Lean keeps the qualifier in the
/// declared name (`Ledger.handle`, `_root_.helper`) as the identity its
/// references match, while `«…»` keeps its dots inside one component.
fn declared(lang: Lang, name: &str) -> &str {
    if lang != Lang::Lean {
        return name;
    }
    let mut escaped = false;
    let mut start = 0;
    for (at, ch) in name.char_indices() {
        match ch {
            '«' => escaped = true,
            '»' => escaped = false,
            '.' if !escaped => start = at + 1,
            _ => {}
        }
    }
    &name[start..]
}

impl FileRule for GenericName {
    fn check(&self, facts: &FileFacts<'_>, out: &mut Vec<Finding>) {
        // `Process` is the PlusCal domain term for a concurrent process, not
        // a generic name: flagging it asks authors to rename the vocabulary.
        if matches!(facts.lang, Lang::Tlaplus) {
            return;
        }
        let covered = covered_overloads(facts);
        for (index, function) in facts.functions.iter().enumerate() {
            if function.visibility != Visibility::Exported
                || function.signature_forced
                || (facts.lang == Lang::Java && function.return_type.is_none())
                || covered.get(index) == Some(&true)
            {
                continue;
            }
            let name = declared(facts.lang, function.name);
            if !self.names.contains(&normalized(name)) {
                continue;
            }
            out.push(Finding::at(
                facts,
                function.pos,
                INFO.id,
                Severity::Major,
                format!("`{name}` is a generic name shared by unrelated code"),
                "name the item after what it holds or does".to_string(),
            ));
        }
    }
}

/// Marks the Python `@overload` variants whose name another member of their set answers for:
/// the implementation that must follow the variants in a regular module, or an `@override`
/// on the first variant of a set without one, which covers every variant (typing spec,
/// Overloads). Variants without an implementation, as in stubs and protocols, still report.
/// TypeScript keeps one finding per overload signature.
fn covered_overloads(facts: &FileFacts<'_>) -> Vec<bool> {
    let functions = &facts.functions;
    if facts.lang != Lang::Python || !functions.iter().any(|function| function.is_overload) {
        return Vec::new();
    }
    let mut class_starts: Vec<u32> = facts.types.iter().map(|ty| ty.pos.byte).collect();
    class_starts.sort_unstable();
    let mut covered = vec![false; functions.len()];
    let mut implemented = false;
    for (index, pair) in functions.windows(2).enumerate().rev() {
        implemented = continues_overload(facts, &pair[0], &pair[1], &class_starts)
            && (implemented || !pair[1].is_overload);
        covered[index] = implemented;
    }
    let mut forced = false;
    for (index, pair) in functions.windows(2).enumerate() {
        forced = continues_overload(facts, &pair[0], &pair[1], &class_starts)
            && (forced || pair[0].signature_forced);
        covered[index + 1] |= forced;
    }
    covered
}

/// Whether `next` is the following member of `variant`'s overload set: the same name in the
/// same kind of container, after `variant` ends, with no class opening between them.
fn continues_overload(
    facts: &FileFacts<'_>,
    variant: &Function<'_>,
    next: &Function<'_>,
    class_starts: &[u32],
) -> bool {
    let indent = |f: &Function<'_>| {
        let start = *facts.line_starts.get(f.pos.line.checked_sub(1)? as usize)? as usize;
        Some(
            facts
                .source
                .get(start..)?
                .bytes()
                .take_while(|c| matches!(c, b' ' | b'\t'))
                .count(),
        )
    };
    if variant.is_method && indent(variant) != indent(next) {
        return false;
    }
    variant.is_overload
        && next.name == variant.name
        && next.is_method == variant.is_method
        && next.is_trait_item == variant.is_trait_item
        && next.pos.byte >= variant.end_byte
        && class_starts
            .get(class_starts.partition_point(|&start| start < variant.end_byte))
            .is_none_or(|&start| start > next.pos.byte)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::facts::{Function, Pos, TypeDef};
    use crate::lang::Lang;
    use crate::role::CodeRole;

    fn facts(functions: Vec<Function<'static>>) -> FileFacts<'static> {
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

    fn function(name: &'static str, visibility: Visibility) -> Function<'static> {
        Function {
            name,
            pos: Pos { line: 1, byte: 0 },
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
            end_line: 1,
            has_value_return: false,
            params: Vec::new(),
            return_type: None,
            untyped_throws: false,
            missing_annotations: Vec::new(),
            cognitive: 0,
            max_depth: 0,
            body_start_byte: 0,
            end_byte: u32::MAX,
            shadow_params: Vec::new(),
            deepest_line: 0,
            sole_call: None,
        }
    }

    fn rule() -> GenericName {
        let mut names = HashSet::new();
        for name in DEFAULT_NAMES {
            names.insert(normalized(name));
        }
        GenericName { names }
    }

    fn check(names: &GenericName, functions: Vec<Function<'static>>) -> Vec<Finding> {
        let facts = facts(functions);
        let mut out = Vec::new();
        names.check(&facts, &mut out);
        out
    }

    fn variant(name: &'static str, line: u32, is_overload: bool) -> Function<'static> {
        let mut variant = function(name, Visibility::Exported);
        variant.pos = Pos {
            line,
            byte: line * 10,
        };
        variant.end_byte = line * 10 + 9;
        variant.end_line = line;
        variant.is_overload = is_overload;
        variant
    }

    fn method(mut variant: Function<'static>) -> Function<'static> {
        variant.is_method = true;
        variant
    }

    fn flagged_lines(
        lang: Lang,
        functions: Vec<Function<'static>>,
        types: Vec<TypeDef<'static>>,
    ) -> Vec<u32> {
        let mut facts = facts(functions);
        facts.lang = lang;
        facts.types = types;
        facts.source =
            "         \n         \n         \n         \n         \n         \n         \n";
        facts.line_starts = crate::finding::line_starts(facts.source);
        let mut out = Vec::new();
        rule().check(&facts, &mut out);
        out.iter().map(|finding| finding.line).collect()
    }

    #[test]
    fn run_is_no_longer_generic() {
        let out = check(&rule(), vec![function("run", Visibility::Exported)]);
        assert!(out.is_empty(), "run stays silent: {out:?}");
    }

    #[test]
    fn execute_is_no_longer_generic() {
        let out = check(&rule(), vec![function("execute", Visibility::Exported)]);
        assert!(out.is_empty(), "execute stays silent: {out:?}");
    }

    #[test]
    fn restricted_visibility_stays_silent() {
        let out = check(&rule(), vec![function("handle", Visibility::Restricted)]);
        assert!(out.is_empty(), "restricted names stay silent: {out:?}");
    }

    #[test]
    fn exported_generic_still_flags() {
        let out = check(&rule(), vec![function("handle", Visibility::Exported)]);
        assert_eq!(out.len(), 1, "exported generic names flag once: {out:?}");
        assert_eq!(
            out[0].rule.as_ref(),
            INFO.id,
            "the finding carries this rule id"
        );
        assert_eq!(out[0].line, 1, "the finding sits on the definition line");
    }

    #[test]
    fn lean_qualified_names_flag_their_declared_component() {
        let names = [
            "Ledger.handle",
            "_root_.helper",
            "Ledger.handleRefund",
            "Ledger.«run.task»",
            "Ledger.«index.util»",
            "«Ledger.Row».perform",
            "Ledger.process.go",
        ];
        let functions = (1..)
            .zip(names)
            .map(|(line, name)| Function {
                pos: Pos { line, byte: 0 },
                ..function(name, Visibility::Exported)
            })
            .collect();
        let mut facts = facts(functions);
        facts.lang = Lang::Lean;
        let mut out = Vec::new();
        rule().check(&facts, &mut out);
        let flagged: Vec<(u32, &str)> = out
            .iter()
            .map(|finding| (finding.line, finding.message.as_str()))
            .collect();
        assert_eq!(
            flagged,
            [
                (1, "`handle` is a generic name shared by unrelated code"),
                (2, "`helper` is a generic name shared by unrelated code"),
                (4, "`«run.task»` is a generic name shared by unrelated code"),
                (6, "`perform` is a generic name shared by unrelated code"),
            ],
            "qualifiers drop and escaped dots stay inside their component"
        );
    }

    #[test]
    fn default_names_exclude_run_and_execute() {
        assert!(
            !DEFAULT_NAMES.contains(&"run"),
            "run stays out of the default list"
        );
        assert!(
            !DEFAULT_NAMES.contains(&"execute"),
            "execute stays out of the default list"
        );
    }

    #[test]
    fn python_overload_variants_defer_to_their_implementation() {
        let lines = flagged_lines(
            Lang::Python,
            vec![
                variant("handle", 1, true),
                variant("handle", 2, true),
                variant("handle", 3, false),
            ],
            Vec::new(),
        );
        assert_eq!(
            lines,
            [3],
            "one overload set reports once, at its implementation"
        );
    }

    #[test]
    fn python_variants_without_implementation_keep_their_findings() {
        let lines = flagged_lines(
            Lang::Python,
            vec![
                variant("handle", 1, true),
                variant("handle", 2, true),
                variant("process", 3, false),
            ],
            Vec::new(),
        );
        assert_eq!(
            lines,
            [1, 2, 3],
            "stub-only variants still flag, and another name never implements them"
        );
    }

    #[test]
    fn python_overload_set_ends_where_the_next_class_opens() {
        let next_class = TypeDef {
            name: "Writer",
            pos: Pos { line: 5, byte: 50 },
            visibility: Visibility::Exported,
            abstraction: false,
        };
        let lines = flagged_lines(
            Lang::Python,
            vec![
                method(variant("handle", 2, true)),
                method(variant("handle", 3, true)),
                method(variant("handle", 6, false)),
            ],
            vec![next_class],
        );
        assert_eq!(
            lines,
            [2, 3, 6],
            "a same-named method of the next class does not implement these variants"
        );
    }

    #[test]
    fn python_method_variants_are_not_implemented_by_a_module_function() {
        let lines = flagged_lines(
            Lang::Python,
            vec![
                method(variant("handle", 2, true)),
                method(variant("handle", 3, true)),
                variant("handle", 5, false),
            ],
            Vec::new(),
        );
        assert_eq!(
            lines,
            [2, 3, 5],
            "protocol variants and the module function are separate APIs"
        );
    }

    #[test]
    fn python_override_on_the_first_variant_covers_the_set() {
        let mut first = method(variant("handle", 1, true));
        first.signature_forced = true;
        let lines = flagged_lines(
            Lang::Python,
            vec![first, method(variant("handle", 2, true))],
            Vec::new(),
        );
        assert!(
            lines.is_empty(),
            "an override on the first stub fixes every variant's name: {lines:?}"
        );
    }

    #[test]
    fn typescript_overload_signatures_each_flag() {
        let lines = flagged_lines(
            Lang::TypeScript,
            vec![
                variant("handle", 1, true),
                variant("handle", 2, true),
                variant("handle", 3, false),
            ],
            Vec::new(),
        );
        assert_eq!(
            lines,
            [1, 2, 3],
            "TypeScript reports every public overload signature"
        );
    }
}
