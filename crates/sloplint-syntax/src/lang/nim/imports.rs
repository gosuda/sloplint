use std::borrow::Cow;

use sloplint_core::facts::{Barrel, Import, ImportKind, ImportScope, Pos};
use tree_sitter::Node;

use super::{COMMENT_KINDS, FUNCTION_KINDS, module_level};
use crate::hooks::{Cx, child_by_field, first_of_kind, named_children, pos_of, text};

const IMPORT_KINDS: &[&str] = &["import_statement", "import_from_statement"];

struct Spec<'s> {
    pos: Pos,
    module: Cow<'s, str>,
    name: &'s str,
    alias: Option<&'s str>,
    root: Option<&'s str>,
}

impl<'s> Spec<'s> {
    fn import(self, kind: ImportKind, scope: ImportScope, is_reexport: bool) -> Import<'s> {
        Import {
            pos: self.pos,
            module: self.module,
            name: self.name,
            alias: self.alias,
            kind,
            scope,
            in_test: false,
            is_reexport,
            external_root: self.root,
        }
    }

    fn binding(&self) -> &str {
        self.alias.unwrap_or(self.name)
    }

    fn is_library(&self) -> bool {
        self.module.starts_with("std/") || self.module.starts_with("pkg/")
    }
}

pub(super) fn imports<'s>(cx: &Cx<'_, 's>, n: Node<'_>, out: &mut Vec<Import<'s>>) {
    if !matches!(
        n.kind(),
        "import_statement" | "include_statement" | "import_from_statement" | "export_statement"
    ) {
        return;
    }
    let scope = if cx
        .ancestors()
        .any(|ancestor| FUNCTION_KINDS.contains(&ancestor.kind()))
    {
        ImportScope::FunctionLocal
    } else {
        ImportScope::Module
    };
    match n.kind() {
        "import_statement" => {
            for item in items_of(n) {
                out.extend(
                    specs_of(cx, item)
                        .into_iter()
                        .map(|spec| spec.import(ImportKind::Wildcard, scope, false)),
                );
            }
        }
        "include_statement" => {
            for item in items_of(n) {
                out.extend(specs_of(cx, item).into_iter().map(|spec| {
                    Spec { name: "", ..spec }.import(ImportKind::Wildcard, scope, false)
                }));
            }
        }
        "import_from_statement" => {
            let Some(module) = child_by_field(n, "module") else {
                return;
            };
            let kind = if items_of(n).iter().any(|name| name.kind() == "nil_literal") {
                ImportKind::Namespace
            } else {
                ImportKind::Named
            };
            out.extend(
                specs_of(cx, module)
                    .into_iter()
                    .map(|spec| spec.import(kind, scope, false)),
            );
        }
        "export_statement" => {
            let Some(root) = cx.root() else {
                return;
            };
            out.extend(
                reexported(cx, n, root)
                    .into_iter()
                    .map(|spec| spec.import(ImportKind::Wildcard, scope, true)),
            );
        }
        _ => {}
    }
}

fn items_of(n: Node<'_>) -> Vec<Node<'_>> {
    let mut items = Vec::new();
    for child in named_children(n) {
        match child.kind() {
            "expression_list" => items.extend(
                named_children(child)
                    .into_iter()
                    .filter(|node| !COMMENT_KINDS.contains(&node.kind())),
            ),
            "except_clause" => {}
            kind if COMMENT_KINDS.contains(&kind) => {}
            _ => items.push(child),
        }
    }
    items
}

fn specs_of<'s>(cx: &Cx<'_, 's>, item: Node<'_>) -> Vec<Spec<'s>> {
    let (path, alias) = split_alias(cx, item);
    let prefix = if path.kind() == "prefix_expression" {
        child_by_field(path, "operator")
    } else {
        child_by_field(path, "left")
    };
    if let Some(prefix) = prefix
        && let Some(group) = first_of_kind(path, &["array_construction"])
    {
        let raw_prefix = text(cx, prefix).trim_end_matches('/');
        let prefix = compact(raw_prefix);
        let root = package_root(raw_prefix);
        let mut cursor = group.walk();
        return group
            .named_children(&mut cursor)
            .filter(|member| !COMMENT_KINDS.contains(&member.kind()))
            .map(|member| {
                let (module, alias) = split_alias(cx, member);
                let raw = text(cx, module);
                Spec {
                    pos: pos_of(member),
                    module: Cow::Owned(format!("{prefix}/{}", compact(raw))),
                    name: last_segment(raw),
                    alias,
                    root: root.or_else(|| (prefix == "pkg").then(|| first_segment(raw))),
                }
            })
            .collect();
    }
    let raw = text(cx, path);
    vec![Spec {
        pos: pos_of(path),
        module: compact(raw),
        name: last_segment(raw),
        alias,
        root: package_root(raw),
    }]
}

fn split_alias<'t, 's>(cx: &Cx<'_, 's>, item: Node<'t>) -> (Node<'t>, Option<&'s str>) {
    if child_by_field(item, "operator").is_some_and(|op| op.kind() == "as")
        && let Some(left) = child_by_field(item, "left")
        && let Some(right) = child_by_field(item, "right")
    {
        return (left, Some(text(cx, right)));
    }
    (item, None)
}

fn package_root(raw: &str) -> Option<&str> {
    let (prefix, path) = raw.trim_matches('"').split_once('/')?;
    (prefix.trim() == "pkg").then(|| first_segment(path))
}

fn first_segment(raw: &str) -> &str {
    raw.trim_start().split('/').next().unwrap_or(raw).trim()
}

fn last_segment(raw: &str) -> &str {
    let last = raw
        .rsplit('/')
        .next()
        .unwrap_or(raw)
        .trim()
        .trim_matches('"');
    last.strip_suffix(".nim").unwrap_or(last)
}

fn compact(raw: &str) -> Cow<'_, str> {
    if !raw.contains('"') && !raw.contains(char::is_whitespace) {
        return Cow::Borrowed(raw);
    }
    let mut quoted = false;
    Cow::Owned(
        raw.chars()
            .filter(|&ch| {
                if ch == '"' {
                    quoted = !quoted;
                    return false;
                }
                quoted || !ch.is_whitespace()
            })
            .collect(),
    )
}

fn reexported<'s>(cx: &Cx<'_, 's>, export: Node<'_>, root: Node<'_>) -> Vec<Spec<'s>> {
    let mut statements = Vec::new();
    module_level(root, IMPORT_KINDS, &mut statements);
    let mut imported: Vec<Spec<'s>> = Vec::new();
    for statement in statements {
        let modules = match statement.kind() {
            "import_statement" => items_of(statement),
            _ => child_by_field(statement, "module").into_iter().collect(),
        };
        for module in modules {
            imported.extend(specs_of(cx, module));
        }
    }
    let mut specs = Vec::new();
    for item in items_of(export) {
        let name = text(cx, item);
        if let Some(index) = imported.iter().position(|spec| spec.binding() == name) {
            let mut found = imported.swap_remove(index);
            found.pos = pos_of(item);
            specs.push(found);
        }
    }
    specs
}

pub(super) fn barrel(cx: &Cx<'_, '_>, root: Node<'_>) -> Option<Barrel> {
    let mut exports = Vec::new();
    for child in named_children(root) {
        match child.kind() {
            "export_statement" => exports.push(child),
            kind if IMPORT_KINDS.contains(&kind) || COMMENT_KINDS.contains(&kind) => {}
            _ => return None,
        }
    }
    let specs: Vec<Spec<'_>> = exports
        .into_iter()
        .flat_map(|export| reexported(cx, export, root))
        .collect();
    if specs.is_empty() {
        return None;
    }
    let dir = cx.path.rsplit_once('/').map_or("", |(dir, _)| dir);
    let targets = specs
        .iter()
        .filter(|spec| !spec.is_library())
        .map(|spec| {
            let mut candidates = vec![joined(dir, &spec.module)];
            if !spec.module.starts_with('.') && !dir.is_empty() {
                candidates.push(joined("", &spec.module));
            }
            candidates
        })
        .collect();
    Some(Barrel { targets })
}

fn joined(dir: &str, module: &str) -> String {
    let module = module.strip_suffix(".nim").unwrap_or(module);
    let mut parts: Vec<&str> = dir.split('/').filter(|part| !part.is_empty()).collect();
    for segment in module.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            _ => parts.push(segment),
        }
    }
    format!("{}.nim", parts.join("/"))
}
