use std::sync::LazyLock;

use regex::Regex;
use sloplint_core::facts::Pos;
use tree_sitter::Node;

use crate::hooks::{
    Cx, FileSetKind, child_by_field, first_named_child_matching, first_of_kind, pos_of, text,
};

use super::calls::{ps_arg_value, static_word};

/// Wall-clock sleeps: the Start-Sleep cmdlet and its builtin sleep alias (PowerShell is case-insensitive).
pub(crate) fn ps_blocking_sleep(cx: &Cx<'_, '_>, n: Node<'_>) -> Option<Pos> {
    if n.kind() != "command" {
        return None;
    }
    let name = first_named_child_matching(n, &["command_name", "command_name_expr"])?;
    let callee = text(cx, name);
    if !sleep_name(callee) || zero_sleep_delay(cx, n) {
        return None;
    }
    (!sleep_shadowed(cx, callee)).then(|| pos_of(n))
}

fn sleep_name(name: &str) -> bool {
    name.eq_ignore_ascii_case("Start-Sleep") || name.eq_ignore_ascii_case("sleep")
}

fn sleep_bindings<'s>(cx: &Cx<'_, 's>) -> Vec<&'s str> {
    let mut bindings = Vec::new();
    let mut stack = Vec::from_iter(cx.root());
    while let Some(node) = stack.pop() {
        if node.kind() == "function_name" {
            let name = text(cx, node).rsplit(':').next().unwrap_or_default();
            if sleep_name(name) {
                bindings.push(name);
            }
        } else if node.kind() == "command"
            && let Some(cmd) = child_by_field(node, "command_name")
            && ["Set-Alias", "New-Alias", "Remove-Alias", "sal", "nal"]
                .iter()
                .any(|name| name.eq_ignore_ascii_case(text(cx, cmd)))
        {
            bindings.push(text(cx, node));
        }
        let mut cursor = node.walk();
        stack.extend(node.named_children(&mut cursor));
    }
    bindings
}

enum AliasChange<'s> {
    Remove,
    Set(&'s str),
    Unknown,
}

fn sleep_shadowed(cx: &Cx<'_, '_>, callee: &str) -> bool {
    let bindings = cx.file_names(FileSetKind::SleepFunctions, || sleep_bindings(cx));
    let mut cmdlet = false;
    let mut short = None;
    for &binding in bindings.iter().rev() {
        if sleep_name(binding) {
            if binding.eq_ignore_ascii_case("Start-Sleep") || binding.eq_ignore_ascii_case(callee) {
                return true;
            }
            continue;
        }
        let Some((name, change)) = sleep_alias_binding(cx, binding) else {
            continue;
        };
        let is_short = name.eq_ignore_ascii_case("sleep");
        let shadowed = match change {
            AliasChange::Remove => is_short,
            AliasChange::Set(word) if is_short && word.eq_ignore_ascii_case("Start-Sleep") => {
                short = None;
                continue;
            }
            AliasChange::Set(word) => !sleep_name(word.rsplit('\\').next().unwrap_or(word)),
            AliasChange::Unknown => false,
        };
        if is_short {
            short = Some(shadowed);
        } else {
            cmdlet = shadowed;
        }
    }
    if callee.eq_ignore_ascii_case("sleep") {
        short.unwrap_or(cmdlet)
    } else {
        cmdlet
    }
}

fn sleep_alias_binding<'s>(cx: &Cx<'_, 's>, binding: &str) -> Option<(&'s str, AliasChange<'s>)> {
    let start = cx.src.substr_range(binding)?.start;
    let statement = cx.levels.iter().rev().find_map(|level| {
        let (_, prior) = level.split_last()?;
        let index = prior.binary_search_by_key(&start, Node::start_byte).ok()?;
        prior.get(index).copied()
    })?;
    let chain = first_of_kind(statement, &["pipeline_chain"])?;
    let command = first_of_kind(chain, &["command"])?;
    let cmd = text(cx, child_by_field(command, "command_name")?);
    let list = child_by_field(command, "command_elements")?;
    let mut cursor = list.walk();
    let mut args = list
        .named_children(&mut cursor)
        .filter(|n| !matches!(n.kind(), "comment" | "command_argument_sep" | "redirection"));
    let mut name = None;
    let mut value = None;
    let mut positional = [None; 2];
    let mut slots = positional.iter_mut();
    while let Some(arg) = args.next() {
        if arg.kind() != "command_parameter" {
            *slots.next()? = Some(arg);
            continue;
        }
        let param = text(cx, arg);
        let attached = cx.src.as_bytes().get(arg.end_byte()) == Some(&b':');
        if param.eq_ignore_ascii_case("-wi")
            || (param.len() > 2 && parameter_prefix(param, &["-WhatIf"]))
        {
            if !attached || !text(cx, args.next()?).eq_ignore_ascii_case("$false") {
                return None;
            }
            continue;
        }
        if parameter_prefix(param, &["-Name"]) {
            name = Some(args.next()?);
        } else if param.len() > 2 && parameter_prefix(param, &["-Value"]) {
            value = Some(args.next()?);
        } else if !parameter_prefix(
            param,
            &[
                "-Force",
                "-PassThru",
                "-Verbose",
                "-vb",
                "-Debug",
                "-db",
                "-Confirm",
                "-cf",
            ],
        ) || attached
        {
            args.next()?;
        }
    }
    let mut positional = positional.into_iter().flatten();
    let name = static_word(cx, name.or_else(|| positional.next())?)?;
    if !sleep_name(name) {
        return None;
    }
    let change = if cmd.eq_ignore_ascii_case("Remove-Alias") {
        AliasChange::Remove
    } else {
        value
            .or_else(|| positional.next())
            .and_then(|arg| static_word(cx, arg))
            .map_or(AliasChange::Unknown, AliasChange::Set)
    };
    Some((name, change))
}

fn parameter_prefix(name: &str, parameters: &[&str]) -> bool {
    name.len() > 1
        && parameters.iter().any(|param| {
            param
                .get(..name.len())
                .is_some_and(|prefix| prefix.eq_ignore_ascii_case(name))
        })
}

fn zero_sleep_number(word: &str) -> bool {
    if let Ok(number) = word.parse::<f64>() {
        return number == 0.0;
    }
    static ZERO: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?ix) ^ [+-]? (?:
                0x0+ (?:u?[ysl]|[un])?
              | (?:0b0+|(?:0+(?:\.0*)?|\.0+)(?:e[+-]?[0-9]+)?) (?:u?[ysl]|[und])?
            ) (?:[kmgtp]b)? $",
        )
        .expect("zero PowerShell number")
    });
    ZERO.is_match(word)
}

fn zero_time_span(cx: &Cx<'_, '_>, value: Node<'_>) -> bool {
    if value.kind() == "member_access" {
        let member = text(cx, value);
        return member.eq_ignore_ascii_case("[TimeSpan]::Zero")
            || member.eq_ignore_ascii_case("[System.TimeSpan]::Zero");
    }
    static ZERO: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^-?(?:0+|(?:0+[.:])?0{1,2}:0{1,2}(?::0{1,2}(?:\.0{1,7})?)?)$")
            .expect("zero TimeSpan literal")
    });
    static_word(cx, value).is_some_and(|word| ZERO.is_match(word.trim()))
}

fn zero_sleep_delay(cx: &Cx<'_, '_>, command: Node<'_>) -> bool {
    let Some(elements) = first_of_kind(command, &["command_elements"]) else {
        return false;
    };
    let mut cursor = elements.walk();
    let mut parameter = None;
    let mut found = false;
    for arg in elements.named_children(&mut cursor) {
        match arg.kind() {
            "comment" | "command_argument_sep" | "redirection" => continue,
            "command_parameter" => {
                let name = text(cx, arg);
                let switch = !name.eq_ignore_ascii_case("-d")
                    && parameter_prefix(name, &["-Verbose", "-vb", "-Debug", "-db"]);
                let attached = cx.src.as_bytes().get(arg.end_byte()) == Some(&b':');
                parameter = (!switch || attached).then_some(name);
                continue;
            }
            _ => {}
        }
        let name = parameter.take();
        let time_span = name.is_none_or(|p| parameter_prefix(p, &["-Duration", "-ts"]));
        let numeric =
            name.is_none_or(|p| parameter_prefix(p, &["-Seconds", "-Milliseconds", "-ms"]));
        if !time_span && !numeric {
            continue;
        }
        let value = ps_arg_value(arg);
        let number = if numeric && value.kind() == "string_literal" {
            static_word(cx, value).map(str::trim)
        } else {
            Some(text(cx, value))
        };
        if !(number.is_some_and(zero_sleep_number) || time_span && zero_time_span(cx, value)) {
            return false;
        }
        found = true;
    }
    found
}
