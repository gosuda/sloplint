//! Bare `sleep` is `Kernel#sleep` until the parser binds a local variable of
//! that name; no import can rebind it.

use sloplint_core::facts::Pos;
use tree_sitter::Node;

use super::calls::call_args;
use super::field_text;
use crate::hooks::{Cx, FileSetKind, child_by_field, first_of_kind, pos_of, text};

pub(crate) fn blocking_sleep(n: Node<'_>, cx: &Cx<'_, '_>) -> Option<Pos> {
    let api = match n.kind() {
        "identifier" | "hash_key_symbol" if calls_method(n, cx) => "sleep",
        "call" if field_text(cx, n, "method") == Some("sleep") => {
            if cx
                .parent()
                .is_some_and(|parent| parent.kind() == "assignment" && is_field(parent, "left", n))
            {
                return None;
            }
            match field_text(cx, n, "receiver") {
                None | Some("self") => "sleep",
                Some("Kernel" | "::Kernel") => "Kernel.sleep",
                _ => return None,
            }
        }
        _ => return None,
    };
    if !cx
        .file_names(FileSetKind::SleepFunctions, || sleep_names(cx))
        .contains(&api)
    {
        return None;
    }
    let args = call_args(n);
    if args.len() > 1 {
        return None;
    }
    if args.first().is_some_and(|arg| idle(*arg, cx)) {
        return None;
    }
    evaluated(cx).then(|| pos_of(n))
}

/// A bare identifier or a valueless `sleep:` hash key calls a method on
/// `self` unless an earlier assignment, parameter or pattern in its scope made
/// it a local variable. Blocks and lambdas see the locals around them; `def`,
/// `class` and `module` bodies start empty.
fn calls_method(n: Node<'_>, cx: &Cx<'_, '_>) -> bool {
    if text(cx, n) != "sleep" {
        return false;
    }
    let Some(parent) = cx.parent() else {
        return false;
    };
    let named = match parent.kind() {
        "alias" | "undef" | "setter" | "variable_reference_pattern" => true,
        "call" => is_field(parent, "method", n),
        "method" | "singleton_method" => is_field(parent, "name", n),
        "pair" => n.kind() == "hash_key_symbol" && child_by_field(parent, "value").is_some(),
        _ => declares(parent, n),
    };
    if named {
        return false;
    }
    let mut visible = true;
    for pair in cx.levels.windows(2).rev() {
        let (Some(&scope), Some(&child)) = (pair[0].last(), pair[1].last()) else {
            continue;
        };
        if visible && opens(scope, child) {
            if cx
                .members
                .sleep_binding(scope, || local_sleep(cx, scope))
                .is_some_and(|start| start < n.start_byte())
            {
                return false;
            }
            visible = matches!(scope.kind(), "block" | "do_block" | "lambda");
        }
    }
    true
}

/// False when an enclosing `defined?` only checks the visited node. Checking a
/// method call, operator or attribute assignment evaluates its receiver and
/// checks its arguments; checking `::` evaluates its scope; checking an array
/// checks its elements; checking anything else evaluates nothing.
fn evaluated(cx: &Cx<'_, '_>) -> bool {
    let mut checked = false;
    for pair in cx.levels.windows(2) {
        let (Some(&parent), Some(&child)) = (pair[0].last(), pair[1].last()) else {
            continue;
        };
        checked = if checked {
            match checked_child(cx, parent, child) {
                Some(runs) => !runs,
                None => return false,
            }
        } else {
            parent.kind() == "unary" && field_text(cx, parent, "operator") == Some("defined?")
        };
    }
    !checked
}

/// How a `defined?` check of `parent` treats `child`: `Some(true)` evaluates
/// it, `Some(false)` checks it in turn and `None` skips it. A splat, block
/// pass or `...` makes the whole argument list opaque; a block, `&.`, `&&`,
/// `||` or a regexp-literal match makes the whole node opaque.
fn checked_child(cx: &Cx<'_, '_>, parent: Node<'_>, child: Node<'_>) -> Option<bool> {
    match parent.kind() {
        "parenthesized_statements" => (parent.named_child_count() == 1).then_some(false),
        "argument_list" | "array" => {
            let mut cursor = parent.walk();
            let opaque = parent.named_children(&mut cursor).any(|arg| {
                matches!(
                    arg.kind(),
                    "splat_argument" | "block_argument" | "forward_argument"
                )
            });
            (!opaque && !matches!(child.kind(), "pair" | "hash_splat_argument")).then_some(false)
        }
        "call"
            if child_by_field(parent, "block").is_none()
                && field_text(cx, parent, "operator") != Some("&.") =>
        {
            if is_field(parent, "receiver", child) {
                Some(true)
            } else {
                is_field(parent, "arguments", child).then_some(false)
            }
        }
        "element_reference" if child_by_field(parent, "block").is_none() => {
            Some(is_field(parent, "object", child))
        }
        "scope_resolution" => is_field(parent, "scope", child).then_some(true),
        "binary" => match field_text(cx, parent, "operator") {
            Some("&&" | "||" | "and" | "or") => None,
            Some("=~")
                if ["left", "right"].into_iter().any(|side| {
                    child_by_field(parent, side).is_some_and(|n| n.kind() == "regex")
                }) =>
            {
                None
            }
            _ => Some(is_field(parent, "left", child)),
        },
        "unary" => (field_text(cx, parent, "operator") != Some("defined?")).then_some(true),
        "assignment" => child_by_field(parent, "left")
            .is_some_and(|left| matches!(left.kind(), "call" | "element_reference"))
            .then_some(false),
        _ => None,
    }
}

/// True when `child` runs with the local variable table that `scope` opens.
fn opens(scope: Node<'_>, child: Node<'_>) -> bool {
    match scope.kind() {
        "program" | "block" | "do_block" | "lambda" => true,
        "method" | "singleton_method" => !is_field(scope, "object", child),
        "class" | "module" | "singleton_class" => is_field(scope, "body", child),
        _ => false,
    }
}

fn is_field(parent: Node<'_>, field: &str, child: Node<'_>) -> bool {
    child_by_field(parent, field).is_some_and(|node| node.id() == child.id())
}

/// True when the identifier `child` names a variable that `parent` binds.
fn declares(parent: Node<'_>, child: Node<'_>) -> bool {
    match parent.kind() {
        "method_parameters"
        | "block_parameters"
        | "lambda_parameters"
        | "destructured_parameter"
        | "splat_parameter"
        | "hash_splat_parameter"
        | "block_parameter"
        | "left_assignment_list"
        | "destructured_left_assignment"
        | "rest_assignment"
        | "exception_variable"
        | "array_pattern"
        | "find_pattern"
        | "alternative_pattern"
        | "parenthesized_pattern"
        | "as_pattern"
        | "keyword_pattern" => true,
        "optional_parameter" | "keyword_parameter" => is_field(parent, "name", child),
        "assignment" | "operator_assignment" => is_field(parent, "left", child),
        "for" | "in_clause" | "match_pattern" | "test_pattern" => {
            is_field(parent, "pattern", child)
        }
        _ => false,
    }
}

fn local_sleep(cx: &Cx<'_, '_>, scope: Node<'_>) -> Option<usize> {
    let mut first = None;
    let mut cursor = scope.walk();
    let mut stack: Vec<_> = scope
        .named_children(&mut cursor)
        .filter(|&child| opens(scope, child))
        .map(|child| (scope, child))
        .collect();
    while let Some((parent, node)) = stack.pop() {
        if let Some(start) = binding_start(cx, parent, node) {
            first = Some(first.map_or(start, |known: usize| known.min(start)));
        }
        let mut cursor = node.walk();
        stack.extend(
            node.named_children(&mut cursor)
                .filter(|&child| !opens(node, child))
                .map(|child| (node, child)),
        );
    }
    first
}

/// Where a binding of `sleep` by `node` takes effect. Assignments, parameters
/// and pattern variables bind at the name, as does a valueless `sleep:` or
/// quoted `"sleep":` hash pattern key; a named capture of a literal regexp
/// without interpolation on the left of `=~` binds after the match.
fn binding_start(cx: &Cx<'_, '_>, parent: Node<'_>, node: Node<'_>) -> Option<usize> {
    let bound = match node.kind() {
        "identifier" => text(cx, node) == "sleep" && declares(parent, node),
        "keyword_pattern" => {
            child_by_field(node, "value").is_none()
                && matches!(
                    field_text(cx, node, "key"),
                    Some("sleep" | "\"sleep\"" | "'sleep'")
                )
        }
        "binary" => {
            let bound = field_text(cx, node, "operator") == Some("=~")
                && child_by_field(node, "left").is_some_and(|left| {
                    let regex = text(cx, left);
                    left.kind() == "regex"
                        && first_of_kind(left, &["interpolation"]).is_none()
                        && (regex.contains("(?<sleep>") || regex.contains("(?'sleep'"))
                });
            return bound.then(|| node.end_byte());
        }
        _ => false,
    };
    bound.then(|| node.start_byte())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Owner {
    TopLevel,
    Kernel,
    KernelSingleton,
    Other,
}

impl Owner {
    fn targets_kernel(self, target: Option<&str>) -> bool {
        matches!(target, Some("Kernel" | "::Kernel"))
            || (target == Some("self") && self == Self::Kernel)
    }
}

fn sleep_names<'s>(cx: &Cx<'_, 's>) -> Vec<&'s str> {
    let Some(root) = cx.root() else {
        return Vec::new();
    };
    let mut bare = true;
    let mut stack = vec![(root, Owner::TopLevel)];
    while let Some((node, owner)) = stack.pop() {
        if matches!(node.kind(), "method" | "singleton_method")
            && field_text(cx, node, "name") == Some("sleep")
        {
            if (node.kind() == "method" && owner == Owner::KernelSingleton)
                || owner.targets_kernel(field_text(cx, node, "object"))
            {
                return Vec::new();
            }
            bare = false;
        }
        let body = match node.kind() {
            "module" => match (owner, field_text(cx, node, "name")) {
                (Owner::TopLevel, Some("Kernel")) | (_, Some("::Kernel")) => Owner::Kernel,
                _ => Owner::Other,
            },
            "singleton_class" if owner.targets_kernel(field_text(cx, node, "value")) => {
                Owner::KernelSingleton
            }
            "class" | "singleton_class" | "method" | "singleton_method" => Owner::Other,
            _ => owner,
        };
        let mut cursor = node.walk();
        stack.extend(node.named_children(&mut cursor).map(|child| (child, body)));
    }
    if bare {
        vec!["Kernel.sleep", "sleep"]
    } else {
        vec!["Kernel.sleep"]
    }
}

/// `sleep(0)` yields the scheduler and `sleep(false)` raises; neither waits
/// on the clock, while `sleep(nil)` parks like `sleep()`. Anything dynamic may
/// block, so only provably idle literals stay silent.
fn idle(mut n: Node<'_>, cx: &Cx<'_, '_>) -> bool {
    let mut negative = false;
    loop {
        match n.kind() {
            "parenthesized_statements" => {
                if n.named_child_count() != 1 {
                    return false;
                }
                let Some(inner) = n.named_child(0) else {
                    return false;
                };
                n = inner;
            }
            "unary" => {
                match child_by_field(n, "operator").map(|op| text(cx, op)) {
                    Some("-") => negative = !negative,
                    Some("+") => {}
                    _ => return false,
                }
                let Some(inner) = child_by_field(n, "operand") else {
                    return false;
                };
                n = inner;
            }
            "integer" | "float" => return negative || zero_literal(text(cx, n)),
            "false" => return true,
            _ => return false,
        }
    }
}

fn zero_literal(raw: &str) -> bool {
    let digits = raw
        .strip_prefix("0x")
        .or_else(|| raw.strip_prefix("0X"))
        .or_else(|| raw.strip_prefix("0b"))
        .or_else(|| raw.strip_prefix("0B"))
        .or_else(|| raw.strip_prefix("0o"))
        .or_else(|| raw.strip_prefix("0O"))
        .or_else(|| raw.strip_prefix("0d"))
        .or_else(|| raw.strip_prefix("0D"))
        .unwrap_or_else(|| raw.split(['e', 'E']).next().unwrap_or(raw));
    digits.bytes().any(|byte| byte == b'0')
        && digits
            .bytes()
            .all(|byte| matches!(byte, b'0' | b'_' | b'.'))
}
