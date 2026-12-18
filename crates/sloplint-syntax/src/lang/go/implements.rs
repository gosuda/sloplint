//! Go methods whose names a same-file interface assertion forces.

use std::collections::{HashMap, HashSet};

use tree_sitter::Node;

use super::stmts::go_var_specs;
use crate::hooks::{
    Cx, FileSetKind, child_by_field, first_named_child, first_named_child_matching, named_children,
    text,
};

/// Whether a package-level `var` in this file asserts that the method's
/// receiver type implements a package-level interface of this file whose
/// method set names the method, as `var _ Handler = (*sink)(nil)` does for
/// `(*sink).Handle`. External and predeclared interfaces never count: their
/// method sets are not in the file.
pub(crate) fn implements_local_interface(cx: &Cx<'_, '_>, name_node: Node<'_>) -> bool {
    let at = Some(name_node.start_byte());
    cx.file_names(FileSetKind::Member, || forced_method_names(cx))
        .binary_search_by_key(&at, |name| cx.src.substr_range(name).map(|span| span.start))
        .is_ok()
}

fn forced_method_names<'s>(cx: &Cx<'_, 's>) -> Vec<&'s str> {
    let Some(root) = cx.root() else {
        return Vec::new();
    };
    let decls = named_children(root);
    let mut types = HashMap::new();
    let mut asserted = HashMap::new();
    for decl in &decls {
        match decl.kind() {
            "type_declaration" => record_types(cx, *decl, &mut types),
            "var_declaration" => record_assertions(cx, *decl, &mut asserted),
            _ => {}
        }
    }
    let mut members: HashMap<&str, HashSet<&str>> = HashMap::new();
    let mut forced = Vec::new();
    for method in decls.iter().filter(|d| d.kind() == "method_declaration") {
        let Some(contracts) = receiver_type(cx, *method).and_then(|ty| asserted.get(ty)) else {
            continue;
        };
        let Some(name) = child_by_field(*method, "name").map(|name| text(cx, name)) else {
            continue;
        };
        let required = contracts.iter().any(|contract| {
            members
                .entry(text(cx, *contract))
                .or_insert_with(|| method_set(cx, &types, *contract))
                .contains(name)
        });
        if required {
            forced.push(name);
        }
    }
    forced
}

fn record_types<'t, 's>(cx: &Cx<'_, 's>, decl: Node<'t>, types: &mut HashMap<&'s str, Node<'t>>) {
    for spec in named_children(decl) {
        if !matches!(spec.kind(), "type_spec" | "type_alias") {
            continue;
        }
        if let (Some(name), Some(ty)) = (child_by_field(spec, "name"), child_by_field(spec, "type"))
        {
            types.insert(text(cx, name), ty);
        }
    }
}

fn record_assertions<'t, 's>(
    cx: &Cx<'_, 's>,
    decl: Node<'t>,
    asserted: &mut HashMap<&'s str, Vec<Node<'t>>>,
) {
    for spec in go_var_specs(decl) {
        let (Some(contract), Some(values)) =
            (child_by_field(spec, "type"), child_by_field(spec, "value"))
        else {
            continue;
        };
        for value in named_children(values) {
            if let Some(ty) = named_type(cx, value) {
                asserted.entry(ty).or_default().push(contract);
            }
        }
    }
}

pub(super) fn receiver_type<'s>(cx: &Cx<'_, 's>, method: Node<'_>) -> Option<&'s str> {
    let receiver = child_by_field(method, "receiver")?;
    let parameter = first_named_child_matching(receiver, &["parameter_declaration"])?;
    named_type(cx, child_by_field(parameter, "type")?)
}

/// The type name a receiver type or an initializer names: `T`, `*T`, `T[K]`,
/// `T{}`, `&T{}`, `new(T)`, `T(v)`, or `(*T)(nil)`. Package-level names share
/// one scope, so a name that is also a method receiver denotes that type.
pub(super) fn named_type<'s>(cx: &Cx<'_, 's>, mut node: Node<'_>) -> Option<&'s str> {
    loop {
        node = match node.kind() {
            "identifier" | "type_identifier" => return Some(text(cx, node)),
            "parenthesized_expression" | "parenthesized_type" | "pointer_type" => {
                first_named_child(node)?
            }
            "unary_expression" => pointer_operand(cx, node)?,
            "index_expression" => child_by_field(node, "operand")?,
            "composite_literal"
            | "generic_type"
            | "type_conversion_expression"
            | "type_instantiation_expression" => child_by_field(node, "type")?,
            "call_expression" => converted(cx, node)?,
            _ => return None,
        };
    }
}

fn pointer_operand<'t>(cx: &Cx<'_, '_>, node: Node<'t>) -> Option<Node<'t>> {
    let operator = child_by_field(node, "operator")?;
    if !matches!(text(cx, operator), "*" | "&") {
        return None;
    }
    child_by_field(node, "operand")
}

fn converted<'t>(cx: &Cx<'_, '_>, call: Node<'t>) -> Option<Node<'t>> {
    let function = child_by_field(call, "function")?;
    let arguments = named_children(child_by_field(call, "arguments")?);
    let [argument] = arguments.as_slice() else {
        return None;
    };
    if function.kind() == "identifier" && text(cx, function) == "new" {
        Some(*argument)
    } else {
        Some(function)
    }
}

fn method_set<'t, 's>(
    cx: &Cx<'_, 's>,
    types: &HashMap<&'s str, Node<'t>>,
    contract: Node<'t>,
) -> HashSet<&'s str> {
    let mut names = HashSet::new();
    let mut seen = HashSet::new();
    let mut pending = vec![contract];
    while let Some(node) = pending.pop() {
        match node.kind() {
            "interface_type" => push_elems(cx, node, &mut names, &mut pending),
            "parenthesized_type" => pending.extend(first_named_child(node)),
            "generic_type" => pending.extend(child_by_field(node, "type")),
            "type_identifier" => {
                let name = text(cx, node);
                if seen.insert(name) {
                    pending.extend(types.get(name).copied());
                }
            }
            _ => {}
        }
    }
    names
}

fn push_elems<'t, 's>(
    cx: &Cx<'_, 's>,
    interface: Node<'t>,
    names: &mut HashSet<&'s str>,
    pending: &mut Vec<Node<'t>>,
) {
    for elem in named_children(interface) {
        match elem.kind() {
            "method_elem" => names.extend(child_by_field(elem, "name").map(|name| text(cx, name))),
            "type_elem" => {
                if let [embedded] = named_children(elem).as_slice() {
                    pending.push(*embedded);
                }
            }
            _ => {}
        }
    }
}
