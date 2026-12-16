use sloplint_core::facts::{Param, Pos, PrimitiveKind};
use tree_sitter::Node;

use super::field_text;
use crate::hooks::{
    Cx, FileSetKind, child_by_field, first_named_child, first_named_child_matching, first_of_kind,
    has_child_kind, last_segment, named_children, only_named_child_matching, pos_of, strip_quotes,
    text, trimmed,
};

pub(super) mod sorbet;

pub(crate) fn node_id(n: Node<'_>) -> usize {
    n.id()
}
fn bare_call_method<'s>(cx: &Cx<'_, 's>, sib: Node<'_>) -> Option<&'s str> {
    if child_by_field(sib, "receiver").is_some() {
        return None;
    }
    if let Some(list) = first_of_kind(sib, &["argument_list"])
        && list.named_child_count() != 0
    {
        return None;
    }
    field_text(cx, sib, "method")
}
pub(crate) fn wrapped_by_marker<'s>(cx: &Cx<'_, 's>, n: Node<'_>, markers: &[&str]) -> bool {
    let Some(parent) = cx.parent_of(n) else {
        return false;
    };
    if parent.kind() != "argument_list" {
        return false;
    }
    let Some(grand) = cx.parent_of(parent) else {
        return false;
    };
    if grand.kind() != "call" {
        return false;
    }
    field_text(cx, grand, "method").is_some_and(|m| markers.contains(&m))
}
/// Whether a later `def` is reachable from outside; `module_function` gives each
/// later method a public singleton copy.
pub(crate) fn ruby_visibility_marker(cx: &Cx<'_, '_>, sib: Node<'_>) -> Option<bool> {
    let method = match sib.kind() {
        "identifier" => text(cx, sib),
        "call" => bare_call_method(cx, sib)?,
        _ => return None,
    };
    match method {
        "private" => Some(false),
        "protected" | "public" | "module_function" => Some(true),
        _ => None,
    }
}
pub(crate) fn ruby_public(cx: &Cx<'_, '_>, n: Node<'_>) -> bool {
    if let Some(visible) = named_visibility(cx, n) {
        return visible;
    }
    if n.kind() == "singleton_method" {
        return !wrapped_by_marker(cx, n, &["private_class_method"]);
    }
    if wrapped_by_marker(cx, n, &["private"]) {
        return false;
    }
    let Some(container) = cx.parent_of(n) else {
        return true;
    };
    cx.members
        .state_before(container, n, |sib| ruby_visibility_marker(cx, sib))
        .unwrap_or(true)
}
/// Nodes that give `self` a new owner, so a visibility call inside one never
/// reaches a method defined outside it.
const SELF_SCOPES: &[&str] = &[
    "program",
    "class",
    "module",
    "singleton_class",
    "method",
    "singleton_method",
    "block",
    "do_block",
];
/// `marker :name` changes the method that `self` already holds under `name`,
/// so only a call that runs after the definition, under the same `self`, applies.
fn named_visibility(cx: &Cx<'_, '_>, n: Node<'_>) -> Option<bool> {
    let name = field_text(cx, n, "name")?;
    let names = visibility_names(cx);
    let first = names.partition_point(|&listed| listed < name);
    if names.get(first) != Some(&name) {
        return None;
    }
    let scope = cx
        .ancestors()
        .find(|node| SELF_SCOPES.contains(&node.kind()))?;
    let singleton = n.kind() == "singleton_method";
    names[first..]
        .iter()
        .take_while(|&&listed| listed == name)
        .find_map(|listed| {
            let at = cx.src.substr_range(listed)?.start;
            if at < n.end_byte() {
                return None;
            }
            match (singleton, marker_at(cx, scope, at)?) {
                (true, "private_class_method") | (false, "private") => Some(false),
                (true, "public_class_method") | (false, "public" | "protected") => Some(true),
                _ => None,
            }
        })
}
/// The method of the innermost call around byte `at` that shares `scope`'s `self`.
fn marker_at<'s>(cx: &Cx<'_, 's>, scope: Node<'_>, at: usize) -> Option<&'s str> {
    let mut cursor = scope.walk();
    let mut marker = None;
    while cursor.goto_first_child_for_byte(at).is_some() {
        let node = cursor.node();
        if SELF_SCOPES.contains(&node.kind()) {
            return None;
        }
        if node.kind() == "call" {
            marker = field_text(cx, node, "method");
        } else if node.kind() == "assignment" {
            marker = node
                .next_named_sibling()
                .and_then(|call| field_text(cx, call, "method"));
        }
    }
    marker
}
fn visibility_names<'x, 's>(cx: &'x Cx<'_, 's>) -> &'x [&'s str] {
    cx.file_names(FileSetKind::Member, || {
        let mut out = Vec::new();
        let mut stack = Vec::from_iter(cx.root());
        while let Some(node) = stack.pop() {
            if node.kind() == "call" {
                collect_marker_names(cx, node, &mut out);
            }
            stack.extend(named_children(node));
        }
        out.sort();
        out
    })
}
fn collect_marker_names<'s>(cx: &Cx<'_, 's>, node: Node<'_>, out: &mut Vec<&'s str>) {
    if child_by_field(node, "receiver").is_some() {
        return;
    }
    if !matches!(
        field_text(cx, node, "method"),
        Some("private" | "public" | "protected" | "private_class_method" | "public_class_method")
    ) {
        return;
    }
    let Some(list) = first_of_kind(node, &["argument_list"]) else {
        return;
    };
    if let Some(symbol) = assigned_symbol(cx, node, list) {
        out.push(symbol);
        return;
    }
    for arg in named_children(list) {
        let name = match arg.kind() {
            "simple_symbol" => text(cx, arg).strip_prefix(':').unwrap_or(""),
            "string" => strip_quotes(text(cx, arg)),
            _ => continue,
        };
        if !name.is_empty() {
            out.push(name);
        }
    }
}
fn assigned_symbol<'s>(cx: &Cx<'_, 's>, call: Node<'_>, list: Node<'_>) -> Option<&'s str> {
    let variable =
        only_named_child_matching(list, |_| true).filter(|arg| arg.kind() == "identifier")?;
    let assignment = call
        .prev_named_sibling()
        .filter(|a| a.kind() == "assignment")?;
    let left = child_by_field(assignment, "left")?;
    if left.kind() != "identifier" || text(cx, left) != text(cx, variable) {
        return None;
    }
    let symbol =
        child_by_field(assignment, "right").filter(|value| value.kind() == "simple_symbol")?;
    text(cx, symbol).strip_prefix(':')
}
pub(crate) fn is_protocol_method(name: &str) -> bool {
    matches!(
        name,
        "initialize"
            | "to_s"
            | "inspect"
            | "hash"
            | "=="
            | "method_missing"
            | "respond_to_missing?"
    )
}
pub(crate) fn superclass_name<'s>(cx: &Cx<'_, 's>, class: Node<'_>) -> Option<(&'s str, Pos)> {
    let sup = child_by_field(class, "superclass")?;
    let base = first_named_child(sup)?;
    Some((last_segment(text(cx, base), &["::"]), pos_of(sup)))
}
pub(crate) fn ruby_in_test_class<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> bool {
    let mut current = cx.parent_of(n);
    while let Some(parent) = current {
        if parent.kind() == "class" {
            return superclass_name(cx, parent)
                .is_some_and(|(name, _)| matches!(name, "Test" | "TestCase"));
        }
        current = cx.parent_of(parent);
    }
    false
}
pub(crate) fn push_plain_param<'s>(cx: &Cx<'_, 's>, child: Node<'_>, out: &mut Vec<Param<'s>>) {
    let name = field_text(cx, child, "name").unwrap_or_else(|| text(cx, child));
    out.push(Param {
        name,
        ty: None,
        primitive_kind: PrimitiveKind::Other,
        has_default: false,
        bool_default: false,
        keyword_only: false,
        is_variadic: false,
    });
}
fn push_optional_param<'s>(cx: &Cx<'_, 's>, child: Node<'_>, out: &mut Vec<Param<'s>>) {
    push_named_default_param(cx, child, out, false);
}
fn push_keyword_param<'s>(cx: &Cx<'_, 's>, child: Node<'_>, out: &mut Vec<Param<'s>>) {
    push_named_default_param(cx, child, out, true);
}
fn push_named_default_param<'s>(
    cx: &Cx<'_, 's>,
    child: Node<'_>,
    out: &mut Vec<Param<'s>>,
    keyword_only: bool,
) {
    let name = field_text(cx, child, "name").unwrap_or("");
    let value = child_by_field(child, "value");
    let flag = value.is_some_and(|v| {
        let default = trimmed(cx, v);
        default == "true" || default == "false"
    });
    out.push(Param {
        name,
        ty: None,
        primitive_kind: if flag {
            PrimitiveKind::Bool
        } else {
            PrimitiveKind::Other
        },
        has_default: value.is_some(),
        bool_default: flag,
        keyword_only,
        is_variadic: false,
    });
}
pub(crate) fn ruby_params<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> Vec<Param<'s>> {
    let mut out = Vec::new();
    let params = first_named_child_matching(n, &["method_parameters"]);
    let Some(params) = params else {
        return out;
    };
    let mut cursor = params.walk();
    for child in params.named_children(&mut cursor) {
        match child.kind() {
            "comment" => continue,
            "optional_parameter" => {
                push_optional_param(cx, child, &mut out);
            }
            "keyword_parameter" => {
                push_keyword_param(cx, child, &mut out);
            }
            "splat_parameter" => {
                out.push(Param {
                    name: field_text(cx, child, "name").unwrap_or_else(|| text(cx, child)),
                    ty: None,
                    primitive_kind: PrimitiveKind::Other,
                    has_default: false,
                    bool_default: false,
                    keyword_only: false,
                    is_variadic: true,
                });
            }
            "hash_splat_parameter" | "block_parameter" => {}
            _ => push_plain_param(cx, child, &mut out),
        }
    }
    sorbet::annotate(cx, n, params, &mut out);
    out
}
pub(crate) fn ruby_sole_call(n: Node<'_>) -> Option<usize> {
    let body = child_by_field(n, "body")?;
    if body.kind() == "rescue_modifier" {
        return None;
    }
    let mut stmt = if body.kind() == "body_statement" {
        only_named_child_matching(body, |c| c.kind() != "comment")?
    } else {
        body
    };
    if stmt.kind() == "return" {
        stmt = only_named_child_matching(stmt, |_| true)?;
    }
    if stmt.kind() != "call" {
        return None;
    }
    if has_child_kind(stmt, "block") || has_child_kind(stmt, "do_block") {
        return None;
    }
    Some(node_id(stmt))
}
