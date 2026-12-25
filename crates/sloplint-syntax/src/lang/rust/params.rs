use sloplint_core::facts::{Param, Pos, PrimitiveKind};
use tree_sitter::Node;

use super::boundary::resolves_to_bool;
use super::identifier;
use crate::hooks::{Cx, child_by_field, has_child_kind, named_children, pos_of, text};
use crate::shadow::MatchStep;

pub(super) fn push_ident_tree<'a>(root: Node<'a>, out: &mut Vec<Node<'a>>) {
    let mut stack = vec![root];
    while let Some(cur) = stack.pop() {
        if cur.kind() == "identifier" || cur.kind() == "shorthand_field_identifier" {
            out.push(cur);
        } else {
            push_pattern_kids(cur, &mut stack);
        }
    }
}

fn is_pat_binding(name: &str) -> bool {
    name.chars()
        .next()
        .is_none_or(|first| !first.is_ascii_uppercase())
}

fn push_pattern_kids<'a>(cur: Node<'a>, stack: &mut Vec<Node<'a>>) {
    if cur.kind() == "scoped_identifier" {
        return;
    }
    if cur.kind() == "tuple_struct_pattern" || cur.kind() == "struct_pattern" {
        let skip = child_by_field(cur, "type").map(|node| node.id());
        for child in named_children(cur) {
            if skip.is_some_and(|id| id == child.id()) {
                continue;
            }
            stack.push(child);
        }
        return;
    }
    stack.extend(named_children(cur));
}

fn strip_ref_prefix(rest: &str) -> Option<&str> {
    rest.strip_prefix('&').map(|s| s.trim_start())
}

fn strip_mut_keyword(rest: &str) -> Option<&str> {
    let after = rest.strip_prefix("mut")?;
    if after.is_empty() {
        return Some("");
    }
    after
        .starts_with(char::is_whitespace)
        .then(|| after.trim_start())
}

fn strip_lifetime(rest: &str) -> Option<&str> {
    let body = rest.strip_prefix('\'')?;
    let end = body.find(char::is_whitespace)?;
    Some(body[end..].trim_start())
}

fn strip_known_prefix<'a>(rest: &'a str, prefixes: &[&str]) -> &'a str {
    for prefix in prefixes {
        if let Some(inner) = rest.strip_prefix(prefix) {
            return inner;
        }
    }
    rest
}

pub(super) fn primitive_kind_of(ty: Option<&str>) -> PrimitiveKind {
    let mut rest = ty.map_or("", |t| t.trim());
    loop {
        let before = rest;
        if let Some(inner) = strip_ref_prefix(rest) {
            rest = inner;
        } else if let Some(inner) = strip_lifetime(rest) {
            rest = inner;
        } else if let Some(inner) = strip_mut_keyword(rest) {
            rest = inner;
        }
        if rest == before {
            break;
        }
    }
    rest = strip_known_prefix(rest, &["::"]);
    rest = strip_known_prefix(rest, &["std::", "core::", "alloc::"]);
    rest = strip_known_prefix(rest, &["primitive::", "string::"]);
    match rest {
        "bool" => PrimitiveKind::Bool,
        "str" | "String" => PrimitiveKind::Str,
        "i8" | "i16" | "i32" | "i64" | "i128" | "isize" | "u8" | "u16" | "u32" | "u64" | "u128"
        | "usize" => PrimitiveKind::Int,
        "f32" | "f64" => PrimitiveKind::Float,
        _ => PrimitiveKind::Other,
    }
}

fn typed_param<'s>(name: &'s str, ty: Option<&'s str>, kind: PrimitiveKind) -> Param<'s> {
    Param {
        name,
        ty,
        primitive_kind: kind,
        has_default: false,
        bool_default: false,
        keyword_only: false,
        is_variadic: false,
    }
}

fn push_pattern_params<'s>(
    cx: &Cx<'_, 's>,
    pattern: Node<'_>,
    ty: Option<&'s str>,
    kind: PrimitiveKind,
    out: &mut Vec<Param<'s>>,
) {
    let mut ids = Vec::new();
    push_ident_tree(pattern, &mut ids);
    if ids.is_empty() {
        out.push(typed_param("", ty, kind));
    }
    for id in ids {
        out.push(typed_param(identifier(text(cx, id)), ty, kind));
    }
}

pub(super) fn rust_params<'s>(cx: &Cx<'_, 's>, n: Node<'_>, out: &mut Vec<Param<'s>>) {
    let Some(list) = child_by_field(n, "parameters") else {
        return;
    };
    for child in named_children(list) {
        if child.kind() != "parameter" {
            continue;
        }
        let Some(pattern) = child_by_field(child, "pattern") else {
            continue;
        };
        let node = child_by_field(child, "type");
        let ty = node.map(|t| text(cx, t));
        let mut kind = primitive_kind_of(ty);
        if matches!(kind, PrimitiveKind::Other)
            && let Some(node) = node
            && resolves_to_bool(cx, n, node)
        {
            kind = PrimitiveKind::Bool;
        }
        push_pattern_params(cx, pattern, ty, kind, out);
    }
}

pub(super) fn closure_params<'s>(cx: &Cx<'_, 's>, n: Node<'_>, out: &mut Vec<Param<'s>>) {
    let Some(list) = child_by_field(n, "parameters") else {
        return;
    };
    for child in named_children(list) {
        if child.kind() == "parameter" {
            let Some(pattern) = child_by_field(child, "pattern") else {
                continue;
            };
            let ty = child_by_field(child, "type").map(|t| text(cx, t));
            push_pattern_params(cx, pattern, ty, primitive_kind_of(ty), out);
        } else if child.kind() != "attribute_item" {
            push_pattern_params(cx, child, None, primitive_kind_of(None), out);
        }
    }
}

pub(super) fn decl_names<'s>(n: Node<'_>, cx: &Cx<'_, 's>, out: &mut Vec<(&'s str, Pos)>) {
    match n.kind() {
        "let_declaration" => {
            let Some(pat) = child_by_field(n, "pattern") else {
                return;
            };
            let mut found = Vec::new();
            push_ident_tree(pat, &mut found);
            let mutable = has_child_kind(n, "mutable_specifier");
            for id in found {
                let name = identifier(text(cx, id));
                if is_pat_binding(name)
                    || mutable
                    || id
                        .parent()
                        .is_some_and(|p| has_child_kind(p, "mutable_specifier"))
                {
                    out.push((name, pos_of(id)));
                }
            }
        }
        "for_expression" => {
            if let Some(pat) = child_by_field(n, "pattern") {
                push_flow_binder_names(cx, pat, out);
            }
        }
        "let_condition" => {
            if let Some(pat) = child_by_field(n, "pattern") {
                push_flow_binder_names(cx, pat, out);
            }
        }
        "match_pattern" => {
            let guard = child_by_field(n, "condition").map(|node| node.id());
            for child in named_children(n) {
                if guard.is_some_and(|id| id == child.id()) {
                    continue;
                }
                push_flow_binder_names(cx, child, out);
            }
        }
        _ => {}
    }
}

pub(super) fn decl_scope_parent(depth: usize, node: Node<'_>) -> usize {
    if node.kind() == "match_arm" {
        depth
    } else {
        depth.saturating_sub(1)
    }
}

pub(super) fn match_step(node: Node<'_>, cx: &Cx<'_, '_>) -> Option<MatchStep> {
    let parent = cx.parent_of(node)?;
    let is_field =
        |field| child_by_field(parent, field).is_some_and(|child| child.id() == node.id());
    match (node.kind(), parent.kind()) {
        ("let_condition", _) => {
            let mut cur = parent;
            let mut owner = 1;
            while cur.kind() == "let_chain" {
                cur = cx.parent_of(cur)?;
                owner += 1;
            }
            matches!(cur.kind(), "if_expression" | "while_expression")
                .then_some(MatchStep::Publish { holder: 0, owner })
        }
        ("block", "if_expression") if is_field("consequence") => Some(MatchStep::Close),
        (_, "for_expression") if is_field("value") => Some(MatchStep::Publish {
            holder: 1,
            owner: 1,
        }),
        _ => None,
    }
}

pub(super) fn shadow_decl_kind(kind: &str) -> bool {
    kind == "match_arm"
}

pub(super) fn shadow_names<'s>(n: Node<'_>, cx: &Cx<'_, 's>, out: &mut Vec<&'s str>) {
    match n.kind() {
        "for_expression" => {
            if let Some(pat) = child_by_field(n, "pattern") {
                push_shadow_pattern_names(cx, pat, out);
            }
        }
        "let_condition" => {
            if let Some(pat) = child_by_field(n, "pattern") {
                push_shadow_pattern_names(cx, pat, out);
            }
        }
        "match_arm" => {
            if let Some(pat) = child_by_field(n, "pattern") {
                push_shadow_arm_names(cx, pat, out);
            }
        }
        _ => {}
    }
}

fn push_flow_binder_names<'s>(cx: &Cx<'_, 's>, root: Node<'_>, out: &mut Vec<(&'s str, Pos)>) {
    let mut stack = vec![root];
    while let Some(cur) = stack.pop() {
        if cur.kind() == "mut_pattern"
            || cur.kind() == "field_pattern" && has_child_kind(cur, "mutable_specifier")
        {
            let mut found = Vec::new();
            push_ident_tree(cur, &mut found);
            for id in found {
                out.push((identifier(text(cx, id)), pos_of(id)));
            }
        } else {
            push_pattern_kids(cur, &mut stack);
        }
    }
}

fn push_shadow_pattern_names<'s>(cx: &Cx<'_, 's>, root: Node<'_>, out: &mut Vec<&'s str>) {
    let mut stack = vec![root];
    while let Some(cur) = stack.pop() {
        if cur.kind() == "mut_pattern"
            || cur.kind() == "field_pattern" && has_child_kind(cur, "mutable_specifier")
        {
            continue;
        }
        if cur.kind() == "identifier" || cur.kind() == "shorthand_field_identifier" {
            let name = identifier(text(cx, cur));
            if is_pat_binding(name) {
                out.push(name);
            }
        } else {
            push_pattern_kids(cur, &mut stack);
        }
    }
}

fn push_shadow_arm_names<'s>(cx: &Cx<'_, 's>, pat: Node<'_>, out: &mut Vec<&'s str>) {
    let guard = child_by_field(pat, "condition").map(|node| node.id());
    for child in named_children(pat) {
        if guard.is_some_and(|id| id == child.id()) {
            continue;
        }
        push_shadow_pattern_names(cx, child, out);
    }
}
