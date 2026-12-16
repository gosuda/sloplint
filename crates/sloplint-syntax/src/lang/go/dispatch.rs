use tree_sitter::Node;

use super::implements::{named_type, receiver_type};
use crate::hooks::{Cx, FileSetKind, child_by_field, text};

pub(super) fn local_method(cx: &Cx<'_, '_>, function: Node<'_>, name: &str) -> bool {
    let Some(receiver) = child_by_field(function, "operand") else {
        return false;
    };
    let Some(ty) = receiver_name(cx, receiver) else {
        return false;
    };
    let methods = match name {
        "MethodByName" => FileSetKind::Type,
        "FieldByName" => FileSetKind::Module,
        _ => return false,
    };
    cx.file_names(methods, || declared_receivers(cx, name))
        .binary_search(&ty)
        .is_ok()
}

fn declared_receivers<'s>(cx: &Cx<'_, 's>, method: &str) -> Vec<&'s str> {
    let Some(root) = cx.root() else {
        return Vec::new();
    };
    let mut cursor = root.walk();
    let mut names: Vec<_> = root
        .named_children(&mut cursor)
        .filter(|node| node.kind() == "method_declaration")
        .filter(|node| child_by_field(*node, "name").is_some_and(|id| text(cx, id) == method))
        .filter_map(|node| receiver_type(cx, node))
        .collect();
    names.sort_unstable();
    names.dedup();
    names
}

fn receiver_name<'s>(cx: &Cx<'_, 's>, receiver: Node<'_>) -> Option<&'s str> {
    if receiver.kind() == "composite_literal" {
        return named_type(cx, receiver);
    }
    if receiver.kind() != "identifier" {
        return None;
    }
    let name = text(cx, receiver);
    for level in cx.levels.iter().rev() {
        let (&scope, previous) = level.split_last()?;
        if let Some(decl) = previous
            .iter()
            .rev()
            .find_map(|&s| declaration(cx, s, name))
        {
            return local_type(cx, decl, name);
        }
        if matches!(
            scope.kind(),
            "func_literal" | "function_declaration" | "method_declaration"
        ) && let Some(param) = parameter(cx, scope, name)
        {
            return named_type(cx, child_by_field(param, "type")?);
        }
    }
    None
}

fn parameter<'t>(cx: &Cx<'_, '_>, scope: Node<'t>, name: &str) -> Option<Node<'t>> {
    for field in ["parameters", "receiver"] {
        let Some(params) = child_by_field(scope, field) else {
            continue;
        };
        let mut cursor = params.walk();
        if let Some(param) = params
            .named_children(&mut cursor)
            .find(|n| declares(cx, *n, name))
        {
            return Some(param);
        }
    }
    None
}

fn declares(cx: &Cx<'_, '_>, node: Node<'_>, name: &str) -> bool {
    node.children_by_field_name("name", &mut node.walk())
        .any(|id| text(cx, id) == name)
}

fn declaration<'t>(cx: &Cx<'_, '_>, node: Node<'t>, name: &str) -> Option<Node<'t>> {
    match node.kind() {
        "var_declaration" => super::stmts::go_var_specs(node)
            .into_iter()
            .find(|decl| declares(cx, *decl, name)),
        "short_var_declaration" | "range_clause" => {
            let left = child_by_field(node, "left")?;
            left.named_children(&mut left.walk())
                .any(|id| id.kind() == "identifier" && text(cx, id) == name)
                .then_some(node)
        }
        _ => None,
    }
}

fn local_type<'s>(cx: &Cx<'_, 's>, decl: Node<'_>, name: &str) -> Option<&'s str> {
    let (index, values) = match decl.kind() {
        "var_spec" => {
            if let Some(ty) = child_by_field(decl, "type") {
                return named_type(cx, ty);
            }
            let index = decl
                .children_by_field_name("name", &mut decl.walk())
                .position(|id| text(cx, id) == name)?;
            (index, child_by_field(decl, "value")?)
        }
        "short_var_declaration" => {
            let left = child_by_field(decl, "left")?;
            let index = left
                .named_children(&mut left.walk())
                .filter(|n| !n.is_extra())
                .position(|id| text(cx, id) == name)?;
            (index, child_by_field(decl, "right")?)
        }
        _ => return None,
    };
    let value = values
        .named_children(&mut values.walk())
        .filter(|n| !n.is_extra())
        .nth(index)?;
    match value.kind() {
        "composite_literal" | "unary_expression" | "type_conversion_expression" => {
            named_type(cx, value)
        }
        _ => None,
    }
}
