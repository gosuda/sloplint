use std::borrow::Cow;

use crate::hooks::{Cx, FileSetKind, first_named_child_matching, pos_of, trimmed};
use sloplint_core::facts::{Barrel, Import, ImportKind, ImportScope};
use tree_sitter::Node;

use super::{is_test_path, name_of};

fn module_trivia(n: Node<'_>) -> bool {
    match n.kind() {
        "comment" | "extramodular_text" => true,
        "block_comment" => first_named_child_matching(n, &["pcal_algorithm"]).is_none(),
        _ => false,
    }
}

fn forwarding_extends(module: Node<'_>) -> Option<Node<'_>> {
    if module.kind() != "module" {
        return None;
    }
    let mut extends = None;
    let mut cursor = module.walk();
    for child in module.named_children(&mut cursor) {
        match child.kind() {
            "header_line" | "identifier" | "single_line" | "double_line" => {}
            "extends" => extends = Some(child),
            _ if module_trivia(child) => {}
            _ => return None,
        }
    }
    extends
}

fn file_modules<'s>(cx: &Cx<'_, 's>) -> Vec<&'s str> {
    let mut modules = Vec::new();
    let mut scopes: Vec<_> = cx.root().into_iter().collect();
    while let Some(scope) = scopes.pop() {
        let mut cursor = scope.walk();
        for child in scope.named_children(&mut cursor) {
            if child.kind() == "module"
                && let Some((name, _)) = name_of(cx, child)
            {
                modules.push(name);
                scopes.push(child);
            }
        }
    }
    modules.sort_unstable();
    modules
}

pub(super) fn imports<'s>(n: Node<'_>, cx: &Cx<'_, 's>, out: &mut Vec<Import<'s>>) {
    if !matches!(n.kind(), "extends" | "instance") {
        return;
    }
    let scope = if cx.ancestors().any(|parent| parent.kind() == "let_in") {
        ImportScope::FunctionLocal
    } else {
        ImportScope::Module
    };
    let opens_definitions = n.kind() == "instance"
        && cx
            .parent()
            .is_some_and(|parent| matches!(parent.kind(), "module" | "local_definition"));
    let is_reexport = n.kind() == "extends" && cx.parent().and_then(forwarding_extends).is_some();
    let declared = cx.file_names(FileSetKind::Module, || file_modules(cx));
    let pos = pos_of(n);
    let in_test = is_test_path(cx.path);
    let mut cursor = n.walk();
    for child in n.named_children(&mut cursor) {
        if child.kind() != "identifier_ref" {
            continue;
        }
        let module = trimmed(cx, child);
        let local = declared.binary_search(&module).is_ok()
            && cx.levels.iter().flatten().any(|node| {
                node.kind() == "module" && name_of(cx, *node).is_some_and(|(m, _)| m == module)
            });
        out.push(Import {
            pos,
            module: Cow::Borrowed(module),
            name: module,
            alias: None,
            kind: if opens_definitions && !local {
                ImportKind::Wildcard
            } else {
                ImportKind::Namespace
            },
            scope,
            in_test,
            is_reexport,
            external_root: (!local).then_some(module),
        });
    }
}

pub(super) fn barrel(root: Node<'_>, cx: &Cx<'_, '_>) -> Option<Barrel> {
    let mut cursor = root.walk();
    let mut modules = root
        .named_children(&mut cursor)
        .filter(|n| !module_trivia(*n));
    let module = modules.next()?;
    let extends = forwarding_extends(module)?;
    let (dir, file) = cx.path.split_at(cx.path.rfind('/').map_or(0, |at| at + 1));
    let name = name_of(cx, module)?.0;
    if modules.next().is_some() || file.strip_suffix(".tla")? != name {
        return None;
    }
    let mut targets = Vec::new();
    let mut cursor = extends.walk();
    for child in extends.named_children(&mut cursor) {
        if child.kind() != "identifier_ref" {
            continue;
        }
        let target = trimmed(cx, child);
        if target == name {
            return None;
        }
        targets.push(vec![format!("{dir}{target}.tla")]);
    }
    Some(Barrel { targets })
}
