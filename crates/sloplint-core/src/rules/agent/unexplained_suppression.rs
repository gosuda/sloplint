use crate::config::Strictness;
use crate::facts::{BodyComment, FileFacts};
use crate::finding::{Confidence, Finding, Level, Severity};
use crate::lang::Lang;
use crate::role::{RolePolicy, Shift};
use crate::rules::slop::comments;
use crate::rules::{
    Build, EmptyOptions, Family, FileRule, Preset, RuleInfo, Settings, parse_options,
};

pub(crate) const INFO: RuleInfo = RuleInfo {
    id: "agent/unexplained-suppression",
    family: Family::Agent,
    summary: "comments that silence a linter or type checker without a reason",
    why: "Without a reason nobody can tell whether the silenced check is still wrong here.",
    confidence: Confidence::Low,
    roles: RolePolicy {
        entry: Shift::Keep,
        // An invalid call under test often is the reason.
        test: Shift::Lower1,
        support: Shift::Keep,
        bench: Shift::Off,
        example: Shift::Off,
    },
    preset,
    build: Build::File(build),
};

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
    Ok(Box::new(UnexplainedSuppression))
}

struct UnexplainedSuppression;

impl FileRule for UnexplainedSuppression {
    fn check(&self, facts: &FileFacts<'_>, out: &mut Vec<Finding>) {
        let adjacent =
            |left: &BodyComment<'_>, right: &BodyComment<'_>| right.pos.line == left.end_line + 1;
        for run in facts.body_comments.chunk_by(adjacent) {
            let Some((comment, name)) = unexplained(facts.lang, run) else {
                continue;
            };
            out.push(Finding::at(
                facts,
                comment.pos,
                INFO.id,
                Severity::Info,
                format!("`{name}` gives no reason"),
                "say why the check is wrong here, on the comment or in one next to it, or fix the code and remove the comment"
                    .to_owned(),
            ));
        }
    }
}

/// The first suppression of a run of adjacent comments in which no line gives a reason.
fn unexplained<'a, 's>(
    lang: Lang,
    run: &'a [BodyComment<'s>],
) -> Option<(&'a BodyComment<'s>, &'s str)> {
    let mut first = None;
    for comment in run {
        match scan_comment(lang, comment) {
            Outcome::Explained => return None,
            Outcome::Unexplained(found) => {
                first = first.or_else(|| found.map(|name| (comment, name)));
            }
        }
    }
    first
}

enum Outcome<'s> {
    Explained,
    Unexplained(Option<&'s str>),
}

fn scan_comment<'s>(lang: Lang, comment: &BodyComment<'s>) -> Outcome<'s> {
    let raw = comment.text;
    let trimmed = raw.trim_start();
    let is_block = trimmed.starts_with("/*");
    let eslint_block = comments::is_eslint_block_opener(raw);
    if (comment.pos.line == 1 && trimmed.starts_with("#!"))
        || (eslint_block && comments::eslint_comment(raw))
    {
        return Outcome::Unexplained(None);
    }
    let lines: Vec<&str> = comments::lines(raw).collect();
    let block_lines = is_block.then_some(lines.as_slice());
    let mut first = None;
    let mut pending = None;
    let mut index = 0;
    while index < lines.len() {
        let line = lines[index];
        index += 1;
        if let Some(found) = suppression(lang, line) {
            first = first.or(Some(found.name));
            pending = found.pending;
            if let Some(tail) = found.reason
                && eval_reason(lang, tail, block_lines, &mut index, reasons)
            {
                return Outcome::Explained;
            }
            continue;
        }
        let Some(unfinished) = pending else {
            let check = if eslint_block && first.is_none() {
                standalone_reasons
            } else {
                reasons
            };
            if eval_reason(lang, line, block_lines, &mut index, check) {
                return Outcome::Explained;
            }
            continue;
        };
        let Some(tail) = unfinished.split(line) else {
            continue;
        };
        pending = None;
        if eval_reason(lang, tail, block_lines, &mut index, reasons) {
            return Outcome::Explained;
        }
    }
    Outcome::Unexplained(first)
}

fn eval_reason(
    lang: Lang,
    head: &str,
    block_lines: Option<&[&str]>,
    index: &mut usize,
    check: fn(&str) -> bool,
) -> bool {
    let Some(lines) =
        block_lines.filter(|lines| comments::starts_with_eslint(head) && *index < lines.len())
    else {
        return check(head);
    };
    let mut combined = head.trim().to_owned();
    while *index < lines.len() {
        let next = lines[*index];
        if suppression(lang, next).is_some()
            || comments::starts_with_eslint(next)
            || comments::directive_line(next)
        {
            break;
        }
        combined.push(' ');
        combined.push_str(next.trim());
        *index += 1;
    }
    check(&combined)
}

struct Suppression<'s> {
    name: &'s str,
    reason: Option<&'s str>,
    pending: Option<Pending>,
}

#[derive(Clone, Copy)]
enum Pending {
    CloseParen,
    Colon,
    Separator,
}

impl Pending {
    fn split(self, line: &str) -> Option<&str> {
        match self {
            Self::CloseParen => line.split_once(')').map(|(_, reason)| reason),
            Self::Colon => line.split_once(':').map(|(_, reason)| reason),
            Self::Separator => separated(line),
        }
    }
}

#[derive(Clone, Copy)]
enum Reason {
    /// Any text after the directive.
    Text,
    /// Text after an optional parenthesized check list.
    AfterChecks,
    /// Text after the colon that ends the category.
    AfterColon,
    /// Text after a separator that ends the check list.
    AfterSeparator,
}

fn suppression(lang: Lang, line: &str) -> Option<Suppression<'_>> {
    let text = line.strip_prefix('#').unwrap_or(line).trim_start();
    let (name, rest) = text.split_at(text.find([':', '=', '(', ' ', '\t']).unwrap_or(text.len()));
    let (style, command) = match name {
        "@ts-ignore" | "@ts-expect-error" | "@ts-nocheck" => (Reason::Text, 0),
        "NOLINT" | "NOLINTNEXTLINE" | "NOLINTBEGIN" => (Reason::AfterChecks, 0),
        "biome-ignore" | "biome-ignore-all" | "biome-ignore-start" => (Reason::AfterColon, 0),
        "eslint-disable" | "eslint-disable-next-line" | "noinspection" => {
            (Reason::AfterSeparator, 0)
        }
        "nolint" | "noqa" | "NOQA" | "nosec" if bare(rest) => (Reason::AfterSeparator, 0),
        _ => (Reason::AfterSeparator, keyed(lang, name, rest)?),
    };
    let (reason, pending) = match style {
        Reason::Text => (Some(rest), None),
        Reason::AfterChecks => match after_checks(rest) {
            Some(reason) => (Some(reason), None),
            None => (None, Some(Pending::CloseParen)),
        },
        Reason::AfterColon => match rest.split_once(':') {
            Some((_, reason)) => (Some(reason), None),
            None => (None, Some(Pending::Colon)),
        },
        Reason::AfterSeparator => match separated(rest) {
            Some(reason) => (Some(reason), None),
            None => (None, Some(Pending::Separator)),
        },
    };
    Some(Suppression {
        name: &text[..name.len() + command],
        reason,
        pending,
    })
}

/// A bare tool name is a directive only when a check list, a separator or nothing follows it.
fn bare(rest: &str) -> bool {
    let Some(first) = rest.split_whitespace().next() else {
        return true;
    };
    rest.starts_with(':') || separator(first) || first.contains(|c: char| c.is_ascii_digit())
}

/// Length in `rest` of the command that makes the tool comment `name` a suppression.
fn keyed(lang: Lang, name: &str, rest: &str) -> Option<usize> {
    let commands: &[&str] = match name {
        "type" if lang == Lang::Python => &["ignore"],
        "ignore" | "ignore_for_file" if lang == Lang::Dart => {
            return rest.starts_with(':').then_some(1);
        }
        "mypy" => return mypy_keyed(rest),
        "pyright" => &["ignore"],
        "pylint" => &["disable", "disable-next", "skip-file"],
        "ruff" | "flake8" => &["noqa"],
        "rubocop" => &["disable", "todo"],
        "shellcheck" => return shellcheck_keyed(rest),
        "swiftlint" => &["disable"],
        _ => return None,
    };
    let command = rest.strip_prefix(':')?.trim_start();
    let end = command
        .find(|c: char| !c.is_ascii_alphanumeric() && c != '-')
        .unwrap_or(command.len());
    commands
        .contains(&&command[..end])
        .then_some(rest.len() - command.len() + end)
}

fn mypy_keyed(rest: &str) -> Option<usize> {
    let command = rest.strip_prefix(':')?.trim_start();
    let base = rest.len() - command.len();
    for (start, field) in comma_fields(command) {
        let end = field
            .find(|c: char| !c.is_ascii_alphanumeric() && c != '-')
            .unwrap_or(field.len());
        let key = &field[..end];
        if key == "disable-error-code" || key == "ignore-errors" && !disabled_bool(&field[end..]) {
            return Some(base + start + end);
        }
    }
    None
}

fn comma_fields(text: &str) -> Vec<(usize, &str)> {
    let mut fields = Vec::new();
    let mut start = 0;
    let mut quote = None;
    for (index, c) in text.char_indices() {
        if let Some(mark) = quote {
            if c == mark {
                quote = None;
            }
        } else if matches!(c, '"' | '\'') {
            quote = Some(c);
        } else if c == ',' {
            push_field(&mut fields, text, start, index);
            start = index + 1;
        }
    }
    push_field(&mut fields, text, start, text.len());
    fields
}

fn push_field<'a>(fields: &mut Vec<(usize, &'a str)>, text: &'a str, start: usize, end: usize) {
    let raw = &text[start..end];
    let field = raw.trim();
    if !field.is_empty() {
        fields.push((start + raw.len() - raw.trim_start().len(), field));
    }
}

fn disabled_bool(tail: &str) -> bool {
    let Some(value) = tail.trim_start().strip_prefix('=') else {
        return false;
    };
    let value = value.split_whitespace().next().unwrap_or_default();
    matches!(
        value.to_ascii_lowercase().as_str(),
        "0" | "false" | "no" | "off"
    )
}

fn shellcheck_keyed(rest: &str) -> Option<usize> {
    let command = rest.strip_prefix(' ')?.trim_start();
    let base = rest.len() - command.len();
    for (start, end) in shell_token_spans(command) {
        let token = &command[start..end];
        let Some(key_end) = token.find('=') else {
            break;
        };
        if &token[..key_end] == "disable" {
            return Some(base + start + key_end);
        }
    }
    None
}

fn shell_token_spans(text: &str) -> Vec<(usize, usize)> {
    let bytes = text.as_bytes();
    let mut spans = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        while index < bytes.len() && bytes[index].is_ascii_whitespace() {
            index += 1;
        }
        if index == bytes.len() || bytes[index] == b'#' {
            break;
        }
        let start = index;
        let mut quote = None;
        while index < bytes.len() {
            let byte = bytes[index];
            if let Some(mark) = quote {
                if byte == mark {
                    quote = None;
                }
            } else if byte.is_ascii_whitespace() {
                break;
            } else if byte == b'\\' && quote != Some(b'\'') {
                let escaped = text[index + 1..].chars().next().map_or(0, char::len_utf8);
                index += 1 + escaped;
                continue;
            } else if matches!(byte, b'\'' | b'"') {
                quote = Some(byte);
            }
            index += 1;
        }
        spans.push((start, index));
    }
    spans
}

fn after_checks(rest: &str) -> Option<&str> {
    let Some(list) = rest.strip_prefix('(') else {
        return Some(rest);
    };
    list.split_once(')').map(|(_, reason)| reason)
}

fn separator(token: &str) -> bool {
    matches!(token, "//" | "#" | "-" | "–" | "—")
        || (token.len() >= 2 && token.bytes().all(|byte| byte == b'-'))
}

/// The text after the first separator that stands alone or opens a token.
fn separated(rest: &str) -> Option<&str> {
    let mut offset = 0;
    for token in rest.split_whitespace() {
        let start = offset + rest[offset..].find(token)?;
        offset = start + token.len();
        if separator(token) {
            return Some(&rest[offset..]);
        }
        let opener = ["--", "//", "#"]
            .into_iter()
            .find(|opener| token.starts_with(opener));
        if let Some(opener) = opener {
            return Some(&rest[start + opener.len()..]);
        }
    }
    None
}

/// A second directive after the separator is not a reason.
fn reasons(text: &str) -> bool {
    reasons_with(text, comments::reason_directive)
}

fn standalone_reasons(text: &str) -> bool {
    reasons_with(text, comments::directive_line)
}

fn reasons_with(text: &str, is_directive: fn(&str) -> bool) -> bool {
    let text = text.trim();
    comments::reason_prose(text) && !is_directive(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::slop::comments::worded;

    fn reason(lang: Lang, line: &str) -> Option<bool> {
        suppression(lang, line).map(|found| found.reason.is_some_and(reasons))
    }

    fn name(lang: Lang, line: &str) -> Option<&str> {
        suppression(lang, line).map(|found| found.name)
    }

    #[test]
    fn the_name_includes_the_command_of_a_tool_comment() {
        assert_eq!(
            name(Lang::Python, "type: ignore[arg-type]"),
            Some("type: ignore")
        );
        assert_eq!(
            name(Lang::Swift, "swiftlint:disable:next force_cast"),
            Some("swiftlint:disable")
        );
        assert_eq!(
            name(Lang::Bash, "shellcheck disable=SC2086"),
            Some("shellcheck disable")
        );
        assert_eq!(name(Lang::Dart, "ignore: avoid_print"), Some("ignore:"));
        assert_eq!(name(Lang::Go, "nolint:errcheck"), Some("nolint"));
        assert_eq!(
            name(Lang::Cpp, "NOLINTNEXTLINE(bugprone-branch-clone)"),
            Some("NOLINTNEXTLINE")
        );
        assert_eq!(name(Lang::Go, "#nosec G404"), Some("nosec"));
    }

    #[test]
    fn a_directive_without_text_has_no_reason() {
        for line in [
            "@ts-ignore",
            "@ts-expect-error",
            "@ts-expect-error TS2345",
            "eslint-disable",
            "eslint-disable-next-line no-console, no-alert",
            "eslint-disable-next-line @typescript-eslint/no-explicit-any",
            "eslint-disable-next-line no-console -- eslint no-console: off",
            "eslint-disable-next-line no-console -- eslint no-console: \"off\"",
            "eslint-disable-next-line no-console -- eslint { \"no-console\": 0 }",
            "eslint-disable-next-line no-console -- eslint no-console: off -- TS2345",
            "eslint-disable-next-line no-console -- eslint no-console: off -- @ts-ignore",
            "eslint-disable-next-line no-console -- eslint no-console: off -- eslint no-alert: warn",
            "biome-ignore lint/suspicious/noExplicitAny: <explanation>",
            "biome-ignore lint/suspicious/noExplicitAny",
            "noinspection unchecked",
            "nolint:errcheck",
            "nolint",
            "noqa: E501",
            "nosec G404",
            "NOLINT",
            "NOLINTNEXTLINE(google-explicit-constructor)",
            "rubocop:disable Metrics/MethodLength",
            "swiftlint:disable:next force_cast",
            "pylint: disable=broad-except",
            "mypy: ignore-errors",
            "mypy: ignore-errors=True",
            "mypy: strict-equality, ignore-errors",
            "mypy: enable-error-code=\"type-arg, valid-type\", ignore-errors",
            "shellcheck disable=SC2086",
            "shellcheck shell=bash disable=SC2086",
            "shellcheck source='my file' disable=SC2086",
            "shellcheck source-path=\"my dir\" disable=SC2086",
            "shellcheck source=caf\\é disable=SC2086",
        ] {
            assert_eq!(reason(Lang::TypeScript, line), Some(false), "{line}");
        }
        assert_eq!(reason(Lang::Python, "type: ignore[arg-type]"), Some(false));
        assert_eq!(
            reason(Lang::Python, "type: ignore # noqa: E501"),
            Some(false)
        );
        assert_eq!(
            reason(Lang::Python, "type: ignore # the stub is wrong"),
            Some(true)
        );
        assert_eq!(reason(Lang::Dart, "ignore: avoid_print"), Some(false));
    }

    #[test]
    fn text_in_the_place_the_tool_allows_is_a_reason() {
        for line in [
            "@ts-ignore the plugin ships no types",
            "@ts-expect-error -- testing invalid input",
            "@ts-expect-error: testing invalid input",
            "eslint-disable-next-line no-console -- the CLI prints its result",
            "eslint-disable-next-line no-console --the CLI prints its result",
            "eslint-disable-next-line no-undef -- eslint expected: \"off\" actual: \"error\"",
            "eslint-disable-next-line no-undef -- eslint v9.0: error -- host global",
            "eslint-disable-next-line no-undef -- eslint \"window is not defined\": error -- the browser injects this global",
            "biome-ignore lint/suspicious/noExplicitAny: the SDK returns any",
            "nolint:gocyclo // legacy parser, split planned",
            "nolint:gocyclo //legacy parser",
            "noqa: E402 # the path is set above",
            "nosec G404 -- not used for secrets",
            "NOLINTNEXTLINE(google-explicit-constructor): implicit by design",
            "NOLINT implicit by design",
            "rubocop:disable Metrics/MethodLength -- one table per case",
            "swiftlint:disable:next force_cast - the storyboard sets the class",
            "noinspection unchecked — 型は呼び出し側が保証する",
            "eslint-disable-next-line no-restricted-syntax -- size < limit holds here",
        ] {
            assert_eq!(reason(Lang::TypeScript, line), Some(true), "{line}");
        }
    }

    #[test]
    fn prose_and_other_directives_are_not_suppressions() {
        for line in [
            "nolint comments need a linter name",
            "noqa is honored by ruff",
            "type: ignore",
            "ignore: the first byte is a tag",
            "eslint-enable no-console",
            "biome-ignore-end lint/suspicious/noDoubleEquals: legacy",
            "prettier-ignore",
            "tslint:disable-next-line",
            "mypy: ignore-errors=False",
            "mypy: ignore-errors = false",
            "mypy: ignore-errors=0",
            "mypy: strict-equality, ignore-errors=False, warn-return-any",
            "pyright: basic",
            "shellcheck source=./lib.sh # disable=SC2086 because vendored",
            "rubocop:enable Metrics/MethodLength",
            "pylint: enable=broad-except",
            "NOLINTEND",
            "sloplint-allow slop/echo-comment",
        ] {
            assert!(suppression(Lang::TypeScript, line).is_none(), "{line}");
        }
    }

    #[test]
    fn short_codes_and_template_slots_are_not_words() {
        assert!(!worded("TS2345"));
        assert!(!worded(": <explanation>"));
        assert!(!worded("-- ok"));
        assert!(worded("fix"));
        assert!(worded("<explanation> the SDK returns any"));
        assert!(worded("型"));
    }

    fn comment(text: &'static str, line: u32) -> BodyComment<'static> {
        let lines = u32::try_from(text.lines().count()).unwrap_or(1);
        BodyComment {
            pos: crate::facts::Pos { line, byte: 0 },
            end_line: line + lines - 1,
            text,
            function: None,
            target: None,
        }
    }

    #[test]
    fn a_neighbor_line_explains_the_run() {
        let bare = [comment("// @ts-ignore", 3)];
        assert_eq!(
            unexplained(Lang::TypeScript, &bare).map(|(_, name)| name),
            Some("@ts-ignore")
        );
        let above = [
            comment("// The plugin ships no types.", 2),
            comment("// @ts-ignore", 3),
        ];
        assert!(unexplained(Lang::TypeScript, &above).is_none());
        let block = [comment(
            "/* eslint-disable-next-line no-console --\n * The CLI prints its result.\n */",
            2,
        )];
        assert!(unexplained(Lang::TypeScript, &block).is_none());
        let stacked = [
            comment("// prettier-ignore", 2),
            comment("// eslint-disable-next-line no-console", 3),
            comment("// @ts-ignore", 4),
        ];
        assert_eq!(
            unexplained(Lang::TypeScript, &stacked).map(|(found, _)| found.pos.line),
            Some(3)
        );
    }

    #[test]
    fn a_hash_bang_note_below_line_one_explains_a_suppression() {
        let run = [
            comment("#! because the generated parser rejects valid input", 2),
            comment("# type: ignore", 3),
        ];
        assert!(unexplained(Lang::Python, &run).is_none());
    }

    #[test]
    fn shebangs_and_waivers_do_not_explain_a_suppression() {
        for first in [
            "#!/usr/bin/env python",
            "#! /usr/bin/env python",
            "# sloplint-allow(agent/unexplained-suppression): legacy",
        ] {
            let run = [comment(first, 1), comment("# type: ignore", 2)];
            assert!(
                unexplained(Lang::Python, &run).is_some(),
                "{first} must not explain the suppression"
            );
        }
    }

    #[test]
    fn wrapped_check_lists_do_not_explain_themselves() {
        for raw in [
            "/* eslint-disable no-alert,\n   no-console */",
            "/*\n * eslint-disable\n *   no-alert,\n *   no-console\n */",
            "/* eslint-disable no-console --\n   eslint no-console: off */",
            "/* eslint-disable no-console --\n   eslint\n   no-console: \"off\" */",
            "/* eslint-disable no-console -- eslint\n   no-console: off */",
            "/* eslint-disable no-console --\n   eslint no-console:\n   \"off\" */",
            "/* eslint-disable no-console --\n   eslint no-console: \"off\"\n   eslint no-alert: \"off\" */",
            "/* biome-ignore\n *   lint/suspicious/noExplicitAny */",
            "/* NOLINTNEXTLINE(\n *   bugprone-branch-clone) */",
        ] {
            let run = [comment(raw, 1)];
            assert!(
                unexplained(Lang::TypeScript, &run).is_some(),
                "{raw} must still require a reason"
            );
        }
        for raw in [
            "/* eslint-disable no-alert,\n   no-console -- the kiosk has no other channel */",
            "/* eslint-disable\n   no-alert,\n   no-console --\n   debug output */",
            "/* biome-ignore\n *   lint/suspicious/noExplicitAny: the SDK returns any */",
            "/* NOLINTNEXTLINE(\n *   bugprone-branch-clone): intentional duplicate */",
        ] {
            let run = [comment(raw, 1)];
            assert!(
                unexplained(Lang::TypeScript, &run).is_none(),
                "{raw} gives a reason after the check list"
            );
        }
    }

    #[test]
    fn eslint_prose_after_a_wrapped_separator_is_a_reason() {
        let run = [comment(
            "/* eslint-disable no-alert,\n   no-console -- eslint cannot see the host globals */",
            1,
        )];
        assert!(unexplained(Lang::TypeScript, &run).is_none());
    }

    #[test]
    fn eslint_prose_starting_on_its_own_line_is_a_reason() {
        let run = [comment(
            "/* eslint-disable no-alert,\n   no-console --\n   eslint\n   cannot see the host globals */",
            1,
        )];
        assert!(unexplained(Lang::TypeScript, &run).is_none());
    }

    #[test]
    fn eslint_prose_after_a_quoted_rule_name_is_a_reason() {
        let run = [comment(
            "/* eslint-disable no-alert,\n   no-console --\n   eslint \"no-console\": the CLI owns console output */",
            1,
        )];
        assert!(unexplained(Lang::TypeScript, &run).is_none());
    }

    #[test]
    fn short_or_wrapped_eslint_prose_explains_a_neighbor() {
        for first in [
            "// eslint crashes",
            "// eslint v9.0: error -- the browser injects this global",
            "// eslint \"window is not defined\": error -- the browser injects this global",
            "/** eslint v9.0: error -- the browser injects this global */",
            "/**\n * eslint v9.0: error --\n *   the browser injects this global\n */",
            "/* eslint\n   crashes on generated bindings */",
            "/* eslint v8\n   cannot see the host globals */",
            "/* eslint crashes -- generated bindings confuse its parser */",
            "/* eslint expected: \"off\" actual: \"error\" */",
        ] {
            let run = [comment(first, 1), comment("// @ts-ignore", 5)];
            assert!(
                unexplained(Lang::TypeScript, &run).is_none(),
                "{first} explains the neighboring suppression"
            );
        }
    }

    #[test]
    fn an_eslint_configuration_does_not_explain_a_neighbor() {
        for raw in [
            "// eslint",
            "// eslint no-console: \"off\"",
            "/** eslint no-console: \"off\" */",
            "/**\n * eslint\n *   no-console: \"off\"\n */",
            "/* eslint no-console : \"off\" */",
            "/* eslint no-console: [\"WARN\"] */",
            "/* eslint v2: off */",
            "/* eslint no-console: 0.0 */",
            "/* eslint no-console: 0e0, no-alert: -0 */",
            "/* eslint { \"no-console\": 0 } */",
            "/* eslint local/no.foo: \"off\" */",
            "/* eslint \"local/my rule\": \"off\" */",
            "/* eslint no-console: 0 no-alert: 0 */",
            "/* eslint no-console: [2] no-alert: \"off\" */",
            "/* eslint no-console: \"off\" -- settings are documented */",
            "/* eslint\n   no-console: \"off\" */",
            "/* eslint no-console:\n   \"off\" */",
        ] {
            let run = [comment(raw, 1), comment("// @ts-ignore", 5)];
            assert!(
                unexplained(Lang::TypeScript, &run).is_some(),
                "{raw} is configuration, not an explanation"
            );
        }
    }

    #[test]
    fn shellcheck_notes_do_not_hide_the_next_suppression() {
        let run = [
            comment(
                "# shellcheck source=./lib.sh # disable=SC2086 because vendored",
                1,
            ),
            comment("# shellcheck disable=SC2034", 2),
        ];
        assert!(unexplained(Lang::Bash, &run).is_some());
    }

    #[test]
    fn mentioning_the_allowlist_is_a_real_explanation() {
        let run = [
            comment("# type: ignore", 1),
            comment(
                "# uses the sloplint-allowlist because the migration is staged",
                2,
            ),
        ];
        assert!(unexplained(Lang::Python, &run).is_none());
    }

    #[test]
    fn shell_tokens_preserve_utf8_boundaries_across_escapes() {
        let trailing = "source=foo\\";
        assert_eq!(shell_token_spans(trailing), vec![(0, trailing.len())]);
        let multibyte = "source=\\한글 disable=SC2086";
        let tokens: Vec<&str> = shell_token_spans(multibyte)
            .into_iter()
            .map(|(start, end)| &multibyte[start..end])
            .collect();
        assert_eq!(tokens, vec!["source=\\한글", "disable=SC2086"]);
    }
}
