//! ObjC blocking-sleep detection.
//!
//! Only the unambiguous Foundation form reports: a message to `NSThread`
//! itself with a sleep selector. Bare `sleep` calls stay out because a file
//! can define its own static function under that name.

use sloplint_core::facts::Pos;
use tree_sitter::Node;

use crate::hooks::{
    Cx, any_named_child, child_by_field, find_named_child, first_named_child_matching,
    only_named_child_matching, pos_of, rfind_named_child, text,
};
use crate::lang::c_family::{self, C_DECLARATORS};

use super::{calls::msg_root, for_in_binding, items::catch_binding};

pub(crate) fn blocking_sleep(n: Node<'_>, cx: &Cx<'_, '_>) -> Option<Pos> {
    if n.kind() != "message_expression" {
        return None;
    }
    let method = child_by_field(n, "method")?;
    let selector = text(cx, method);
    if !matches!(selector, "sleepForTimeInterval" | "sleepUntilDate") {
        return None;
    }
    let receiver = child_by_field(n, "receiver")?;
    if msg_root(cx, receiver) != Some("NSThread") {
        return None;
    }
    let arg =
        only_named_child_matching(n, |c| c != receiver && c != method && c.kind() != "comment")?;
    if selector == "sleepForTimeInterval" && nonpositive_interval(arg, cx) {
        return None;
    }
    (!thread_shadowed(n, cx)).then_some(pos_of(n))
}

fn nonpositive_interval(mut arg: Node<'_>, cx: &Cx<'_, '_>) -> bool {
    let mut negative = false;
    loop {
        let inner = match arg.kind() {
            "parenthesized_expression" => find_named_child(arg, |c| c.kind() != "comment"),
            "unary_expression" => {
                match child_by_field(arg, "operator").map(|op| op.kind()) {
                    Some("-") => negative = !negative,
                    Some("+") => {}
                    _ => return false,
                }
                child_by_field(arg, "argument")
            }
            "number_literal" => break,
            _ => return false,
        };
        let Some(inner) = inner else {
            return false;
        };
        arg = inner;
    }
    let literal = text(cx, arg);
    let raw = literal.trim_end_matches(['u', 'U', 'l', 'L']);
    let (digits, radix) = match raw.as_bytes() {
        [b'0', b'x' | b'X', ..] => (&raw[2..], 16),
        [b'0', b'b' | b'B', ..] => (&raw[2..], 2),
        [b'0', ..] => (raw, 8),
        _ => (raw, 10),
    };
    let mantissa = if radix == 16 {
        digits.split(['p', 'P']).next().unwrap_or_default()
    } else {
        digits
            .trim_end_matches(['f', 'F'])
            .split(['e', 'E'])
            .next()
            .unwrap_or_default()
    };
    if mantissa.contains('0') && mantissa.bytes().all(|b| matches!(b, b'0' | b'.' | b'\'')) {
        return true;
    }
    negative
        && (mantissa.len() != digits.len()
            || mantissa.contains('.')
            || signed_integer(digits, radix, &literal[raw.len()..]))
}

fn signed_integer(digits: &str, radix: u32, suffix: &str) -> bool {
    if suffix.contains(['u', 'U']) {
        return false;
    }
    let magnitude = digits
        .chars()
        .filter(|&c| c != '\'')
        .try_fold(0_i64, |value, c| {
            value
                .checked_mul(i64::from(radix))?
                .checked_add(i64::from(c.to_digit(radix)?))
        });
    magnitude.is_some_and(|value| {
        radix == 10
            || matches!(suffix, "ll" | "LL")
            || value <= i64::from(i32::MAX)
            || value > i64::from(u32::MAX)
    })
}

fn thread_shadowed(n: Node<'_>, cx: &Cx<'_, '_>) -> bool {
    let mut member = n;
    for scope in cx.ancestors() {
        let shadowed = match scope.kind() {
            "declaration" => declares_thread(scope, cx, n.start_byte()),
            "for_statement" if child_by_field(scope, "type").is_some() => {
                for_in_binding(cx, scope) == Some("NSThread")
            }
            "translation_unit" | "compound_statement" | "case_statement" | "for_statement"
            | "preproc_if" | "preproc_ifdef" | "preproc_elif" | "preproc_else" => cx
                .members
                .state_before(scope, member, |sibling| {
                    (sibling.kind() == "declaration"
                        && declares_thread(sibling, cx, sibling.end_byte()))
                    .then_some(true)
                })
                .unwrap_or(false),
            "function_definition" => function_shadows_thread(scope, cx),
            "block_literal" => first_named_child_matching(scope, &["parameter_list"])
                .is_some_and(|list| parameters_shadow_thread(list, cx)),
            "method_definition" => any_named_child(scope, |p| {
                matches!(p.kind(), "method_parameter" | "keyword_declarator")
                    && rfind_named_child(p, |c| c.kind() == "identifier")
                        .is_some_and(|name| text(cx, name) == "NSThread")
            }),
            "catch_clause" => catch_binding(cx, scope) == Some("NSThread"),
            _ => false,
        };
        if shadowed {
            return true;
        }
        member = scope;
    }
    false
}

fn function_shadows_thread(node: Node<'_>, cx: &Cx<'_, '_>) -> bool {
    let mut cursor = node.walk();
    std::iter::once(node)
        .chain(
            node.named_children(&mut cursor)
                .filter(|c| c.kind() == "guarded_function_header"),
        )
        .filter_map(c_family::func_parts)
        .filter_map(|(fd, _)| child_by_field(fd, "parameters"))
        .any(|list| parameters_shadow_thread(list, cx))
}

fn parameters_shadow_thread(list: Node<'_>, cx: &Cx<'_, '_>) -> bool {
    c_family::functions::bindings(list)
        .any(|p| c_family::functions::parameter_name(cx, p) == Some("NSThread"))
}

fn declares_thread(n: Node<'_>, cx: &Cx<'_, '_>, before: usize) -> bool {
    let mut cursor = n.walk();
    n.children_by_field_name("declarator", &mut cursor)
        .take_while(|d| d.start_byte() < before)
        .any(|d| {
            let name = c_family::leaf(d, C_DECLARATORS.wrap);
            name.end_byte() <= before && text(cx, name) == "NSThread"
        })
}
