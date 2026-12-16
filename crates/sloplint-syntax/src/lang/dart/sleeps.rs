//! `dart:io` `sleep` blocks the isolate for `Duration.inMilliseconds`;
//! zero, negative and sub-millisecond literal durations never wait.

use sloplint_core::facts::Pos;
use tree_sitter::Node;

use super::imports::sdk_prefixes;
use super::sdk::{reference, shadowed};
use super::syntax::label_text;
use crate::hooks::{
    Cx, FileSetKind, any_named_child, child_by_field, first_named_child_matching, has_child_kind,
    only_named_child_matching, pos_of, rfind_named_child, text,
};

pub(crate) fn blocking_sleep(n: Node<'_>, cx: &Cx<'_, '_>) -> Option<Pos> {
    if n.kind() != "call_expression" {
        return None;
    }
    let callee = unwrapped(child_by_field(n, "function")?)?;
    let (prefix, root) = reference(callee, "sleep", cx)?;
    let known = cx.file_names(FileSetKind::SleepModules, || {
        sdk_prefixes(cx, "dart:io", "sleep")
    });
    if !known.contains(&prefix) || shadowed(cx, n, root) {
        return None;
    }
    let argument = only_named_child_matching(child_by_field(n, "arguments")?, |c| !c.is_extra())?;
    if argument.kind() == "named_argument" || nonblocking_duration(unwrapped(argument)?, cx) {
        return None;
    }
    Some(pos_of(n))
}

fn unwrapped(mut n: Node<'_>) -> Option<Node<'_>> {
    while n.kind() == "parenthesized_expression" {
        n = only_named_child_matching(n, |c| !c.is_extra())?;
    }
    Some(n)
}

fn nonblocking_duration(value: Node<'_>, cx: &Cx<'_, '_>) -> bool {
    let path = match value.kind() {
        "member_expression"
            if child_by_field(value, "property").is_some_and(|id| text(cx, id) == "zero") =>
        {
            child_by_field(value, "object")
        }
        "static_member_shorthand" => {
            return if has_child_kind(value, "new") {
                short_duration(value, cx)
            } else {
                any_named_child(value, |id| text(cx, id) == "zero")
            };
        }
        "call_expression" if short_duration(value, cx) => child_by_field(value, "function"),
        "constructor_invocation" | "const_object_expression" | "new_expression"
            if short_duration(value, cx) =>
        {
            Some(value)
        }
        _ => None,
    };
    let Some(path) = path else {
        return false;
    };
    if path.kind() == "static_member_shorthand" {
        return has_child_kind(path, "new");
    }
    let Some((prefix, root)) = reference(path, "Duration", cx) else {
        return false;
    };
    let known = cx.file_names(FileSetKind::SleepDurationTypes, || {
        sdk_prefixes(cx, "dart:core", "Duration")
    });
    known.contains(&prefix) && !shadowed(cx, value, root)
}

/// `Duration` arguments summing below one millisecond: `sleep` truncates to
/// zero milliseconds or throws on a negative count.
fn short_duration(value: Node<'_>, cx: &Cx<'_, '_>) -> bool {
    let Some(arguments) = first_named_child_matching(value, &["arguments"]) else {
        return false;
    };
    let mut cursor = arguments.walk();
    arguments
        .named_children(&mut cursor)
        .filter(|c| !c.is_extra())
        .try_fold(0i64, |micros, argument| {
            micros.checked_add(unit_micros(argument, cx)?)
        })
        .is_some_and(|micros| micros < 1_000)
}

fn unit_micros(argument: Node<'_>, cx: &Cx<'_, '_>) -> Option<i64> {
    if argument.kind() != "named_argument" {
        return None;
    }
    let factor = match label_text(cx, first_named_child_matching(argument, &["label"])?) {
        "days" => 86_400_000_000,
        "hours" => 3_600_000_000,
        "minutes" => 60_000_000,
        "seconds" => 1_000_000,
        "milliseconds" => 1_000,
        "microseconds" => 1,
        _ => return None,
    };
    integer(rfind_named_child(argument, |c| !c.is_extra())?, cx)?.checked_mul(factor)
}

fn integer(n: Node<'_>, cx: &Cx<'_, '_>) -> Option<i64> {
    let mut n = unwrapped(n)?;
    let mut negative = false;
    while n.kind() == "unary_expression" {
        if text(cx, child_by_field(n, "operator")?) != "-" {
            return None;
        }
        negative = !negative;
        n = unwrapped(rfind_named_child(n, |c| !c.is_extra())?)?;
    }
    let (digits, radix) = match n.kind() {
        "decimal_integer_literal" => (text(cx, n), 10),
        "hex_integer_literal" => (text(cx, n).get(2..)?, 16),
        _ => return None,
    };
    let mut value = 0i64;
    for digit in digits.chars().filter(|&c| c != '_') {
        let digit = i64::from(digit.to_digit(radix)?);
        value = value.checked_mul(i64::from(radix))?.checked_add(digit)?;
    }
    Some(if negative { -value } else { value })
}
