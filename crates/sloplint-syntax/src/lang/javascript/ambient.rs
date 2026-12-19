//! Bindings, writes, and ambient state for JavaScript.

use super::funcs::closure_shadow_params;
use super::items::unwrap_expression;
use super::{first_code, top_level};
use crate::hooks::{
    Cx, FileSetKind, child_by_field, code_children, find_named_child, named_children, pos_of, text,
};
use sloplint_core::facts::{AmbientKind, Pos};
use tree_sitter::Node;

const ENV_OBJECT: &str = "process.env";
const GLOBAL_HOSTS: &[&str] = &["globalThis", "window", "self", "global"];

enum PatternUse {
    Binding,
    Write,
}

pub(crate) fn declared_names<'s>(cx: &Cx<'_, 's>, n: Node<'_>, out: &mut Vec<(&'s str, Pos)>) {
    for declarator in named_children(n) {
        let Some(name) = child_by_field(declarator, "name") else {
            continue;
        };
        if declarator.kind() == "variable_declarator" {
            collect_pattern(cx, name, out);
        }
    }
}

fn collect_pattern<'s>(cx: &Cx<'_, 's>, n: Node<'_>, out: &mut Vec<(&'s str, Pos)>) {
    collect_roots(cx, n, PatternUse::Binding, out);
}

fn collect_roots<'s>(
    cx: &Cx<'_, 's>,
    n: Node<'_>,
    usage: PatternUse,
    out: &mut Vec<(&'s str, Pos)>,
) {
    let mut pending = Vec::new();
    let mut next = Some(n);
    while let Some(node) = next.take().or_else(|| pending.pop()) {
        match node.kind() {
            "identifier" | "shorthand_property_identifier_pattern" => {
                out.push((text(cx, node), pos_of(node)));
            }
            "object_pattern" | "array_pattern" => {
                pending.extend(named_children(node).into_iter().rev());
            }
            "pair_pattern" => next = child_by_field(node, "value"),
            "assignment_pattern" | "object_assignment_pattern" => {
                next = child_by_field(node, "left");
            }
            "rest_pattern" | "parenthesized_expression" => next = first_code(node),
            _ if matches!(usage, PatternUse::Write) => out.extend(write_root(cx, node)),
            _ => {}
        }
    }
}

pub(crate) fn write_root<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> Option<(&'s str, Pos)> {
    let mut current = n;
    loop {
        current = match current.kind() {
            "identifier" | "this" => return Some((text(cx, current), pos_of(current))),
            "member_expression" | "subscript_expression" => child_by_field(current, "object")?,
            "parenthesized_expression" => first_code(current)?,
            _ => return None,
        };
    }
}

pub(crate) fn decl_names_for<'s>(n: Node<'_>, cx: &Cx<'_, 's>, out: &mut Vec<(&'s str, Pos)>) {
    match n.kind() {
        "lexical_declaration" => {
            if child_by_field(n, "kind")
                .is_some_and(|kind| matches!(text(cx, kind), "let" | "const" | "using"))
            {
                declared_names(cx, n, out);
            }
        }
        "variable_declaration" | "using_declaration" => declared_names(cx, n, out),
        "for_in_statement" => for_in_var_names(cx, n, out),
        _ => {}
    }
}

fn for_in_var_names<'s>(cx: &Cx<'_, 's>, n: Node<'_>, out: &mut Vec<(&'s str, Pos)>) {
    if !child_by_field(n, "kind").is_some_and(|kind| text(cx, kind) == "var") {
        return;
    }
    if let Some(left) = child_by_field(n, "left") {
        collect_pattern(cx, left, out);
    }
}

pub(crate) fn pattern_names<'s>(cx: &Cx<'_, 's>, n: Node<'_>, out: &mut Vec<&'s str>) {
    let mut found = Vec::new();
    collect_pattern(cx, n, &mut found);
    out.extend(found.into_iter().map(|(name, _)| name));
}

pub(crate) fn shadow_kind_for(kind: &str) -> bool {
    matches!(
        kind,
        "lexical_declaration" | "using_declaration" | "for_in_statement" | "catch_clause"
    )
}

pub(crate) fn function_body_depth(depth: usize, cx: &Cx<'_, '_>) -> usize {
    let mut parent = depth;
    for ancestor in cx.ancestors() {
        parent = parent.saturating_sub(1);
        if is_fn_like(ancestor.kind()) {
            return parent.saturating_add(1);
        }
    }
    depth.saturating_sub(1)
}

pub(crate) fn shadow_names_for<'s>(n: Node<'_>, cx: &Cx<'_, 's>, out: &mut Vec<&'s str>) {
    if n.kind() == "catch_clause" {
        if let Some(param) = child_by_field(n, "parameter") {
            pattern_names(cx, param, out);
        }
        return;
    }
    if n.kind() == "for_in_statement" {
        shadow_for_in_names(cx, n, out);
        return;
    }
    if is_fn_like(n.kind()) {
        out.extend(closure_shadow_params(cx, n));
        if let Some(body) = child_by_field(n, "body") {
            hoisted_shadows_for(cx, body, out);
        }
        return;
    }
    if n.kind() != "using_declaration"
        && !child_by_field(n, "kind")
            .is_some_and(|kind| matches!(text(cx, kind), "const" | "using"))
    {
        return;
    }
    let mut found = Vec::new();
    declared_names(cx, n, &mut found);
    out.extend(found.into_iter().map(|(name, _)| name));
}

fn shadow_for_in_names<'s>(cx: &Cx<'_, 's>, n: Node<'_>, out: &mut Vec<&'s str>) {
    if child_by_field(n, "kind").is_none_or(|kind| text(cx, kind) == "var") {
        return;
    }
    if let Some(left) = child_by_field(n, "left") {
        pattern_names(cx, left, out);
    }
}

fn write_target(n: Node<'_>) -> Option<Node<'_>> {
    match n.kind() {
        "assignment_expression" | "augmented_assignment_expression" => child_by_field(n, "left"),
        "for_in_statement" if child_by_field(n, "kind").is_none() => child_by_field(n, "left"),
        "update_expression" => child_by_field(n, "argument"),
        _ => None,
    }
}

pub(crate) fn write_roots_for<'s>(n: Node<'_>, cx: &Cx<'_, 's>, out: &mut Vec<(&'s str, Pos)>) {
    if let Some(target) = write_target(n) {
        collect_roots(cx, target, PatternUse::Write, out);
    }
}

fn is_write_target(parent: Node<'_>, child: usize) -> bool {
    let target = match parent.kind() {
        "assignment_pattern" | "object_assignment_pattern" => child_by_field(parent, "left"),
        "pair_pattern" => child_by_field(parent, "value"),
        "array_pattern" | "rest_pattern" => return true,
        _ => write_target(parent),
    };
    target.is_some_and(|target| target.id() == child)
}

fn wraps(parent: Node<'_>, target: usize) -> bool {
    unwrap_expression(parent).is_some_and(|inner| inner.id() == target)
}

fn is_object_of(parent: Node<'_>, child: usize) -> bool {
    matches!(parent.kind(), "member_expression" | "subscript_expression")
        && child_by_field(parent, "object").is_some_and(|object| object.id() == child)
}

fn is_process(cx: &Cx<'_, '_>, n: Node<'_>) -> bool {
    match n.kind() {
        "identifier" => text(cx, n) == "process",
        "member_expression" => {
            child_by_field(n, "property").is_some_and(|property| text(cx, property) == "process")
                && child_by_field(n, "object")
                    .and_then(unwrap_expression)
                    .is_some_and(|host| {
                        host.kind() == "identifier" && GLOBAL_HOSTS.contains(&text(cx, host))
                    })
        }
        _ => false,
    }
}

fn is_env_base(cx: &Cx<'_, '_>, n: Node<'_>) -> bool {
    if n.kind() != "member_expression"
        || !child_by_field(n, "property").is_some_and(|property| text(cx, property) == "env")
    {
        return false;
    }
    let Some(object) = child_by_field(n, "object").and_then(unwrap_expression) else {
        return false;
    };
    match object.kind() {
        "meta_property" => text(cx, object) == "import.meta",
        _ => is_process(cx, object),
    }
}

fn env_rooted(cx: &Cx<'_, '_>, n: Node<'_>) -> bool {
    let mut current = n;
    loop {
        if is_env_base(cx, current) {
            return true;
        }
        if !matches!(current.kind(), "member_expression" | "subscript_expression") {
            return false;
        }
        let Some(object) = child_by_field(current, "object").and_then(unwrap_expression) else {
            return false;
        };
        current = object;
    }
}

fn written(cx: &Cx<'_, '_>, n: Node<'_>) -> bool {
    let mut child = n.id();
    for parent in cx.ancestors() {
        if !wraps(parent, n.id()) {
            return is_write_target(parent, child);
        }
        child = parent.id();
    }
    false
}

fn under_env_store(cx: &Cx<'_, '_>, n: Node<'_>) -> bool {
    let mut target = n.id();
    let mut child = n.id();
    for parent in cx.ancestors() {
        if is_write_target(parent, child) {
            return true;
        }
        if is_object_of(parent, child) {
            target = parent.id();
        } else if !wraps(parent, target) {
            return false;
        }
        child = parent.id();
    }
    false
}

pub(crate) fn push_env_or_store<'s>(
    cx: &Cx<'_, 's>,
    n: Node<'_>,
    out: &mut Vec<(AmbientKind, &'s str, Pos)>,
) {
    if written(cx, n) && env_rooted(cx, n) {
        out.push((AmbientKind::GlobalWrite, ENV_OBJECT, pos_of(n)));
    } else if is_env_base(cx, n) && !under_env_store(cx, n) {
        out.push((AmbientKind::EnvRead, text(cx, n), pos_of(n)));
    }
}

fn file_mutables<'a, 's>(cx: &'a Cx<'_, 's>) -> &'a [&'s str] {
    cx.file_names(FileSetKind::Scope, || {
        let mut out = Vec::new();
        if let Some(root) = cx.root() {
            for stmt in code_children(root) {
                collect_top_mutable(cx, stmt, &mut out);
            }
        }
        out.sort_unstable();
        out.dedup();
        out
    })
}

fn collect_top_mutable<'s>(cx: &Cx<'_, 's>, stmt: Node<'_>, out: &mut Vec<&'s str>) {
    let decl = if stmt.kind() == "export_statement" {
        find_named_child(stmt, |child| {
            child.kind() == "lexical_declaration" || child.kind() == "variable_declaration"
        })
    } else if stmt.kind() == "lexical_declaration" || stmt.kind() == "variable_declaration" {
        Some(stmt)
    } else {
        None
    };
    let Some(decl) = decl else {
        return;
    };
    if decl.kind() == "lexical_declaration"
        && child_by_field(decl, "kind").map(|kind| text(cx, kind)) != Some("let")
    {
        return;
    }
    let mut names = Vec::new();
    declared_names(cx, decl, &mut names);
    out.extend(names.into_iter().map(|(name, _)| name));
}
fn is_file_mutable(cx: &Cx<'_, '_>, name: &str) -> bool {
    file_mutables(cx).binary_search(&name).is_ok()
}

fn is_fn_like(kind: &str) -> bool {
    matches!(
        kind,
        "function_declaration"
            | "generator_function_declaration"
            | "method_definition"
            | "arrow_function"
            | "function_expression"
            | "generator_function"
            | "class_static_block"
    )
}

pub(crate) fn hoisted_shadows_for<'s>(cx: &Cx<'_, 's>, body: Node<'_>, out: &mut Vec<&'s str>) {
    let mut stack = vec![body];
    while let Some(node) = stack.pop() {
        for child in named_children(node) {
            hoist_child(cx, child, &mut stack, out);
        }
    }
}

fn hoist_child<'s, 't>(
    cx: &Cx<'_, 's>,
    child: Node<'t>,
    stack: &mut Vec<Node<'t>>,
    out: &mut Vec<&'s str>,
) {
    if is_fn_like(child.kind()) {
        return;
    }
    if child.kind() == "variable_declaration" {
        let mut found = Vec::new();
        declared_names(cx, child, &mut found);
        out.extend(found.into_iter().map(|(name, _)| name));
        return;
    }
    if child.kind() == "for_in_statement" {
        hoist_for_in(cx, child, out);
    }
    if child.child_count() > 0 {
        stack.push(child);
    }
}

fn hoist_for_in<'s>(cx: &Cx<'_, 's>, n: Node<'_>, out: &mut Vec<&'s str>) {
    if !child_by_field(n, "kind").is_some_and(|kind| text(cx, kind) == "var") {
        return;
    }
    if let Some(left) = child_by_field(n, "left") {
        pattern_names(cx, left, out);
    }
}
fn push_global_write<'s>(
    cx: &Cx<'_, 's>,
    n: Node<'_>,
    in_function: bool,
    out: &mut Vec<(AmbientKind, &'s str, Pos)>,
) {
    if !in_function {
        return;
    }
    let mut names = Vec::new();
    write_roots_for(n, cx, &mut names);
    for (name, pos) in names {
        if is_file_mutable(cx, name) {
            out.push((AmbientKind::GlobalWrite, name, pos));
        }
    }
}

fn push_declaration_global<'s>(
    cx: &Cx<'_, 's>,
    n: Node<'_>,
    in_function: bool,
    out: &mut Vec<(AmbientKind, &'s str, Pos)>,
) {
    if in_function || !top_level(cx) {
        return;
    }
    if n.kind() == "lexical_declaration"
        && child_by_field(n, "kind").map(|kind| text(cx, kind)) != Some("let")
    {
        return;
    }
    let mut names = Vec::new();
    declared_names(cx, n, &mut names);
    out.extend(
        names
            .into_iter()
            .map(|(name, pos)| (AmbientKind::GlobalMutable, name, pos)),
    );
}

pub(crate) fn ambient_sites<'s>(
    cx: &Cx<'_, 's>,
    n: Node<'_>,
    in_function: bool,
    out: &mut Vec<(AmbientKind, &'s str, Pos)>,
) {
    match n.kind() {
        "lexical_declaration" | "variable_declaration" => {
            push_declaration_global(cx, n, in_function, out);
        }
        "member_expression" | "subscript_expression" => push_env_or_store(cx, n, out),
        "assignment_expression"
        | "augmented_assignment_expression"
        | "update_expression"
        | "for_in_statement" => {
            push_global_write(cx, n, in_function, out);
        }
        _ => {}
    }
}
