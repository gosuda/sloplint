use std::borrow::Cow;

use sloplint_core::facts::{Barrel, Import, ImportKind, ImportScope, Pos};
use tree_sitter::Node;

use crate::hooks::{
    Cx, child_by_field, first_named_child_matching, has_child_kind, only_named_child_matching,
    pos_of, text,
};

use super::calls::{decl_value, is_import_builtin};
use super::funcs::has_pub;
use super::zig_executable;

pub(super) fn literal_import<'s>(cx: &Cx<'_, 's>, builtin: Node<'_>) -> Option<(&'s str, Pos)> {
    if builtin.kind() != "builtin_function" || !is_import_builtin(cx, builtin) {
        return None;
    }
    let args = first_named_child_matching(builtin, &["arguments"])?;
    let literal = only_named_child_matching(args, zig_executable)?;
    if literal.kind() != "string" {
        return None;
    }
    let content = only_named_child_matching(literal, |_| true)?;
    (content.kind() == "string_content").then(|| (text(cx, content), pos_of(literal)))
}

fn external_root(module: &str) -> Option<&str> {
    if matches!(module, "std" | "builtin" | "root")
        || module.ends_with(".zig")
        || module.ends_with(".zon")
    {
        return None;
    }
    Some(module)
}

fn forwarded<'s>(cx: &Cx<'_, 's>, decl: Node<'_>) -> Option<&'s str> {
    if decl.kind() != "variable_declaration" || !has_child_kind(decl, "const") {
        return None;
    }
    let value = decl_value(decl)?;
    let builtin = match value.kind() {
        "field_expression" => child_by_field(value, "object")?,
        _ => value,
    };
    literal_import(cx, builtin).map(|(module, _)| module)
}

fn bind_import<'s>(cx: &Cx<'_, 's>, builtin: Node<'_>, import: &mut Import<'s>) {
    let Some(parent) = cx.parent() else { return };
    if parent.kind() == "using_namespace_declaration" {
        import.pos = pos_of(parent);
        import.kind = ImportKind::Wildcard;
        import.is_reexport = has_pub(parent);
        return;
    }
    let member = child_by_field(parent, "object")
        .filter(|object| parent.kind() == "field_expression" && object.id() == builtin.id())
        .and_then(|_| child_by_field(parent, "member"));
    let (decl, value) = match member {
        Some(_) => (cx.parent_of(parent), parent.id()),
        None => (Some(parent), builtin.id()),
    };
    let Some(decl) = decl.filter(|decl| {
        decl.kind() == "variable_declaration" && decl_value(*decl).is_some_and(|v| v.id() == value)
    }) else {
        return;
    };
    let Some(id) = first_named_child_matching(decl, &["identifier"]) else {
        return;
    };
    let binding = text(cx, id);
    import.is_reexport =
        has_pub(decl) && has_child_kind(decl, "const") && cx.parent_of(decl) == cx.root();
    if let Some(member) = member {
        import.name = text(cx, member);
        import.alias = (binding != import.name).then_some(binding);
        import.kind = ImportKind::Named;
    } else {
        import.name = binding;
        import.kind = ImportKind::Namespace;
    }
}

pub(crate) fn zig_imports<'s>(n: Node<'_>, cx: &Cx<'_, 's>, out: &mut Vec<Import<'s>>) {
    let Some((module, pos)) = literal_import(cx, n) else {
        return;
    };
    let scope = if cx.ancestors().any(|node| node.kind() == "block") {
        ImportScope::FunctionLocal
    } else {
        ImportScope::Module
    };
    let mut import = Import {
        pos,
        module: Cow::Borrowed(module),
        name: "",
        alias: None,
        kind: ImportKind::SideEffect,
        scope,
        in_test: false,
        is_reexport: false,
        external_root: external_root(module),
    };
    bind_import(cx, n, &mut import);
    out.push(import);
}

fn local_target(path: &str, module: &str) -> Option<String> {
    if !module.ends_with(".zig") || module.starts_with('/') || module.contains([':', '\\']) {
        return None;
    }
    let mut parts: Vec<_> = path.split('/').collect();
    parts.pop();
    for segment in module.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            _ => parts.push(segment),
        }
    }
    let target = parts.join("/");
    (target != path).then_some(target)
}

pub(super) fn barrel(root: Node<'_>, cx: &Cx<'_, '_>) -> Option<Barrel> {
    let mut targets = Vec::new();
    let mut cursor = root.walk();
    for decl in root
        .named_children(&mut cursor)
        .filter(|n| zig_executable(*n))
    {
        let module = forwarded(cx, decl)?;
        if has_pub(decl) {
            targets.push(local_target(cx.path, module).into_iter().collect());
        }
    }
    (!targets.is_empty()).then_some(Barrel { targets })
}
