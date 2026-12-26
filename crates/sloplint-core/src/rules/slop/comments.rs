use crate::facts::{BodyComment, FileFacts};
use crate::suppress;

pub(super) fn groups<'a, 's>(
    facts: &'a FileFacts<'s>,
) -> impl DoubleEndedIterator<Item = &'a [BodyComment<'s>]> {
    facts.body_comments.chunk_by(|left, right| {
        let end = left.pos.byte as usize + left.text.len();
        left.function == right.function
            && facts.source[end..right.pos.byte as usize].trim().is_empty()
            && !is_directive(left.text)
            && !is_directive(right.text)
    })
}

pub(in crate::rules) fn lines(raw: &str) -> impl Iterator<Item = &str> {
    let raw = raw.trim();
    let blocks = [
        ("/*", "*/"),
        ("(*", "*)"),
        ("/-", "-/"),
        ("<#", "#>"),
        ("#|", "|#"),
        ("##[", "]##"),
        ("#[", "]#"),
        ("=begin", "=end"),
    ];
    let block = blocks
        .iter()
        .find_map(|&(open, close)| raw.strip_prefix(open)?.strip_suffix(close));
    let body = block.unwrap_or_else(|| line_body(raw));
    body.lines().filter_map(move |line| {
        let mut text = line.trim();
        if block.is_some()
            && let Some(rest) = text.strip_prefix('*')
            && (rest.is_empty() || rest.starts_with(char::is_whitespace))
        {
            text = rest.trim_start();
        }
        (!text.is_empty()).then_some(text)
    })
}

fn line_body(raw: &str) -> &str {
    let Some(open) = ["//", "--", "\\*", "#", ";"]
        .into_iter()
        .find(|open| raw.starts_with(open))
    else {
        return raw;
    };
    let rest = &raw[open.len()..];
    let mark = char::from(open.as_bytes()[0]);
    let payload = rest.trim_start_matches(mark);
    if payload.is_empty() {
        return if raw.len() >= 4 { raw } else { payload };
    }
    if rest.starts_with(mark) && rest.ends_with(mark) {
        return raw;
    }
    if payload.starts_with(char::is_whitespace) && rest.len() - payload.len() <= 2 {
        payload
    } else {
        rest
    }
}

pub(super) fn is_directive(raw: &str) -> bool {
    raw.starts_with("#!")
        || raw.contains(suppress::MARKER)
        || region(raw)
        || eslint_comment(raw)
        || lines(raw).any(directive_line)
}

fn region(text: &str) -> bool {
    let Some(rest) = text.strip_prefix('#').or_else(|| text.strip_prefix("//")) else {
        return false;
    };
    let name = rest.split(char::is_whitespace).next().unwrap_or_default();
    name.eq_ignore_ascii_case("region") || name.eq_ignore_ascii_case("endregion")
}

fn line_location(argument: &str) -> bool {
    let number = |value: &str| !value.is_empty() && value.bytes().all(|byte| byte.is_ascii_digit());
    let location = argument
        .split_once('"')
        .map_or(argument, |(line, _)| line.trim_end());
    matches!(location, "default" | "hidden")
        || number(location)
        || argument
            .rsplit_once(':')
            .is_some_and(|(_, line)| number(line))
}

fn editor_modeline(rest: &str) -> bool {
    let Some(options) = rest.strip_prefix(':') else {
        return false;
    };
    let options = options.trim();
    options.starts_with("set ")
        || options.starts_with("se ")
        || options.contains('=')
        || options.ends_with(':')
}

pub(in crate::rules) fn directive_line(text: &str) -> bool {
    directive_line_mode(text, true)
}

pub(in crate::rules) fn reason_directive(text: &str) -> bool {
    directive_line_mode(text, false)
}

fn directive_line_mode(text: &str, allow_eslint_config: bool) -> bool {
    if region(text) {
        return true;
    }
    let text = text.strip_prefix('#').unwrap_or(text).trim_start();
    let (name, rest) = text.split_at(text.find([':', '=', '(', ' ', '\t']).unwrap_or(text.len()));
    match name {
        "@flow"
        | "@noflow"
        | "@jsx"
        | "@jsxFrag"
        | "@jsxRuntime"
        | "@jsxImportSource"
        | "@ts-check"
        | "@ts-nocheck"
        | "@ts-ignore"
        | "@ts-expect-error"
        | "prettier-ignore"
        | "prettier-ignore-start"
        | "prettier-ignore-end"
        | "biome-ignore"
        | "biome-ignore-all"
        | "eslint-env"
        | "eslint-disable"
        | "eslint-enable"
        | "eslint-disable-line"
        | "eslint-disable-next-line"
        | "nolint"
        | "NOLINT"
        | "NOLINTNEXTLINE"
        | "NOLINTBEGIN"
        | "NOLINTEND"
        | "noqa"
        | "NOQA"
        | "noinspection"
        | "nosec" => true,
        "eslint" => {
            if allow_eslint_config {
                eslint_config(rest)
            } else {
                rest.trim().is_empty()
            }
        }
        "vi" | "vim" | "ex" | "Vim" => editor_modeline(rest),
        "-*-" => rest.contains("-*-"),
        "line" => line_location(rest.trim_start()),
        "sourceMappingURL" | "sourceURL" | "@sourceMappingURL" | "@sourceURL" | "language" => {
            rest.starts_with('=')
        }
        "coding" | "encoding" => rest.starts_with([':', '=']),
        "go"
        | "tslint"
        | "type"
        | "mypy"
        | "pyright"
        | "pylint"
        | "ruff"
        | "isort"
        | "fmt"
        | "rustfmt"
        | "formatter"
        | "@formatter"
        | "format"
        | "ignore"
        | "ignore_for_file"
        | "swiftlint"
        | "swiftformat"
        | "swift-tools-version"
        | "rubocop"
        | "frozen_string_literal"
        | "typed"
        | "build"
        | "sourcery" => rest.starts_with(':'),
        _ => tool_command(name, rest),
    }
}

fn eslint_directive_part(config: &str) -> &str {
    for (index, ch) in config.char_indices() {
        if !ch.is_whitespace() {
            continue;
        }
        let mut end = index + ch.len_utf8();
        let mut hyphens = 0;
        while config[end..].starts_with('-') {
            end += 1;
            hyphens += 1;
        }
        if hyphens >= 2 && config[end..].chars().next().is_none_or(char::is_whitespace) {
            return config[..index].trim_end();
        }
    }
    config
}

fn eslint_rule_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'/' | b'@' | b'.' | b'$' | b'+')
}

fn eslint_key(text: &str) -> Option<&str> {
    let bytes = text.as_bytes();
    let end = match *bytes.first()? {
        quote @ (b'\'' | b'"') => {
            let end = eslint_quoted_end(bytes, quote)?;
            (end > 2).then_some(end)?
        }
        _ => {
            let stop = |ch: char| ch.is_whitespace() || ch == ':';
            let end = text.find(stop)?;
            let rule = &text[..end];
            if rule.is_empty() || !rule.bytes().all(eslint_rule_byte) {
                return None;
            }
            end
        }
    };
    text[end..].trim_start().strip_prefix(':')
}

fn eslint_numeric(token: &str) -> bool {
    let radix = token
        .strip_prefix("0x")
        .or_else(|| token.strip_prefix("0X"))
        .map(|digits| (16, digits))
        .or_else(|| {
            token
                .strip_prefix("0b")
                .or_else(|| token.strip_prefix("0B"))
                .map(|digits| (2, digits))
        })
        .or_else(|| {
            token
                .strip_prefix("0o")
                .or_else(|| token.strip_prefix("0O"))
                .map(|digits| (8, digits))
        });
    if let Some((base, digits)) = radix {
        return !digits.starts_with(['+', '-'])
            && u8::from_str_radix(digits, base).is_ok_and(|value| value <= 2);
    }
    token.bytes().any(|byte| byte.is_ascii_digit())
        && token
            .parse::<f64>()
            .is_ok_and(|value| [0.0, 1.0, 2.0].contains(&value))
}

fn eslint_word_severity(token: &str) -> bool {
    token.eq_ignore_ascii_case("off")
        || token.eq_ignore_ascii_case("warn")
        || token.eq_ignore_ascii_case("error")
}

fn eslint_boundary(rest: &str) -> bool {
    if rest.is_empty() || rest.starts_with(',') {
        return true;
    }
    rest.starts_with(char::is_whitespace)
}

fn eslint_quoted_end(bytes: &[u8], quote: u8) -> Option<usize> {
    let mut index = 1;
    while index < bytes.len() {
        match bytes[index] {
            b'\\' => index += 1,
            byte if byte == quote => return Some(index + 1),
            _ => {}
        }
        index += 1;
    }
    None
}

fn eslint_balanced_end(bytes: &[u8]) -> Option<usize> {
    let mut stack = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            quote @ (b'\'' | b'"') => {
                index += eslint_quoted_end(&bytes[index..], quote)?;
                continue;
            }
            b'[' => stack.push(b']'),
            b'{' => stack.push(b'}'),
            byte @ (b']' | b'}') => {
                if stack.pop() != Some(byte) {
                    return None;
                }
                if stack.is_empty() {
                    return Some(index + 1);
                }
            }
            _ => {}
        }
        index += 1;
    }
    None
}

fn eslint_scalar_value(value: &str) -> Option<(usize, bool)> {
    let bytes = value.as_bytes();
    match *bytes.first()? {
        quote @ (b'\'' | b'"') => {
            let end = eslint_quoted_end(bytes, quote)?;
            eslint_word_severity(&value[1..end - 1]).then_some((end, false))
        }
        _ => {
            let stop = |ch: char| ch.is_whitespace() || ch == ',';
            let end = value.find(stop).unwrap_or(value.len());
            let token = &value[..end];
            let numeric = eslint_numeric(token);
            (numeric || eslint_word_severity(token))
                .then_some((end, numeric && !token.ends_with('.')))
        }
    }
}

fn eslint_array_end(value: &str) -> Option<usize> {
    let end = eslint_balanced_end(value.as_bytes())?;
    let inner = value[1..end - 1].trim_start();
    let (sev_end, _) = eslint_scalar_value(inner)?;
    eslint_boundary(&inner[sev_end..]).then_some(end)
}

fn eslint_value(value: &str) -> Option<(usize, bool)> {
    if value.starts_with('[') {
        return eslint_array_end(value).map(|end| (end, true));
    }
    eslint_scalar_value(value)
}

fn eslint_entry(text: &str) -> Option<(&str, bool)> {
    let value = eslint_key(text)?.trim_start();
    let (end, comma_optional) = eslint_value(value)?;
    let rest = &value[end..];
    eslint_boundary(rest).then_some((rest.trim_start(), comma_optional))
}

fn eslint_unwrap_object(config: &str) -> Option<&str> {
    if !config.starts_with('{') {
        return Some(config);
    }
    let end = eslint_balanced_end(config.as_bytes())?;
    (end == config.len()).then(|| config[1..end - 1].trim())
}

fn eslint_config(rest: &str) -> bool {
    if !rest.is_empty() && !rest.starts_with(char::is_whitespace) {
        return false;
    }
    let raw = eslint_directive_part(rest).trim();
    let Some(config) = eslint_unwrap_object(raw) else {
        return false;
    };
    if config.is_empty() {
        return true;
    }
    let mut remaining = config;
    while !remaining.is_empty() {
        let Some((tail, comma_optional)) = eslint_entry(remaining) else {
            return false;
        };
        if let Some(after_comma) = tail.strip_prefix(',') {
            remaining = after_comma.trim_start();
            if remaining.starts_with(',') {
                return false;
            }
        } else if comma_optional {
            remaining = tail;
        } else {
            return tail.is_empty();
        }
    }
    true
}

pub(in crate::rules) fn eslint_comment(raw: &str) -> bool {
    if !raw.trim_start().starts_with("/*") {
        return false;
    }
    let joined: Vec<&str> = lines(raw).collect();
    let Some(&first) = joined.first() else {
        return false;
    };
    let text = first.strip_prefix('#').unwrap_or(first).trim_start();
    let end = text.find([':', '=', '(', ' ', '\t']).unwrap_or(text.len());
    if &text[..end] != "eslint" {
        return false;
    }
    let combined = joined.join(" ");
    let body = combined.strip_prefix('#').unwrap_or(&combined).trim_start();
    eslint_config(&body["eslint".len()..])
}

fn tool_command(name: &str, rest: &str) -> bool {
    let argument = rest.trim_start();
    match name {
        "istanbul" | "c8" | "v8" => argument.starts_with("ignore "),
        "clang-format" => matches!(argument.split(':').next(), Some("on" | "off")),
        "dart" => argument.starts_with("format "),
        "requires" | "Requires" => argument.starts_with('-'),
        "+build" | "<reference" | "<amd-module" | "<amd-dependency" | "shellcheck" | "pragma" => {
            rest.starts_with(char::is_whitespace)
        }
        _ => false,
    }
}

fn starts_with_any(text: &str, prefixes: &[&str]) -> bool {
    prefixes.iter().any(|prefix| {
        let Some((head, rest)) = text.split_at_checked(prefix.len()) else {
            return false;
        };
        head.eq_ignore_ascii_case(prefix)
            && (!prefix.ends_with(char::is_alphanumeric)
                || !rest.starts_with(char::is_alphanumeric))
    })
}

pub(super) fn protected(text: &str) -> bool {
    let payload = text.trim_start_matches(|c: char| !c.is_alphanumeric());
    text.contains('©')
        || text
            .split_once("-*-")
            .is_some_and(|(_, rest)| rest.contains("-*-"))
        || text.contains("```")
        || text.starts_with(">>>")
        || directive_line(text)
        || protected_prefix(payload)
        || protected_content(payload)
}

pub(super) fn protected_prefix(payload: &str) -> bool {
    starts_with_any(
        payload,
        &[
            "generated ",
            "automatically generated",
            "auto-generated",
            "autogenerated",
            "code generated",
            "do not edit",
            "do not modify",
            "all rights reserved",
            "permission is hereby granted",
            "written by ",
            "created by ",
            "maintained by ",
            "based on ",
            "derived from ",
            "adapted from ",
            "portions of ",
            "notice:",
            "why:",
            "note:",
            "warning:",
            "caution:",
            "constraint:",
            "constraints:",
            "important:",
            "rationale:",
            "e.g.",
            "usage:",
            "see also",
            "see:",
            "pre:",
            "post:",
            "throws ",
            "raises:",
            "panics:",
            "errors:",
            "side effects:",
        ],
    )
}

fn protected_content(mut text: &str) -> bool {
    const MARKERS: &[&str] = &[
        "copyright",
        "copyleft",
        "spdx",
        "license",
        "licence",
        "licensed",
        "licensing",
        "author",
        "authors",
        "attribution",
        "contributors",
        "warranty",
        "redistribution",
        "safety",
        "example",
        "examples",
        "invariant",
        "precondition",
        "postcondition",
        "caveat",
        "workaround",
        "because",
        "since",
        "unless",
        "otherwise",
        "must",
        "cannot",
        "requires",
        "required",
        "depends",
        "prevents",
        "avoids",
        "ensures",
        "guarantees",
        "without",
        "instead",
        "never",
    ];
    const PHRASES: &[&str] = &[
        "to avoid",
        "to prevent",
        "so that",
        "in order to",
        "only if",
    ];
    let separator = |c: char| !c.is_alphanumeric();
    while !text.is_empty() {
        let (word, rest) = text.split_at(text.find(separator).unwrap_or(text.len()));
        if MARKERS
            .iter()
            .any(|marker| word.eq_ignore_ascii_case(marker))
            || starts_with_any(text, PHRASES)
        {
            return true;
        }
        text = rest.trim_start_matches(separator);
    }
    false
}

pub(super) fn decoration(text: &str) -> bool {
    let Some(mark) = text.chars().next() else {
        return false;
    };
    if !"-=*_~#/;─━═—–•".contains(mark) {
        return false;
    }
    let rest = text.trim_start_matches(mark);
    let leading = (text.len() - rest.len()) / mark.len_utf8();
    if rest.is_empty() {
        return leading >= 4;
    }
    let caption = rest.trim_end_matches(mark);
    leading >= 3
        && rest.len() - caption.len() >= 3 * mark.len_utf8()
        && caption.contains(char::is_alphanumeric)
        && !caption.contains(['|', '<', '>'])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eslint_configuration_is_distinct_from_eslint_prose() {
        assert!(directive_line("eslint"));
        assert!(directive_line("eslint -- documented"));
        assert!(directive_line("eslint {}"));
        assert!(directive_line("eslint { \"no-console\": 0 }"));
        assert!(directive_line("eslint no-console: \"off\""));
        assert!(directive_line("eslint no-console : \"off\""));
        assert!(directive_line("eslint no-console: [\"WARN\"]"));
        assert!(directive_line(
            "eslint no-console: \"OFF\", no-alert: ERROR"
        ));
        assert!(directive_line("eslint v2: off"));
        assert!(directive_line("eslint no-console: 0.0"));
        assert!(directive_line("eslint no-console: 0e0 no-alert: -0"));
        assert!(directive_line("eslint no-console: 0x2, no-alert: 0b10"));
        assert!(directive_line("eslint local/no.foo: \"off\""));
        assert!(directive_line("eslint \"local/my rule\": \"off\""));
        assert!(directive_line("eslint no-console: 0 no-alert: 0"));
        assert!(directive_line("eslint a: [2] b: 0"));
        assert!(directive_line(
            "eslint no-console: \"off\", no-alert: [\"warn\", \"always\"]"
        ));
        assert!(directive_line(
            "eslint no-console: \"off\" -- settings are documented"
        ));
        assert!(directive_line("eslint \"no-console\": \"off\""));
        assert!(directive_line(
            "eslint @typescript-eslint/no-explicit-any: \"off\""
        ));
        assert!(eslint_comment("/* eslint\n   no-console: \"off\" */"));
        assert!(eslint_comment("/* eslint no-console:\n   \"off\" */"));
        assert!(eslint_comment("/* eslint { \"a\": 0,\n   \"b\": 2 } */"));
        assert!(!eslint_comment("// eslint no-console: \"off\""));
        assert!(reason_directive("eslint"));
        assert!(!reason_directive("eslint v9.0: error -- host global"));
        assert!(!reason_directive(
            "eslint \"window is not defined\": error -- the browser injects this global"
        ));
        assert!(!directive_line("eslint crashes"));
        assert!(!directive_line("eslint cannot see the host globals"));
        assert!(!directive_line("eslint v8"));
        assert!(!directive_line("eslint no-console: -0x0"));
        assert!(!directive_line("eslint no-console: [2}"));
        assert!(!directive_line(
            "eslint expected: \"off\" actual: \"error\" -- host global"
        ));
        assert!(!directive_line(
            "eslint crashes -- generated bindings confuse its parser"
        ));
        assert!(!directive_line(
            "eslint \"no-console\": the CLI owns console output"
        ));
        assert!(!directive_line("eslint: cannot see the host globals"));
        assert!(!eslint_comment(
            "/* eslint\n   crashes on generated bindings */"
        ));
    }
}
