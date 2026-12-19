use std::collections::HashSet;

use sloplint_core::facts::{AmbientKind, Pos};
use tree_sitter::Node;

use crate::hooks::{
    Cx, DeclPieces, FileSetKind, child_by_field, ident_root, named_children, pos_of, text,
};

use super::{is_top_level_statement, load_parts, load_symbol, params};

pub(super) fn emit<'s>(
    cx: &Cx<'_, 's>,
    n: Node<'_>,
    in_function: bool,
    out: &mut Vec<(AmbientKind, &'s str, Pos)>,
) {
    if in_function {
        write_sites(cx, n, out);
        return;
    }
    if let Some((name, pos)) = container_decl(cx, n)
        && is_top_level_statement(cx)
        && container_names(cx).binary_search(&name).is_ok()
    {
        out.push((AmbientKind::GlobalMutable, name, pos));
    }
}

fn write_sites<'s>(cx: &Cx<'_, 's>, n: Node<'_>, out: &mut Vec<(AmbientKind, &'s str, Pos)>) {
    let targets: Vec<Node<'_>> = match n.kind() {
        "assignment" => child_by_field(n, "left").map_or_else(Vec::new, write_targets),
        "augmented_assignment" => child_by_field(n, "left")
            .filter(|left| left.kind() == "subscript")
            .into_iter()
            .collect(),
        _ => return,
    };
    for target in targets
        .into_iter()
        .filter(|target| target.kind() == "subscript")
    {
        let Some((name, pos)) = ident_root(cx, target, &["object", "value"]) else {
            continue;
        };
        if name != "_"
            && container_names(cx).binary_search(&name).is_ok()
            && evaluation_write(cx, n, name)
        {
            out.push((AmbientKind::GlobalWrite, name, pos));
        }
    }
}

pub(super) fn write_targets(left: Node<'_>) -> Vec<Node<'_>> {
    match left.kind() {
        "attribute" | "subscript" => vec![left],
        "pattern_list" | "tuple_pattern" | "list_pattern" => named_children(left)
            .into_iter()
            .filter(|c| matches!(c.kind(), "attribute" | "subscript"))
            .collect(),
        _ => Vec::new(),
    }
}

fn container_decl<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> Option<(&'s str, Pos)> {
    if n.kind() != "assignment" {
        return None;
    }
    let left = child_by_field(n, "left")?;
    let right = child_by_field(n, "right")?;
    let is_container = matches!(right.kind(), "dictionary" | "list" | "set");
    (left.kind() == "identifier" && is_container).then(|| (text(cx, left), pos_of(left)))
}

fn top_expression(statement: Node<'_>) -> Node<'_> {
    if statement.kind() == "expression_statement" {
        statement.named_child(0).unwrap_or(statement)
    } else {
        statement
    }
}

fn target_names<'s>(cx: &Cx<'_, 's>, target: Node<'_>, out: &mut Vec<&'s str>) {
    let mut pending = vec![target];
    while let Some(node) = pending.pop() {
        match node.kind() {
            "identifier" => out.push(text(cx, node)),
            "attribute" | "subscript" | "call" => {}
            _ => pending.extend(named_children(node)),
        }
    }
}

fn mark_bound<'s>(name: &'s str, bound: &mut HashSet<&'s str>, containers: &mut HashSet<&'s str>) {
    containers.remove(name);
    bound.insert(name);
}

fn conditional_targets<'s>(
    cx: &Cx<'_, 's>,
    expr: Node<'_>,
    bound: &mut HashSet<&'s str>,
    containers: &mut HashSet<&'s str>,
) {
    let mut pending = vec![expr];
    while let Some(node) = pending.pop() {
        match node.kind() {
            "function_definition" | "lambda" => {}
            "assignment" | "augmented_assignment" | "for_statement" => {
                if let Some(left) = child_by_field(node, "left") {
                    let mut names = Vec::new();
                    target_names(cx, left, &mut names);
                    for name in names {
                        mark_bound(name, bound, containers);
                    }
                }
                pending.extend(named_children(node));
            }
            _ => pending.extend(named_children(node)),
        }
    }
}

fn container_names<'a, 's>(cx: &'a Cx<'_, 's>) -> &'a [&'s str] {
    cx.file_names(FileSetKind::Scope, || {
        let Some(root) = cx.root() else {
            return Vec::new();
        };
        let mut bound: HashSet<&'s str> = HashSet::new();
        let mut containers: HashSet<&'s str> = HashSet::new();
        for statement in named_children(root) {
            let expr = top_expression(statement);
            match expr.kind() {
                "assignment" => {
                    let Some(left) = child_by_field(expr, "left") else {
                        continue;
                    };
                    let mut names = Vec::new();
                    target_names(cx, left, &mut names);
                    let fresh = names.iter().all(|name| !bound.contains(name));
                    for name in names {
                        mark_bound(name, &mut bound, &mut containers);
                    }
                    if fresh && let Some((name, _)) = container_decl(cx, expr) {
                        containers.insert(name);
                    }
                }
                "augmented_assignment" | "for_statement" => {
                    let Some(left) = child_by_field(expr, "left") else {
                        continue;
                    };
                    let mut names = Vec::new();
                    target_names(cx, left, &mut names);
                    for name in names {
                        mark_bound(name, &mut bound, &mut containers);
                    }
                }
                "call" => {
                    if let Some((_, args)) = load_parts(cx, expr) {
                        for (name, alias) in args.filter_map(|arg| load_symbol(cx, arg)) {
                            mark_bound(alias.unwrap_or(name), &mut bound, &mut containers);
                        }
                    }
                }
                "function_definition" => {
                    if let Some(name_node) = child_by_field(expr, "name") {
                        mark_bound(text(cx, name_node), &mut bound, &mut containers);
                    }
                }
                "if_statement" => {
                    conditional_targets(cx, expr, &mut bound, &mut containers);
                }
                _ => {}
            }
        }
        let mut names: Vec<_> = containers.into_iter().collect();
        names.sort_unstable();
        names
    })
}

fn call_name<'s>(cx: &Cx<'_, 's>, call: Node<'_>) -> Option<&'s str> {
    let callee = child_by_field(call, "function")?;
    (callee.kind() == "identifier").then(|| text(cx, callee))
}

fn def_index(callable: &[(&str, Node<'_>, usize)], name: &str) -> Option<usize> {
    callable
        .iter()
        .find(|(held, _, _)| *held == name)
        .map(|(_, _, index)| *index)
}

fn call_names<'s>(cx: &Cx<'_, 's>, root: Node<'_>) -> Vec<&'s str> {
    let mut names = Vec::new();
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        if matches!(node.kind(), "function_definition" | "lambda") {
            if let Some(parameters) = child_by_field(node, "parameters") {
                let mut cursor = parameters.walk();
                stack.extend(
                    parameters
                        .named_children(&mut cursor)
                        .filter_map(|p| child_by_field(p, "value")),
                );
            }
            continue;
        }
        if node.kind() == "call"
            && let Some(callee) = call_name(cx, node)
        {
            names.push(callee);
        }
        let mut cursor = node.walk();
        stack.extend(node.named_children(&mut cursor));
    }
    names
}

fn load_called<'a, 's>(cx: &'a Cx<'_, 's>) -> &'a [&'s str] {
    cx.file_names(FileSetKind::Type, || {
        let Some(root) = cx.root() else {
            return Vec::new();
        };
        let statements = named_children(root);
        let mut defs: Vec<(&'s str, Node<'_>, usize)> = Vec::new();
        let mut bound: Vec<&'s str> = Vec::new();
        for (index, statement) in statements.iter().enumerate() {
            let expr = top_expression(*statement);
            match expr.kind() {
                "function_definition" => {
                    if let Some(name_node) = child_by_field(expr, "name") {
                        defs.push((text(cx, name_node), expr, index));
                    }
                }
                "assignment" | "augmented_assignment" | "for_statement" => {
                    if let Some(left) = child_by_field(expr, "left") {
                        let mut names = Vec::new();
                        target_names(cx, left, &mut names);
                        for name in names {
                            if !bound.contains(&name) {
                                bound.push(name);
                            }
                        }
                    }
                }
                "call" => {
                    if let Some((_, args)) = load_parts(cx, expr) {
                        for (name, alias) in args.filter_map(|arg| load_symbol(cx, arg)) {
                            let loaded = alias.unwrap_or(name);
                            if !bound.contains(&loaded) {
                                bound.push(loaded);
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        let callable: Vec<(&'s str, Node<'_>, usize)> = defs
            .iter()
            .copied()
            .filter(|(name, _, _)| {
                !bound.contains(name)
                    && defs.iter().filter(|(other, _, _)| other == name).count() == 1
            })
            .collect();
        let mut reached: Vec<(&'s str, usize)> = Vec::new();
        let mut pending: Vec<(&'s str, usize)> = Vec::new();
        for (index, statement) in statements.iter().enumerate() {
            for callee in call_names(cx, *statement) {
                if def_index(&callable, callee).is_some_and(|def_at| def_at < index)
                    && !reached.contains(&(callee, index))
                {
                    reached.push((callee, index));
                    pending.push((callee, index));
                }
            }
        }
        while let Some((name, seed)) = pending.pop() {
            let Some(func) = callable
                .iter()
                .find(|(held, _, _)| *held == name)
                .map(|(_, node, _)| *node)
            else {
                continue;
            };
            let Some(body) = child_by_field(func, "body") else {
                continue;
            };
            for callee in call_names(cx, body) {
                if def_index(&callable, callee).is_some_and(|def_at| def_at < seed)
                    && !function_binds(cx, func, callee)
                    && !reached.contains(&(callee, seed))
                {
                    reached.push((callee, seed));
                    pending.push((callee, seed));
                }
            }
        }
        let mut names: Vec<&'s str> = reached.into_iter().map(|(name, _)| name).collect();
        names.sort_unstable();
        names.dedup();
        names
    })
}

fn is_comprehension(kind: &str) -> bool {
    matches!(
        kind,
        "list_comprehension" | "dictionary_comprehension" | "set_comprehension"
    )
}

fn comprehension_binds(cx: &Cx<'_, '_>, scope: Node<'_>, site: Node<'_>, name: &str) -> bool {
    let clauses: Vec<Node<'_>> = named_children(scope)
        .into_iter()
        .filter(|node| node.kind() == "for_in_clause")
        .collect();
    let Some(first) = clauses.first() else {
        return false;
    };
    if !(site.start_byte() < first.start_byte() || site.end_byte() > first.end_byte()) {
        return false;
    }
    clauses.iter().any(|clause| {
        child_by_field(*clause, "left").is_some_and(|left| {
            let mut names = Vec::new();
            target_names(cx, left, &mut names);
            names.contains(&name)
        })
    })
}

fn evaluation_write(cx: &Cx<'_, '_>, n: Node<'_>, name: &str) -> bool {
    let ancestors: Vec<Node<'_>> = cx.ancestors().collect();
    let mut func = None;
    for ancestor in &ancestors {
        match ancestor.kind() {
            "lambda" => return false,
            "function_definition" => {
                func = Some(*ancestor);
                break;
            }
            "for_in_clause" => {
                if let Some(left) = child_by_field(*ancestor, "left") {
                    let mut names = Vec::new();
                    target_names(cx, left, &mut names);
                    if names.contains(&name) {
                        return false;
                    }
                }
            }
            kind if is_comprehension(kind) && comprehension_binds(cx, *ancestor, n, name) => {
                return false;
            }
            _ => {}
        }
    }
    let Some(func) = func else {
        return false;
    };
    let Some(at) = ancestors
        .iter()
        .position(|ancestor| ancestor.id() == func.id())
    else {
        return false;
    };
    if ancestors[at + 1..]
        .iter()
        .any(|ancestor| matches!(ancestor.kind(), "function_definition" | "lambda"))
    {
        return false;
    }
    let Some(name_node) = child_by_field(func, "name") else {
        return false;
    };
    load_called(cx).contains(&text(cx, name_node)) && !function_binds(cx, func, name)
}

fn push_name_slice(
    cx: &Cx<'_, '_>,
    names: &mut Vec<(usize, usize, Pos)>,
    value: &str,
    at: Node<'_>,
) {
    if let Some(range) = cx.src.substr_range(value) {
        names.push((range.start, value.len(), pos_of(at)));
    }
}

fn push_target_names(cx: &Cx<'_, '_>, target: Node<'_>, names: &mut Vec<(usize, usize, Pos)>) {
    let mut pending = vec![target];
    while let Some(node) = pending.pop() {
        match node.kind() {
            "identifier" => push_name_slice(cx, names, text(cx, node), node),
            "attribute" | "subscript" | "call" => {}
            _ => pending.extend(named_children(node)),
        }
    }
}

fn function_binds(cx: &Cx<'_, '_>, func: Node<'_>, name: &str) -> bool {
    let held = |pieces: &DeclPieces| {
        pieces
            .names
            .iter()
            .any(|&(start, len, _)| &cx.src[start..start + len] == name)
    };
    match child_by_field(func, "parameters") {
        Some(key) => cx.members.decl_pieces(key, || bound_names(cx, func), held),
        None => held(&bound_names(cx, func)),
    }
}

fn bound_names(cx: &Cx<'_, '_>, func: Node<'_>) -> DeclPieces {
    let mut names: Vec<(usize, usize, Pos)> = Vec::new();
    for param in params(cx, func) {
        push_name_slice(cx, &mut names, param.name, func);
    }
    let mut pending: Vec<Node<'_>> = child_by_field(func, "body").into_iter().collect();
    while let Some(node) = pending.pop() {
        match node.kind() {
            "assignment" | "augmented_assignment" | "for_statement" => {
                if let Some(left) = child_by_field(node, "left") {
                    push_target_names(cx, left, &mut names);
                }
                pending.extend(named_children(node));
            }
            "function_definition" => {
                if let Some(name_node) = child_by_field(node, "name") {
                    push_name_slice(cx, &mut names, text(cx, name_node), name_node);
                }
            }
            "lambda" => {}
            _ => pending.extend(named_children(node)),
        }
    }
    DeclPieces {
        skipped: false,
        names,
    }
}
