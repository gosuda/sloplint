use std::cmp::Reverse;

use serde::{Deserialize, Serialize};

use crate::config::Strictness;
use crate::facts::{FileFacts, Function};
use crate::finding::{Confidence, Finding, Level, Severity};
use crate::lang::Lang;
use crate::role::{RolePolicy, Shift};
use crate::rules::{Build, Family, FileRule, Preset, RuleInfo, Settings, Thresholds};
use crate::rules::{parse_options, threshold_options};

pub(crate) const INFO: RuleInfo = RuleInfo {
    id: "complexity/function-length",
    family: Family::Complexity,
    summary: "functions whose own code lines exceed the thresholds",
    why: "A long function does several jobs at once and no longer fits in one reading.",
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

struct FunctionLength {
    thresholds: Thresholds,
}

fn preset(strictness: Strictness) -> Preset {
    let (level, minor_at, major_at, critical_at, blocker_at) = match strictness {
        Strictness::Minimal => (Level::Off, 150, 250, 400, 600),
        Strictness::Basic => (Level::Off, 120, 200, 300, 500),
        Strictness::Standard => (Level::Off, 100, 150, 250, 400),
        Strictness::Strict => (Level::At(Severity::Info), 80, 120, 200, 300),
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
    Ok(Box::new(FunctionLength { thresholds }))
}

/// Running count of code lines. A blank line and a line of an own-line comment are not code.
struct CodeLines {
    before: Vec<u32>,
}

impl CodeLines {
    fn of(facts: &FileFacts<'_>) -> CodeLines {
        let mut commented = vec![false; facts.line_starts.len() + 2];
        for comment in &facts.body_comments {
            for line in comment.pos.line..=comment.end_line {
                if let Some(slot) = commented.get_mut(line as usize) {
                    *slot = true;
                }
            }
        }
        let mut before = vec![0];
        let mut count = 0;
        for (line, commented) in facts.source.lines().zip(commented.iter().skip(1)) {
            count += u32::from(!commented && !line.trim().is_empty());
            before.push(count);
        }
        CodeLines { before }
    }

    fn span(&self, first: u32, last: u32) -> u32 {
        let at = |line: u32| {
            let index = (line as usize).min(self.before.len() - 1);
            self.before[index]
        };
        at(last).saturating_sub(at(first.saturating_sub(1)))
    }
}

fn line_of(facts: &FileFacts<'_>, byte: usize) -> u32 {
    let line = facts
        .line_starts
        .partition_point(|&start| start as usize <= byte);
    u32::try_from(line).unwrap_or(u32::MAX)
}

/// Byte where the body starts. The adapter points a bodiless declaration's body at its name.
fn body_start(function: &Function<'_>) -> Option<usize> {
    (function.body_start_byte != function.pos.byte).then_some(function.body_start_byte as usize)
}

/// Byte offset of the closing delimiter. A backslash keeps the next character inside the string.
fn closing(text: &str, quote: &str) -> Option<usize> {
    let mut chars = text.char_indices();
    while let Some((at, c)) = chars.next() {
        if c == '\\' {
            chars.next();
        } else if text[at..].starts_with(quote) {
            return Some(at);
        }
    }
    None
}

/// First and last line of the docstring that opens the body.
/// Elsewhere a leading string is the value the function returns.
fn docstring(facts: &FileFacts<'_>, function: &Function<'_>) -> Option<(u32, u32)> {
    if !matches!(facts.lang, Lang::Python | Lang::Starlark) {
        return None;
    }
    let start = body_start(function)?;
    let body = facts.source.get(start..function.end_byte as usize)?;
    let prefix = body
        .find(|c| !matches!(c, 'r' | 'R' | 'u' | 'U'))
        .filter(|&length| length <= 1)?;
    let quoted = &body[prefix..];
    let quote = ["\"\"\"", "'''"]
        .into_iter()
        .find(|quote| quoted.starts_with(quote))?;
    let close = closing(&quoted[quote.len()..], quote)?;
    Some((
        line_of(facts, start),
        line_of(facts, start + prefix + quote.len() + close),
    ))
}

/// Code lines of each function body without the lines of the functions nested in it.
/// A nested function on a single line shares that line with its parent, so it stays counted.
fn own_lengths(facts: &FileFacts<'_>) -> Vec<u32> {
    let code = CodeLines::of(facts);
    let functions = &facts.functions;
    let mut lengths = Vec::with_capacity(functions.len());
    // Last line of each function that a nested function already took.
    let mut taken = Vec::with_capacity(functions.len());
    for function in functions {
        // A closure without a body node is all body.
        let first = body_start(function).map_or(function.pos.line, |start| line_of(facts, start));
        let doc = docstring(facts, function).map_or(0, |(first, last)| code.span(first, last));
        lengths.push(code.span(first, function.end_line).saturating_sub(doc));
        taken.push(first.saturating_sub(1));
    }
    let mut order: Vec<usize> = (0..functions.len()).collect();
    order.sort_by_key(|&index| {
        (
            functions[index].pos.byte,
            Reverse(functions[index].end_byte),
        )
    });
    let mut open: Vec<usize> = Vec::new();
    for index in order {
        let function = &functions[index];
        while open
            .last()
            .is_some_and(|&outer| functions[outer].end_byte <= function.pos.byte)
        {
            open.pop();
        }
        if let Some(&outer) = open.last()
            && function.end_line > function.pos.line
        {
            // Sibling closures can share a line, which must leave the parent only once.
            let first = function.pos.line.max(taken[outer] + 1);
            let last = function.end_line.min(functions[outer].end_line);
            lengths[outer] = lengths[outer].saturating_sub(code.span(first, last));
            taken[outer] = taken[outer].max(last);
        }
        open.push(index);
    }
    lengths
}

impl FileRule for FunctionLength {
    fn check(&self, facts: &FileFacts<'_>, out: &mut Vec<Finding>) {
        if matches!(facts.lang, Lang::Tlaplus | Lang::Quint | Lang::Alloy) {
            return;
        }
        for (function, value) in facts.functions.iter().zip(own_lengths(facts)) {
            let Some(severity) = self.thresholds.grade(value) else {
                continue;
            };
            let name = if function.name.is_empty() {
                format!("anonymous function at line {}", function.pos.line)
            } else {
                format!("`{}`", function.name)
            };
            let minor_at = self.thresholds.minor_at;
            let major_at = self.thresholds.major_at;
            let critical_at = self.thresholds.critical_at;
            let blocker_at = self.thresholds.blocker_at;
            let message = format!(
                "{value} code lines in {name} (minor at {minor_at}, major at {major_at}, critical at {critical_at}, blocker at {blocker_at})"
            );
            let fix = format!(
                "split {name} into named steps until it has fewer than {minor_at} code lines; blank lines, comment lines and nested functions do not count"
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
    use crate::facts::{BodyComment, Pos, Visibility};
    use crate::finding::line_starts;
    use crate::role::CodeRole;

    fn facts<'s>(
        lang: Lang,
        source: &'s str,
        functions: Vec<Function<'s>>,
        body_comments: Vec<BodyComment<'s>>,
    ) -> FileFacts<'s> {
        FileFacts {
            lang,
            path: "src/lib.rs",
            source,
            line_starts: line_starts(source),
            line_identities: std::collections::HashMap::new(),
            role: CodeRole::Library,
            regions: Vec::new(),
            line_count: u32::try_from(source.lines().count()).unwrap_or(u32::MAX),
            package: String::new(),
            is_generated: false,
            comments: Vec::new(),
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
            body_comments,
            type_module: None,
            barrel: None,
            has_inline_tests: false,
        }
    }

    fn byte_of(source: &str, line: u32) -> u32 {
        line_starts(source)[line as usize - 1]
    }

    /// A function whose name and body open on `first` and whose body ends with `last`.
    fn function<'s>(source: &'s str, name: &'s str, first: u32, last: u32) -> Function<'s> {
        let start = byte_of(source, first);
        Function {
            name,
            pos: Pos {
                line: first,
                byte: start,
            },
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
            params: Vec::new(),
            return_type: None,
            untyped_throws: false,
            missing_annotations: Vec::new(),
            cognitive: 0,
            max_depth: 0,
            body_start_byte: start + 1,
            end_byte: byte_of(source, last + 1),
            shadow_params: Vec::new(),
            deepest_line: first,
            end_line: last,
            has_value_return: false,
            sole_call: None,
        }
    }

    fn comment(source: &str, first: u32, last: u32) -> BodyComment<'_> {
        BodyComment {
            pos: Pos {
                line: first,
                byte: byte_of(source, first),
            },
            end_line: last,
            text: "",
            function: None,
            target: None,
        }
    }

    #[test]
    fn blank_and_comment_lines_are_not_code() {
        let source = "fn f() {\n    a();\n\n    // note\n    /* one\n       two */\n    b();\n}\n";
        let lengths = own_lengths(&facts(
            Lang::Rust,
            source,
            vec![function(source, "f", 1, 8)],
            vec![comment(source, 4, 4), comment(source, 5, 6)],
        ));
        assert_eq!(lengths, [4]);
    }

    #[test]
    fn a_nested_function_keeps_its_own_lines() {
        let source = "fn outer() {\n    a();\n    let inner = || {\n        b();\n        c();\n    };\n    d();\n}\n";
        let lengths = own_lengths(&facts(
            Lang::Rust,
            source,
            vec![
                function(source, "inner", 3, 6),
                function(source, "outer", 1, 8),
            ],
            Vec::new(),
        ));
        assert_eq!(lengths, [4, 4]);
    }

    #[test]
    fn a_single_line_closure_stays_with_its_parent() {
        let source = "fn outer() {\n    let double = |x| x * 2;\n    double(1)\n}\n";
        let mut closure = function(source, "double", 2, 2);
        closure.end_byte = byte_of(source, 3);
        let lengths = own_lengths(&facts(
            Lang::Rust,
            source,
            vec![function(source, "outer", 1, 4), closure],
            Vec::new(),
        ));
        assert_eq!(lengths, [4, 1]);
    }

    #[test]
    fn nested_lines_leave_only_the_direct_parent() {
        let source =
            "fn a() {\n    fn b() {\n        fn c() {\n            x();\n        }\n    }\n}\n";
        let lengths = own_lengths(&facts(
            Lang::Rust,
            source,
            vec![
                function(source, "a", 1, 7),
                function(source, "b", 2, 6),
                function(source, "c", 3, 5),
            ],
            Vec::new(),
        ));
        assert_eq!(lengths, [2, 2, 3]);
    }

    #[test]
    fn a_leading_docstring_is_not_code() {
        let source = "def f():\n    \"\"\"Summary.\n\n    Details.\n    \"\"\"\n    return 1\n";
        let mut documented = function(source, "f", 1, 6);
        documented.body_start_byte = byte_of(source, 2) + 4;
        let lengths = own_lengths(&facts(Lang::Python, source, vec![documented], Vec::new()));
        assert_eq!(lengths, [1]);
    }

    #[test]
    fn a_prefixed_docstring_is_not_code() {
        for prefix in ["r", "R", "u", "U"] {
            let source = format!(
                "def f():\n    {prefix}\"\"\"Summary.\n    Details.\n    \"\"\"\n    return 1\n"
            );
            let mut documented = function(&source, "f", 1, 5);
            documented.body_start_byte = byte_of(&source, 2) + 4;
            let lengths = own_lengths(&facts(Lang::Python, &source, vec![documented], Vec::new()));
            assert_eq!(lengths, [1], "{prefix}");
        }
        let source = "def f():\n    rows = \"\"\"a\n    b\n    \"\"\"\n    return rows\n";
        let mut assigned = function(source, "f", 1, 5);
        assigned.body_start_byte = byte_of(source, 2) + 4;
        let lengths = own_lengths(&facts(Lang::Python, source, vec![assigned], Vec::new()));
        assert_eq!(lengths, [4]);
    }

    #[test]
    fn an_escaped_delimiter_does_not_end_the_docstring() {
        let source =
            "def f():\n    \"\"\"Write \\\"\"\" to quote.\n    More.\n    \"\"\"\n    return 1\n";
        let mut documented = function(source, "f", 1, 5);
        documented.body_start_byte = byte_of(source, 2) + 4;
        let lengths = own_lengths(&facts(Lang::Python, source, vec![documented], Vec::new()));
        assert_eq!(lengths, [1]);
    }

    #[test]
    fn a_leading_string_is_a_value_outside_python_and_starlark() {
        let source = "def template =\n  \"\"\"a\n    b\n    c\"\"\"\n";
        let mut template = function(source, "template", 1, 4);
        template.body_start_byte = byte_of(source, 2) + 2;
        let lengths = own_lengths(&facts(
            Lang::Scala,
            source,
            vec![template.clone()],
            Vec::new(),
        ));
        assert_eq!(lengths, [3]);
        let lengths = own_lengths(&facts(Lang::Starlark, source, vec![template], Vec::new()));
        assert_eq!(lengths, [0]);
    }

    #[test]
    fn signature_lines_and_their_comments_are_not_the_body() {
        let source = "fn f(\n    // first\n    a: u32,\n    // second\n    b: u32,\n) -> u32 {\n    a + b\n}\n";
        let mut split = function(source, "f", 1, 8);
        split.body_start_byte = byte_of(source, 6) + 9;
        let lengths = own_lengths(&facts(Lang::Rust, source, vec![split], Vec::new()));
        assert_eq!(lengths, [3]);
    }

    #[test]
    fn siblings_that_share_a_line_take_it_once() {
        let source =
            "fn outer() {\n    run(|| {\n        a();\n    }, || {\n        b();\n    });\n}\n";
        let shared = byte_of(source, 4);
        let mut first = function(source, "", 2, 4);
        first.end_byte = shared + 5;
        let mut second = function(source, "", 4, 6);
        second.pos.byte = shared + 7;
        second.body_start_byte = shared + 10;
        let lengths = own_lengths(&facts(
            Lang::Rust,
            source,
            vec![function(source, "outer", 1, 7), first, second],
            Vec::new(),
        ));
        assert_eq!(lengths, [2, 3, 3]);
    }

    fn severities(lang: Lang, lines: u32) -> Vec<Severity> {
        let mut source = String::from("fn f() {\n");
        for _ in 0..lines.saturating_sub(2) {
            source.push_str("    step();\n");
        }
        source.push_str("}\n");
        let rule = build(preset(Strictness::Strict).options, &Settings::default()).unwrap();
        let mut out = Vec::new();
        rule.check(
            &facts(
                lang,
                &source,
                vec![function(&source, "f", 1, lines)],
                Vec::new(),
            ),
            &mut out,
        );
        out.into_iter().map(|finding| finding.severity).collect()
    }

    #[test]
    fn grades_by_own_code_lines() {
        assert!(severities(Lang::Rust, 79).is_empty());
        assert_eq!(severities(Lang::Rust, 80), [Severity::Minor]);
        assert_eq!(severities(Lang::Rust, 120), [Severity::Major]);
        assert_eq!(severities(Lang::Rust, 200), [Severity::Critical]);
        assert_eq!(severities(Lang::Rust, 300), [Severity::Blocker]);
    }

    #[test]
    fn specification_languages_are_exempt() {
        for lang in [Lang::Tlaplus, Lang::Quint, Lang::Alloy] {
            assert!(severities(lang, 400).is_empty(), "{lang:?}");
        }
    }

    #[test]
    fn off_through_standard_then_info_at_strict() {
        for strictness in [Strictness::Minimal, Strictness::Basic, Strictness::Standard] {
            assert_eq!(preset(strictness).level, Level::Off, "{strictness:?}");
        }
        assert_eq!(preset(Strictness::Strict).level, Level::At(Severity::Info));
    }

    #[test]
    fn cut_points_must_ascend() {
        let mut options = preset(Strictness::Strict).options;
        options.insert("minor_at".to_owned(), toml::Value::Integer(500));
        assert!(build(options, &Settings::default()).is_err());
    }
}
