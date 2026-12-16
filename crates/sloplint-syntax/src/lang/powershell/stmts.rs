use sloplint_core::facts::{AmbientKind, Pos};
use tree_sitter::Node;

use crate::hooks::{
    Cx, any_named_child, first_named_child, first_named_child_matching, first_of_kind,
    named_children, pos_of, text,
};

use super::funcs::{ps_var_name, single_named};

fn target_expression(mut node: Node<'_>) -> Option<Node<'_>> {
    loop {
        node = match node.kind() {
            "variable" | "array_literal_expression" => return Some(node),
            "attributed_variable" => return first_of_kind(node, &["variable"]),
            "cast_expression" => first_of_kind(node, &["unary_expression", "attributed_variable"])?,
            "member_access" | "element_access" | "invokation_expression" => return None,
            _ => single_named(node)?,
        };
    }
}

pub(super) fn assignment_variable(statement: Node<'_>) -> Option<Node<'_>> {
    let mut target = first_of_kind(statement, &["left_assignment_expression"])?;
    loop {
        target = target_expression(target)?;
        if target.kind() == "variable" {
            return Some(target);
        }
        target = single_named(target)?;
    }
}

fn push_local<'s>(node: Node<'_>, cx: &Cx<'_, 's>, out: &mut Vec<(&'s str, Pos)>) {
    let raw = text(cx, node);
    let name = ps_var_name(raw);
    if raw.starts_with('$')
        && !raw.contains(':')
        && !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || c == '_' || c == '?')
    {
        out.push((name, pos_of(node)));
    }
}

pub(crate) fn ps_decl_names<'s>(n: Node<'_>, cx: &Cx<'_, 's>, out: &mut Vec<(&'s str, Pos)>) {
    let target = match n.kind() {
        "foreach_statement" => first_named_child_matching(n, &["variable"]),
        "assignment_expression" => {
            first_of_kind(n, &["left_assignment_expression"]).and_then(target_expression)
        }
        _ => None,
    };
    let Some(target) = target else { return };
    if target.kind() == "variable" {
        push_local(target, cx, out);
        return;
    }
    let mut cursor = target.walk();
    for element in target.named_children(&mut cursor) {
        if let Some(variable) = target_expression(element).filter(|n| n.kind() == "variable") {
            push_local(variable, cx, out);
        }
    }
}

fn write_operand_root<'s>(cx: &Cx<'_, 's>, n: Node<'_>, out: &mut Vec<(&'s str, Pos)>) {
    let mut current = match first_named_child(n) {
        Some(first) => first,
        None => return,
    };
    loop {
        match current.kind() {
            "variable" => {
                out.push((ps_var_name(text(cx, current)), pos_of(current)));
                return;
            }
            "unary_expression"
            | "member_access"
            | "element_access"
            | "parenthesized_expression" => match first_named_child(current) {
                Some(next) => current = next,
                None => return,
            },
            _ => return,
        }
    }
}

pub(crate) fn ps_write_roots<'s>(n: Node<'_>, cx: &Cx<'_, 's>, out: &mut Vec<(&'s str, Pos)>) {
    if matches!(
        n.kind(),
        "pre_increment_expression"
            | "post_increment_expression"
            | "pre_decrement_expression"
            | "post_decrement_expression"
    ) {
        write_operand_root(cx, n, out);
    }
}

fn ps_write_target(cx: &Cx<'_, '_>, n: Node<'_>) -> bool {
    let mut current = n;
    for _ in 0..12 {
        let Some(parent) = cx.parent_of(current) else {
            return false;
        };
        match parent.kind() {
            "left_assignment_expression" => return true,
            "pre_increment_expression"
            | "post_increment_expression"
            | "pre_decrement_expression"
            | "post_decrement_expression" => return true,
            "assignment_expression" => return false,
            _ => current = parent,
        }
    }
    false
}

pub(crate) fn ps_ambient<'s>(
    n: Node<'_>,
    cx: &Cx<'_, 's>,
    in_function: bool,
    out: &mut Vec<(AmbientKind, &'s str, Pos)>,
) {
    if n.kind() != "variable" {
        return;
    }
    let t = text(cx, n);
    if t.starts_with("$env:") || t.starts_with("${env:") {
        out.push((AmbientKind::EnvRead, t, pos_of(n)));
        return;
    }
    let scoped = t.starts_with("$global:")
        || t.starts_with("${global:")
        || t.starts_with("$script:")
        || t.starts_with("${script:")
        || t.starts_with("$using:")
        || t.starts_with("${using:");
    if !scoped {
        return;
    }
    let kind = if !in_function {
        AmbientKind::GlobalMutable
    } else if ps_write_target(cx, n) {
        AmbientKind::GlobalWrite
    } else {
        return;
    };
    out.push((kind, t, pos_of(n)));
}

/// Else after an unconditional exit: the then-branch ends in a flow-control statement (return/throw/exit/break/continue) and no elseif chain follows.
pub(crate) fn ps_redundant_else(_cx: &Cx<'_, '_>, n: Node<'_>) -> Option<Pos> {
    if n.kind() != "if_statement" || n.parent()?.kind() != "statement_list" {
        return None;
    }
    if any_named_child(n, |child| child.kind() == "elseif_clauses") {
        return None;
    }
    let else_clause = first_of_kind(n, &["else_clause"])?;
    let else_block = first_of_kind(else_clause, &["statement_block"])?;
    let else_list = first_of_kind(else_block, &["statement_list"]).unwrap_or(else_block);
    let else_stmts: Vec<_> = named_children(else_list)
        .into_iter()
        .filter(|c| c.kind() != "comment")
        .collect();
    if else_stmts.is_empty() || (else_stmts.len() == 1 && else_stmts[0].kind() == "if_statement") {
        return None;
    }
    let then_block = first_of_kind(n, &["statement_block"])?;
    let then_list = first_of_kind(then_block, &["statement_list"]).unwrap_or(then_block);
    let then_stmts: Vec<_> = named_children(then_list)
        .into_iter()
        .filter(|c| c.kind() != "comment")
        .collect();
    let last = then_stmts.last()?;
    if last.kind() != "flow_control_statement" {
        return None;
    }
    Some(pos_of(else_clause))
}
