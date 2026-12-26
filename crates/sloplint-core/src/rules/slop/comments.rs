mod eslint;

pub(in crate::rules) use eslint::{eslint_comment, is_eslint_block_opener, starts_with_eslint};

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
    let allow_eslint = is_eslint_block_opener(raw);
    raw.starts_with("#!")
        || raw.contains(suppress::MARKER)
        || region(raw)
        || eslint_comment(raw)
        || lines(raw).any(|line| directive_line_mode(line, allow_eslint))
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
    if name == "eslint" {
        return if allow_eslint_config {
            eslint::config(rest)
        } else {
            eslint::reason_is_directive(rest)
        };
    }
    named_directive(name, rest)
}

fn named_directive(name: &str, rest: &str) -> bool {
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
        | "biome-ignore-start"
        | "biome-ignore-end"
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

/// Three letters in a row, or any letter outside ASCII. A template slot such as `<explanation>` is not a word.
pub(in crate::rules) fn worded(text: &str) -> bool {
    text.split_whitespace()
        .filter(|token| !(token.starts_with('<') && token.ends_with('>')))
        .any(|token| {
            let mut letters = 0;
            token.chars().any(|c| {
                letters = if c.is_alphabetic() { letters + 1 } else { 0 };
                letters == 3 || (c.is_alphabetic() && !c.is_ascii())
            })
        })
}

pub(in crate::rules) fn reason_prose(text: &str) -> bool {
    let text = text.trim();
    worded(text) && !text.starts_with("!/") && !text.starts_with("! /") && !waiver_marker(text)
}

fn waiver_marker(text: &str) -> bool {
    text.match_indices(suppress::MARKER).any(|(start, _)| {
        if start > 0 && is_ident(text.as_bytes()[start - 1]) {
            return false;
        }
        let tail = &text[start..];
        if tail.starts_with("sloplint-allow-file") {
            return true;
        }
        tail.as_bytes()[suppress::MARKER.len()..]
            .first()
            .is_none_or(|&byte| !is_ident(byte) && byte != b'-')
    })
}

fn is_ident(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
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
        assert!(directive_line("biome-ignore-start lint/style/useConst"));
        assert!(directive_line("biome-ignore-end lint/style/useConst"));
        assert!(eslint_comment("/* eslint\n   no-console: \"off\" */"));
        assert!(eslint_comment("/* eslint no-console:\n   \"off\" */"));
        assert!(eslint_comment("/* eslint { \"a\": 0,\n   \"b\": 2 } */"));
        assert!(!eslint_comment("// eslint no-console: \"off\""));
        assert!(!eslint_comment("/** eslint no-console: \"off\" */"));
        assert!(!eslint_comment(
            "/** eslint v9.0: error -- the browser injects this global */"
        ));
        assert!(is_eslint_block_opener("/* eslint no-console: \"off\" */"));
        assert!(!is_eslint_block_opener("/** eslint no-console: \"off\" */"));
        assert!(!is_eslint_block_opener("/**/"));
        assert!(reason_directive("eslint"));
        assert!(reason_directive("eslint no-console: off"));
        assert!(reason_directive("eslint no-console: \"off\""));
        assert!(reason_directive("eslint { \"no-console\": 0 }"));
        assert!(reason_directive("eslint no-console: off --"));
        assert!(reason_directive("eslint no-console: off -- TS2345"));
        assert!(reason_directive("eslint no-console: off -- <explanation>"));
        assert!(reason_directive("eslint no-console: off -- @ts-ignore"));
        assert!(reason_directive(
            "eslint no-console: off -- eslint no-alert: warn"
        ));
        assert!(!reason_directive("eslint v9.0: error -- host global"));
        assert!(!reason_directive(
            "eslint \"window is not defined\": error -- the browser injects this global"
        ));
        assert!(!reason_directive(
            "eslint no-console: off -- eslint no-alert: warn -- the kiosk has no other channel"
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
