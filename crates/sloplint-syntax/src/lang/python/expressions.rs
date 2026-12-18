use sloplint_core::facts::{ClosureScope, Pos};
use tree_sitter::Node;

use crate::hooks::{Cx, child_by_field, first_named_child, named_children, narrow, pos_of, text};

use super::builtins;

fn end_pos(n: Node<'_>) -> Pos {
    Pos {
        line: narrow(n.end_position().row) + 1,
        byte: narrow(n.end_byte()),
    }
}

fn push_scope<'s>(out: &mut Vec<ClosureScope<'s>>, start: Pos, end: Pos, names: Vec<&'s str>) {
    if names.is_empty() || end <= start {
        return;
    }
    out.push(ClosureScope { start, end, names });
}

fn lambda_param_names<'s>(cx: &Cx<'_, 's>, node: Node<'_>, out: &mut Vec<&'s str>) {
    match node.kind() {
        "identifier" => {
            out.push(text(cx, node));
        }
        "typed_parameter" => {
            if let Some(binder) = first_named_child(node) {
                builtins::target_names(cx, binder, |name| out.push(name));
            }
        }
        "default_parameter" | "typed_default_parameter" => {
            if let Some(name) = child_by_field(node, "name") {
                builtins::target_names(cx, name, |name| out.push(name));
            }
        }
        "list_splat_pattern"
        | "dictionary_splat_pattern"
        | "splat_pattern"
        | "tuple_pattern"
        | "pattern_list"
        | "list_pattern" => {
            builtins::target_names(cx, node, |name| out.push(name));
        }
        "parameter" | "parameters" | "lambda_parameters" => {
            for child in named_children(node) {
                lambda_param_names(cx, child, out);
            }
        }
        _ => {}
    }
}

pub(super) fn lambda_scope<'s>(node: Node<'_>, cx: &Cx<'_, 's>, out: &mut Vec<ClosureScope<'s>>) {
    let (Some(parameters), Some(body)) = (
        child_by_field(node, "parameters"),
        child_by_field(node, "body"),
    ) else {
        return;
    };
    let mut names: Vec<&'s str> = Vec::new();
    lambda_param_names(cx, parameters, &mut names);
    push_scope(out, pos_of(body), end_pos(body), names);
}

fn comprehension_clause_scopes<'s>(
    clause: Node<'_>,
    cx: &Cx<'_, 's>,
    out: &mut Vec<ClosureScope<'s>>,
    preceding: &mut Vec<&'s str>,
    tail_end: Pos,
) {
    let mut cursor = clause.walk();
    let last_right = clause
        .children_by_field_name("right", &mut cursor)
        .filter(|node| node.is_named())
        .last();
    let bound_from = preceding.len();
    if let Some(left) = child_by_field(clause, "left") {
        builtins::target_names(cx, left, |name| preceding.push(name));
        if preceding.len() > bound_from {
            push_scope(
                out,
                pos_of(left),
                end_pos(left),
                preceding[bound_from..].to_vec(),
            );
        }
    }
    if let Some(last_right) = last_right
        && preceding.len() > bound_from
    {
        push_scope(
            out,
            end_pos(last_right),
            tail_end,
            preceding[bound_from..].to_vec(),
        );
    }
}

pub(super) fn comprehension_scopes<'s>(
    node: Node<'_>,
    cx: &Cx<'_, 's>,
    out: &mut Vec<ClosureScope<'s>>,
) {
    let mut preceding: Vec<&'s str> = Vec::new();
    let mut leading: Option<(Pos, Pos)> = None;
    let mut seen_clause = false;
    let tail_end = end_pos(node);
    for child in named_children(node) {
        match child.kind() {
            "for_in_clause" => {
                seen_clause = true;
                comprehension_clause_scopes(child, cx, out, &mut preceding, tail_end)
            }
            "if_clause" => {
                seen_clause = true;
            }
            _ => {
                if !seen_clause {
                    leading
                        .get_or_insert_with(|| (pos_of(child), end_pos(child)))
                        .1 = end_pos(child);
                }
            }
        }
    }
    if let Some((start, end)) = leading {
        push_scope(out, start, end, preceding);
    }
}
