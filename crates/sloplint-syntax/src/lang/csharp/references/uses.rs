use tree_sitter::Node;

use super::Seg;
use crate::hooks::{Cx, child_by_field, first_named_child_matching, named_children, text, trimmed};

pub(super) fn is_scope_kind(kind: &str) -> bool {
    matches!(
        kind,
        "method_declaration"
            | "constructor_declaration"
            | "local_function_statement"
            | "lambda_expression"
            | "anonymous_method_expression"
            | "accessor_declaration"
            | "operator_declaration"
            | "conversion_operator_declaration"
            | "destructor_declaration"
    )
}

pub(super) fn list_count(n: Node<'_>, list: &str, child: &str) -> u32 {
    let Some(list_node) = first_named_child_matching(n, &[list]) else {
        return 0;
    };
    let mut cursor = list_node.walk();
    u32::try_from(
        list_node
            .named_children(&mut cursor)
            .filter(|c| child.is_empty() || c.kind() == child)
            .count(),
    )
    .unwrap_or(u32::MAX)
}

pub(super) fn ident_of(name: Node<'_>) -> Option<Node<'_>> {
    match name.kind() {
        "identifier" => Some(name),
        "generic_name" => first_named_child_matching(name, &["identifier"]),
        _ => None,
    }
}

fn name_seg<'s>(cx: &Cx<'_, 's>, name: Node<'_>) -> Option<Seg<'s>> {
    let ident = ident_of(name)?;
    let arity = if name.kind() == "generic_name" {
        list_count(name, "type_argument_list", "")
    } else {
        0
    };
    Some((text(cx, ident), arity))
}

pub(super) fn is_extension(cx: &Cx<'_, '_>, n: Node<'_>) -> bool {
    let Some(params) = child_by_field(n, "parameters") else {
        return false;
    };
    named_children(params).into_iter().any(|param| {
        named_children(param)
            .into_iter()
            .any(|c| c.kind() == "modifier" && trimmed(cx, c) == "this")
    })
}

fn param_names<'s>(cx: &Cx<'_, 's>, func: Node<'_>) -> Vec<&'s str> {
    let Some(params) = child_by_field(func, "parameters") else {
        return Vec::new();
    };
    if params.kind() == "identifier" || params.kind() == "implicit_parameter" {
        return vec![text(cx, params)];
    }
    named_children(params)
        .into_iter()
        .filter_map(|param| {
            if param.kind() == "implicit_parameter" {
                Some(text(cx, param))
            } else {
                child_by_field(param, "name").map(|name| text(cx, name))
            }
        })
        .collect()
}

pub(super) fn local_decl_names<'s>(cx: &Cx<'_, 's>, stmt: Node<'_>) -> Vec<&'s str> {
    named_children(stmt)
        .into_iter()
        .filter(|decl| decl.kind() == "variable_declaration")
        .flat_map(|decl| {
            named_children(decl).into_iter().filter_map(|declarator| {
                if declarator.kind() == "variable_declarator" {
                    child_by_field(declarator, "name")
                        .filter(|name| name.kind() == "identifier")
                        .map(|name| text(cx, name))
                } else {
                    None
                }
            })
        })
        .collect()
}

pub(super) fn root_name<'s>(cx: &Cx<'_, 's>, receiver: Node<'_>) -> Option<&'s str> {
    let mut current = receiver;
    loop {
        match current.kind() {
            "identifier" => return Some(text(cx, current)),
            "generic_name" => return name_seg(cx, current).map(|seg| seg.0),
            "member_access_expression" => current = child_by_field(current, "expression")?,
            "qualified_name" => current = child_by_field(current, "qualifier")?,
            _ => return None,
        }
    }
}

pub(super) fn shadow_frame<'s>(
    cx: &Cx<'_, 's>,
    kind: &str,
    node: Node<'_>,
) -> Option<(bool, Vec<&'s str>)> {
    match kind {
        "block" => Some((true, Vec::new())),
        "catch_clause" => Some((
            false,
            child_by_field(node, "declaration")
                .and_then(|decl| child_by_field(decl, "name"))
                .map(|name| text(cx, name))
                .into_iter()
                .collect(),
        )),
        "foreach_statement" => {
            let mut names = Vec::new();
            super::super::shadow::shadow_decl_names(cx, node, &mut names);
            Some((false, names))
        }
        "switch_section" => Some((true, Vec::new())),
        "switch_expression_arm" => Some((false, Vec::new())),
        _ if is_scope_kind(kind) => Some((false, param_names(cx, node))),
        _ => None,
    }
}

pub(super) fn chain_segments<'s>(cx: &Cx<'_, 's>, receiver: Node<'_>) -> Option<Vec<Seg<'s>>> {
    let mut out = Vec::new();
    let mut current = receiver;
    loop {
        match current.kind() {
            "identifier" => {
                out.push((text(cx, current), 0));
                break;
            }
            "generic_name" => {
                out.push(name_seg(cx, current)?);
                break;
            }
            "member_access_expression" => {
                out.push(name_seg(cx, child_by_field(current, "name")?)?);
                current = child_by_field(current, "expression")?;
            }
            "qualified_name" => {
                out.push(name_seg(cx, child_by_field(current, "name")?)?);
                current = child_by_field(current, "qualifier")?;
            }
            _ => return None,
        }
    }
    out.reverse();
    Some(out)
}

pub(super) fn value_use(cx: &Cx<'_, '_>, access: Node<'_>) -> bool {
    let mut current = access;
    while let Some(parent) = current.parent() {
        if parent.kind() == "parenthesized_expression" {
            current = parent;
            continue;
        }
        if parent.kind().contains("nameof") {
            return false;
        }
        if matches!(
            parent.kind(),
            "argument" | "argument_list" | "parenthesized_expression"
        ) {
            let mut anc = parent;
            while matches!(
                anc.kind(),
                "argument" | "argument_list" | "parenthesized_expression"
            ) {
                let Some(up) = anc.parent() else { break };
                if up.kind() == "invocation_expression" {
                    if child_by_field(up, "function")
                        .and_then(ident_of)
                        .is_some_and(|id| text(cx, id) == "nameof")
                    {
                        return false;
                    }
                    break;
                }
                anc = up;
            }
        }
        let is_field =
            |field: &str| child_by_field(parent, field).is_some_and(|n| n.id() == current.id());
        return match parent.kind() {
            "invocation_expression" => !is_field("function"),
            "assignment_expression" => !is_field("left"),
            "member_access_expression" => !is_field("expression"),
            "qualified_name" => !is_field("qualifier"),
            "element_access_expression" | "conditional_access_expression" => {
                !is_field("expression") && !is_field("condition")
            }
            _ => true,
        };
    }
    true
}

fn is_field(parent: Node<'_>, current: Node<'_>, field: &str) -> bool {
    child_by_field(parent, field).is_some_and(|n| n.id() == current.id())
}

pub(super) fn bare_value_use(cx: &Cx<'_, '_>, start: Node<'_>) -> bool {
    let mut current = start;
    while let Some(parent) = current.parent() {
        let kind = parent.kind();
        if kind.contains("nameof")
            || is_field(parent, current, "name")
            || is_field(parent, current, "type")
        {
            return false;
        }
        match kind {
            "member_access_expression"
            | "member_binding"
            | "qualified_name"
            | "conditional_access_expression"
            | "base_list"
            | "type_argument_list"
            | "type_parameter_list"
            | "type_parameter_constraints_clause"
            | "explicit_interface_specifier"
            | "using_directive"
            | "attribute"
            | "attribute_list"
            | "type_parameter"
            | "parameter"
            | "implicit_parameter"
            | "catch_declaration"
            | "labeled_statement"
            | "declaration_pattern"
            | "var_pattern"
            | "recursive_pattern"
            | "tuple_pattern"
            | "constant_pattern"
            | "parenthesized_variable_designation"
            | "is_pattern_expression"
            | "switch_label" => return false,
            "invocation_expression" => {
                if is_field(parent, current, "function") {
                    return false;
                }
                return child_by_field(parent, "function")
                    .and_then(ident_of)
                    .is_none_or(|id| text(cx, id) != "nameof");
            }
            "assignment_expression" => return !is_field(parent, current, "left"),
            "element_access_expression" => return !is_field(parent, current, "expression"),
            "variable_declarator" => return !is_field(parent, current, "name"),
            "lambda_expression" | "anonymous_method_expression" => {
                return is_field(parent, current, "body");
            }
            "switch_expression_arm" => return !is_field(parent, current, "pattern"),
            "parenthesized_expression"
            | "argument"
            | "argument_list"
            | "generic_name"
            | "array_type"
            | "pointer_type"
            | "nullable_type"
            | "tuple_type"
            | "cast_expression"
            | "interpolation"
            | "interpolated_string_expression" => current = parent,
            _ => return true,
        }
    }
    true
}
