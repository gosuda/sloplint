use sloplint_core::lang::Lang;
use tree_sitter::Node;

use super::{params::push_params, scope::body_declares};
use crate::hooks::{Cx, DeclPieces, child_by_field, pos_of, text};
use crate::lang::starlark::{load_parts, load_symbol};

pub(in crate::lang) fn shadowed(cx: &Cx<'_, '_>, site: Node<'_>, name: &str) -> bool {
    let mut limit = site.start_byte();
    let mut skip_classes = false;
    for scope in cx.ancestors() {
        match scope.kind() {
            "module" => return binds(cx, scope, name, limit),
            "assignment" | "named_expression" if limit != usize::MAX => limit = scope.start_byte(),
            "function_definition" | "lambda" if in_body(scope, site) => {
                limit = usize::MAX;
                skip_classes = true;
                if cx.lang == Lang::Python && body_declares(cx, scope, "global_statement", name) {
                    return binds(cx, scope, name, site.start_byte())
                        || cx.root().is_some_and(|root| binds(cx, root, name, limit));
                }
                if binds(cx, scope, name, limit) {
                    return true;
                }
            }
            "class_definition" if !skip_classes && in_body(scope, site) => {
                if binds(cx, scope, name, limit) {
                    return true;
                }
                skip_classes = true;
            }
            kind if comprehension(kind) && in_iteration(scope, site) => {
                skip_classes = true;
                if loop_binds(cx, scope, name) {
                    return true;
                }
            }
            _ => {}
        }
    }
    false
}

fn in_iteration(scope: Node<'_>, site: Node<'_>) -> bool {
    let mut cursor = scope.walk();
    scope
        .named_children(&mut cursor)
        .find(|node| node.kind() == "for_in_clause")
        .is_some_and(|first| {
            site.start_byte() < first.start_byte() || site.end_byte() > first.end_byte()
        })
}

fn in_body(scope: Node<'_>, site: Node<'_>) -> bool {
    child_by_field(scope, "body").is_some_and(|body| {
        body.start_byte() <= site.start_byte() && site.end_byte() <= body.end_byte()
    })
}

fn comprehension(kind: &str) -> bool {
    matches!(
        kind,
        "list_comprehension"
            | "dictionary_comprehension"
            | "set_comprehension"
            | "generator_expression"
    )
}

fn loop_binds(cx: &Cx<'_, '_>, scope: Node<'_>, name: &str) -> bool {
    let mut cursor = scope.walk();
    for clause in scope
        .named_children(&mut cursor)
        .filter(|n| n.kind() == "for_in_clause")
    {
        let mut found = false;
        if let Some(target) = child_by_field(clause, "left") {
            target_names(cx, target, |id| found |= name == id);
        }
        if found {
            return true;
        }
    }
    false
}

fn binds(cx: &Cx<'_, '_>, scope: Node<'_>, name: &str, before: usize) -> bool {
    cx.members.decl_pieces(
        scope,
        || declarations(cx, scope),
        |index| {
            let item = |&(start, len, _): &(usize, usize, _)| &cx.src[start..start + len];
            let offset = index.names.partition_point(|binding| item(binding) < name);
            index
                .names
                .get(offset)
                .is_some_and(|binding| item(binding) == name && binding.0 < before)
        },
    )
}

fn declarations(cx: &Cx<'_, '_>, scope: Node<'_>) -> DeclPieces {
    let mut names = Vec::new();
    let mut note = |name: &str, node: Node<'_>| {
        if let Some(range) = cx.src.substr_range(name) {
            names.push((range.start, name.len(), pos_of(node)));
        }
    };
    if let Some(parameters) = child_by_field(scope, "parameters") {
        let mut params = Vec::new();
        push_params(cx, parameters, &mut params);
        for param in params {
            note(param.name, parameters);
        }
    }
    let mut stack = vec![child_by_field(scope, "body").unwrap_or(scope)];
    while let Some(n) = stack.pop() {
        record(cx, n, |name| note(name, n));
        if matches!(
            n.kind(),
            "function_definition" | "lambda" | "class_definition"
        ) {
            continue;
        }
        let mut cursor = n.walk();
        stack.extend(n.named_children(&mut cursor));
    }
    names.sort_unstable_by_key(|&(start, len, _)| (&cx.src[start..start + len], start));
    DeclPieces {
        skipped: false,
        names,
    }
}

fn record<'s>(cx: &Cx<'_, 's>, n: Node<'_>, note: impl FnMut(&'s str)) {
    let target = match n.kind() {
        "assignment" | "augmented_assignment" | "for_statement" => child_by_field(n, "left"),
        "function_definition" | "class_definition" | "named_expression" => {
            child_by_field(n, "name")
        }
        "as_pattern" => child_by_field(n, "alias")
            .or_else(|| n.named_child(1).filter(|id| id.kind() == "identifier")),
        "splat_pattern" => n.named_child(0),
        "dotted_name"
            if n.named_child_count() == 1
                && n.parent().is_some_and(|p| {
                    matches!(
                        p.kind(),
                        "case_pattern" | "keyword_pattern" | "union_pattern"
                    )
                }) =>
        {
            n.named_child(0)
        }
        "import_statement" | "import_from_statement" => return import_names(cx, n, note),
        "call" if cx.lang == Lang::Starlark => return loaded_names(cx, n, note),
        _ => None,
    };
    if let Some(target) = target {
        target_names(cx, target, note);
    }
}

fn loaded_names<'s>(cx: &Cx<'_, 's>, call: Node<'_>, mut note: impl FnMut(&'s str)) {
    let Some((_, args)) = load_parts(cx, call) else {
        return;
    };
    for (name, alias) in args.filter_map(|a| load_symbol(cx, a)) {
        note(alias.unwrap_or(name));
    }
}

pub(super) fn target_names<'s>(cx: &Cx<'_, 's>, target: Node<'_>, mut note: impl FnMut(&'s str)) {
    let mut cursor = target.walk();
    loop {
        let node = cursor.node();
        match node.kind() {
            "identifier" => note(text(cx, node)),
            "attribute" | "subscript" | "call" => {}
            _ if cursor.goto_first_child() => continue,
            _ => {}
        }
        while !cursor.goto_next_sibling() {
            if !cursor.goto_parent() {
                return;
            }
        }
    }
}

fn dynamic_builtin(name: &str) -> bool {
    matches!(
        name,
        "getattr"
            | "setattr"
            | "hasattr"
            | "delattr"
            | "globals"
            | "locals"
            | "__import__"
            | "eval"
            | "exec"
    )
}

fn import_names<'s>(cx: &Cx<'_, 's>, n: Node<'_>, mut note: impl FnMut(&'s str)) {
    let module = child_by_field(n, "module_name");
    let builtin = module.is_some_and(|m| text(cx, m) == "builtins");
    let mut cursor = n.walk();
    for node in n.named_children(&mut cursor) {
        if Some(node) == module {
            continue;
        }
        match node.kind() {
            "aliased_import" => {
                if let Some(alias) = child_by_field(node, "alias")
                    && !(builtin
                        && child_by_field(node, "name")
                            .is_some_and(|original| dynamic_builtin(text(cx, original))))
                {
                    note(text(cx, alias));
                }
            }
            "dotted_name" if !builtin => {
                let path = text(cx, node);
                note(path.split_once('.').map_or(path, |(first, _)| first));
            }
            _ => {}
        }
    }
}
