use sloplint_core::facts::Pos;
use tree_sitter::Node;

use crate::hooks::{
    Cx, any_named_child, child_by_field, find_named_child, has_child_kind, pos_of,
    rfind_named_child, text,
};

pub(crate) fn redundant_else(n: Node<'_>, cx: &Cx<'_, '_>) -> Option<Pos> {
    if n.kind() != "if_statement" {
        return None;
    }
    let alternative = child_by_field(n, "alternative")?;
    if alternative.kind() != "else_clause" {
        return None;
    }
    if !exits_branch(last_statement(n)?, cx) {
        return None;
    }
    // Trailing HTML is a sibling of the colon block. It can fill an else,
    // but it cannot undo an exit in the preceding PHP.
    if last_statement(alternative).is_none()
        && !any_named_child(alternative, |child| {
            child.kind() == "text_interpolation" && has_child_kind(child, "text")
        })
    {
        return None;
    }
    Some(pos_of(alternative))
}

fn last_statement(clause: Node<'_>) -> Option<Node<'_>> {
    let body = child_by_field(clause, "body")?;
    match body.kind() {
        "compound_statement" | "colon_block" => {
            rfind_named_child(body, |child| child.kind() != "comment")
        }
        "empty_statement" => None,
        _ => Some(body),
    }
}

fn exits_branch(statement: Node<'_>, cx: &Cx<'_, '_>) -> bool {
    match statement.kind() {
        "return_statement" | "exit_statement" | "break_statement" | "continue_statement"
        | "goto_statement" => true,
        "expression_statement" | "echo_statement" => {
            let mut operands = statement;
            while let Some(expr) = find_named_child(operands, |child| {
                child.kind() == "sequence_expression" || exits_expression(cx, child)
            }) {
                if expr.kind() != "sequence_expression" {
                    return true;
                }
                operands = expr;
            }
            false
        }
        _ => false,
    }
}

fn exits_expression(cx: &Cx<'_, '_>, mut expr: Node<'_>) -> bool {
    loop {
        let value = match expr.kind() {
            "throw_expression" => return true,
            "parenthesized_expression" => find_named_child(expr, |child| child.kind() != "comment"),
            "assignment_expression" => child_by_field(expr, "right"),
            _ => return is_die_call(cx, expr),
        };
        let Some(value) = value else {
            return false;
        };
        expr = value;
    }
}

fn is_die_call(cx: &Cx<'_, '_>, expr: Node<'_>) -> bool {
    if expr.kind() != "function_call_expression" || super::callables::is_callable(expr) {
        return false;
    }
    let Some(callee) = child_by_field(expr, "function") else {
        return false;
    };
    if callee.kind() != "name" {
        return false;
    }
    let raw = text(cx, callee);
    raw.strip_prefix('\\')
        .unwrap_or(raw)
        .eq_ignore_ascii_case("die")
}
