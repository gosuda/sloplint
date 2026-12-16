use sloplint_core::facts::{AssertShape, Assertion};
use tree_sitter::Node;

use super::calls::{arg_expr, arg_nodes, callee_last, is_call_kind, stmt_callee};
use crate::hooks::{Cx, any_named_child, child_by_field, pos_of, text};

fn required_operands(rest: &str) -> usize {
    if matches!(rest, "EqualsWithDelta" | "NotEqualsWithDelta") {
        return 3;
    }
    if matches!(
        rest,
        "Same"
            | "NotSame"
            | "Equals"
            | "NotEquals"
            | "EqualsCanonicalizing"
            | "NotEqualsCanonicalizing"
            | "EqualsIgnoringCase"
            | "NotEqualsIgnoringCase"
            | "FileEquals"
            | "FileNotEquals"
            | "FileEqualsCanonicalizing"
            | "FileNotEqualsCanonicalizing"
            | "FileEqualsIgnoringCase"
            | "FileNotEqualsIgnoringCase"
            | "SameSize"
            | "NotSameSize"
            | "GreaterThan"
            | "GreaterThanOrEqual"
            | "LessThan"
            | "LessThanOrEqual"
            | "Count"
            | "NotCount"
            | "InstanceOf"
            | "NotInstanceOf"
            | "Contains"
            | "NotContains"
            | "ContainsEquals"
            | "NotContainsEquals"
            | "ContainsOnlyInstancesOf"
            | "ContainsNotOnlyInstancesOf"
            | "MatchesRegularExpression"
            | "DoesNotMatchRegularExpression"
            | "StringStartsWith"
            | "StringStartsNotWith"
            | "StringEndsWith"
            | "StringEndsNotWith"
            | "StringContainsString"
            | "StringContainsStringIgnoringCase"
            | "StringContainsStringIgnoringLineEndings"
            | "StringNotContainsString"
            | "StringNotContainsStringIgnoringCase"
    ) {
        return 2;
    }
    1
}

pub(crate) fn assertion_head(cx: &Cx<'_, '_>, n: Node<'_>) -> Option<Assertion> {
    if !is_call_kind(n.kind()) {
        return None;
    }
    if n.kind() == "function_call_expression"
        && !matches!(
            child_by_field(n, "function")?.kind(),
            "name" | "qualified_name" | "relative_name"
        )
    {
        return None;
    }
    let (callee, _) = stmt_callee(cx, n);
    let rest = callee_last(cx, n, callee).strip_prefix("assert")?;
    let builtin = rest.is_empty();
    if !builtin && !rest.starts_with(char::is_uppercase) {
        return None;
    }

    let operands = required_operands(rest);
    let message_index = operands;
    let message_name = if builtin { "description" } else { "message" };
    let mut first = None;
    let mut has_message = false;
    for (index, arg) in arg_nodes(n).enumerate() {
        let label = child_by_field(arg, "name").map(|name| text(cx, name));
        if label.map_or(index == message_index, |name| name == message_name) {
            has_message = message_string(cx, arg_expr(arg));
        } else if operands == 1
            && first.is_none()
            && (!builtin || label.is_none_or(|name| name == "assertion"))
        {
            first = Some(arg_expr(arg));
        }
    }
    let shape = if operands > 1 {
        AssertShape::TopEqNe
    } else {
        assertion_shape(cx, first)
    };
    Some(Assertion {
        pos: pos_of(n),
        has_message,
        comparison: operands > 1,
        shape,
        in_typecheck: false,
        value_is_bool_literal: false,
    })
}

fn message_string(cx: &Cx<'_, '_>, expr: Node<'_>) -> bool {
    let mut cursor = expr.walk();
    loop {
        let node = cursor.node();
        let descend = match node.kind() {
            "parenthesized_expression" | "heredoc" | "nowdoc" => true,
            "binary_expression" => {
                child_by_field(node, "operator").is_some_and(|op| text(cx, op) == ".")
            }
            "string" | "encapsed_string" | "heredoc_body" | "nowdoc_body"
                if any_named_child(node, |part| nonblank_string_part(cx, part)) =>
            {
                return true;
            }
            _ => false,
        };
        if descend && cursor.goto_first_child() {
            continue;
        }
        while !cursor.goto_next_sibling() {
            if !cursor.goto_parent() {
                return false;
            }
        }
    }
}

fn nonblank_string_part(cx: &Cx<'_, '_>, part: Node<'_>) -> bool {
    match part.kind() {
        "string_content" | "nowdoc_string" => !text(cx, part).trim().is_empty(),
        "escape_sequence" => !whitespace_escape(text(cx, part)),
        _ => true,
    }
}

fn whitespace_escape(escape: &str) -> bool {
    if matches!(escape, r"\n" | r"\r" | r"\t" | r"\v" | r"\f") {
        return true;
    }
    if let Some(hex) = escape.strip_circumfix(r"\u{", "}") {
        return u32::from_str_radix(hex, 16)
            .ok()
            .and_then(char::from_u32)
            .is_some_and(char::is_whitespace);
    }
    let byte = if let Some(hex) = escape.strip_prefix(r"\x") {
        u16::from_str_radix(hex, 16)
    } else if let Some(octal) = escape.strip_prefix('\\') {
        u16::from_str_radix(octal, 8)
    } else {
        return false;
    };
    byte.is_ok_and(|value| {
        let low_byte = value.to_le_bytes()[0];
        matches!(low_byte, b'\t'..=b'\r' | b' ')
    })
}

fn assertion_shape(cx: &Cx<'_, '_>, first: Option<Node<'_>>) -> AssertShape {
    if top_eq_ne(cx, first) {
        return AssertShape::TopEqNe;
    }
    if first.is_some_and(|expr| expr.kind() == "variable_name") {
        return AssertShape::BareName;
    }
    AssertShape::Other
}

fn top_eq_ne(cx: &Cx<'_, '_>, first: Option<Node<'_>>) -> bool {
    let Some(expr) = first else {
        return false;
    };
    expr.kind() == "binary_expression"
        && child_by_field(expr, "operator")
            .is_some_and(|op| matches!(text(cx, op), "==" | "!=" | "===" | "!=="))
}
