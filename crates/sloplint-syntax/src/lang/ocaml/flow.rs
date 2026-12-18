use sloplint_core::facts::Pos;
use tree_sitter::Node;

use crate::hooks::{
    Cx, any_named_child, child_by_field, first_of_kind, has_child_kind, named_children, pos_of,
    rfind_named_child, text,
};

const EXIT_CALLEES: &[&str] = &["raise", "raise_notrace", "failwith", "invalid_arg", "exit"];

fn pattern_binds(binding: Node<'_>, cx: &Cx<'_, '_>, name: &str) -> bool {
    let Some(pattern) = child_by_field(binding, "pattern") else {
        return false;
    };
    if pattern.named_child_count() == 0 {
        return text(cx, pattern) == name;
    }
    let mut pending = vec![pattern];
    while let Some(node) = pending.pop() {
        match node.kind() {
            "value_name" | "value_pattern" if text(cx, node) == name => return true,
            "field_pattern"
            | "labeled_tuple_element_pattern"
            | "labeled_tuple_element_binding_pattern" => {
                if let Some(inner) = child_by_field(node, "pattern") {
                    pending.push(inner);
                } else if first_of_kind(node, &["field_path", "label_name"])
                    .is_some_and(|field| text(cx, field).rsplit('.').next() == Some(name))
                {
                    return true;
                }
            }
            "typed_pattern" => pending.extend(child_by_field(node, "pattern")),
            _ => pending.extend(node.named_children(&mut node.walk())),
        }
    }
    false
}

fn binds(node: Node<'_>, cx: &Cx<'_, '_>, name: &str) -> bool {
    match node.kind() {
        "value_definition" => any_named_child(node, |binding| {
            binding.kind() == "let_binding" && pattern_binds(binding, cx, name)
        }),
        "parameter" => pattern_binds(node, cx, name),
        "external" => first_of_kind(node, &["value_name"]).is_some_and(|id| text(cx, id) == name),
        _ => false,
    }
}

fn shadowed(cx: &Cx<'_, '_>, name: &str) -> bool {
    cx.levels.iter().rev().any(|level| {
        let Some((&scope, previous)) = level.split_last() else {
            return false;
        };
        (scope.kind() == "match_case" && pattern_binds(scope, cx, name))
            || (scope.kind() == "value_definition"
                && has_child_kind(scope, "rec")
                && binds(scope, cx, name))
            || previous.iter().rev().any(|&node| binds(node, cx, name))
    })
}

fn exit_callee<'s>(mut node: Node<'_>, cx: &Cx<'_, 's>) -> Option<&'s str> {
    loop {
        node = match node.kind() {
            "parenthesized_expression" => child_by_field(node, "expression")?,
            "sequence_expression" => rfind_named_child(node, |child| {
                !matches!(child.kind(), "comment" | "attribute_id")
            })?,
            "let_expression" => {
                let name = exit_callee(child_by_field(node, "body")?, cx)?;
                return (!any_named_child(node, |decl| binds(decl, cx, name))).then_some(name);
            }
            "application_expression" => {
                let name = text(cx, child_by_field(node, "function")?);
                if let Some(bare) = name.strip_prefix("Stdlib.") {
                    return EXIT_CALLEES.contains(&bare).then_some(name);
                }
                return (EXIT_CALLEES.contains(&name) && !shadowed(cx, name)).then_some(name);
            }
            _ => return None,
        };
    }
}

fn has_following_code(parent: Node<'_>, child: Node<'_>) -> bool {
    let mut after = false;
    for sibling in named_children(parent) {
        if after && !matches!(sibling.kind(), "comment" | "attribute_id") {
            return true;
        }
        if sibling.id() == child.id() {
            after = true;
        }
    }
    false
}

pub(crate) fn redundant_else(n: Node<'_>, cx: &Cx<'_, '_>) -> Option<Pos> {
    if n.kind() != "if_expression" {
        return None;
    }
    let mut child = n;
    let mut holder = cx.parent()?;
    while holder.kind() == "parenthesized_expression" {
        child = holder;
        holder = cx.parent_of(holder)?;
    }
    if holder.kind() != "sequence_expression" || !has_following_code(holder, child) {
        return None;
    }
    let then_clause = first_of_kind(n, &["then_clause"])?;
    let else_clause = first_of_kind(n, &["else_clause"])?;
    let then_body = child_by_field(then_clause, "expression")?;
    exit_callee(then_body, cx)?;
    Some(pos_of(else_clause))
}
