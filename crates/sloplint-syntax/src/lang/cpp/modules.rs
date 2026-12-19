//! C++20 named modules. The vendored parser represents a simple name as a
//! declaration and a dotted name as macro declarations followed by a field expression.

use std::borrow::Cow;
use std::collections::BTreeSet;

use sloplint_core::facts::{Import, ImportKind, ImportScope, Pos, TypeModule, TypeSource};
use tree_sitter::Node;

use crate::hooks::{Cx, child_by_field, first_named_child, pos_of, text};

struct Directive<'s> {
    pos: Pos,
    keyword: &'s str,
    exported: bool,
    root: &'s str,
    path: Cow<'s, str>,
}

pub(super) fn push_modules<'s>(cx: &Cx<'_, 's>, root: Node<'_>, out: &mut Vec<Import<'s>>) {
    let mut cursor = root.walk();
    let mut owner = None;
    let mut interface = false;
    for (index, item) in directives(cx, root.named_children(&mut cursor)).enumerate() {
        let Some(item) = item else { break };
        if index == 0 && item.keyword == "module" {
            owner = Some(item.root);
            interface = item.exported;
            continue;
        }
        if item.keyword != "import" || (item.exported && !interface) {
            break;
        }
        out.push(Import {
            pos: item.pos,
            module: item.path,
            name: "",
            alias: None,
            kind: ImportKind::SideEffect,
            scope: ImportScope::Module,
            in_test: false,
            is_reexport: item.exported,
            external_root: (item.root != "std" && Some(item.root) != owner).then_some(item.root),
        });
    }
}

pub(super) fn type_module(cx: &Cx<'_, '_>, root: Node<'_>) -> Option<TypeModule> {
    let mut cursor = root.walk();
    let mut items = directives(cx, root.named_children(&mut cursor));
    let header = items.next()??;
    if !header.exported || header.keyword != "module" {
        return None;
    }
    let mut targets = BTreeSet::new();
    for item in items {
        let Some(import) = item.filter(|item| item.exported && item.keyword == "import") else {
            targets.clear();
            break;
        };
        targets.insert(import.path);
    }
    Some(TypeModule {
        package: header.path.into(),
        declarations: Vec::new(),
        sources: targets
            .into_iter()
            .map(|path| TypeSource::Package(path.into()))
            .collect(),
    })
}

/// Only the leading import sequence can be distinguished from declarations of
/// types named `import` or `module`. A non-directive also ends barrel purity.
fn directives<'s, 't>(
    cx: &Cx<'_, 's>,
    nodes: impl Iterator<Item = Node<'t>>,
) -> impl Iterator<Item = Option<Directive<'s>>> {
    let mut nodes = nodes.filter(|node| node.kind() != "comment").peekable();
    let mut previous_row = None;
    if let Some(fragment) = nodes.next_if(|node| {
        node.kind() == "expression_statement"
            && first_named_child(*node)
                .is_some_and(|name| name.kind() == "identifier" && text(cx, name) == "module")
    }) {
        previous_row = Some(fragment.end_position().row);
        while nodes
            .next_if(|node| node.kind() == "preproc_include")
            .is_some()
        {}
    }
    std::iter::from_fn(move || {
        let first = nodes.next()?;
        let row = first.start_position().row;
        if previous_row.replace(row) == Some(row) {
            return Some(None);
        }
        Some(directive(cx, first, &mut nodes))
    })
}

fn directive<'s, 't>(
    cx: &Cx<'_, 's>,
    first: Node<'t>,
    nodes: &mut impl Iterator<Item = Node<'t>>,
) -> Option<Directive<'s>> {
    let (exported, keyword, statement, name) = match first.kind() {
        "declaration" => {
            let mut cursor = first.walk();
            let mut parts = first
                .children(&mut cursor)
                .filter(|n| n.kind() != "comment");
            let head = parts.next()?;
            let exported = head.kind() == "macro_qualifier" && text(cx, head) == "export";
            let keyword = if exported { parts.next()? } else { head };
            if keyword.kind() != "type_identifier" {
                return None;
            }
            let mut name = terminated_name(parts)?;
            if name.kind() == "attributed_declarator" {
                name = first_named_child(name)?;
            }
            if name.kind() != "identifier" {
                return None;
            }
            (exported, keyword, first, name)
        }
        "macro_declaration" => {
            let exported = text(cx, first) == "export";
            let keyword = if exported { nodes.next()? } else { first };
            let statement = nodes.next()?;
            if keyword.kind() != "macro_declaration" || statement.kind() != "expression_statement" {
                return None;
            }
            let mut cursor = statement.walk();
            let parts = statement
                .children(&mut cursor)
                .filter(|n| n.kind() != "comment");
            let name = terminated_name(parts)?;
            if name.kind() != "field_expression" {
                return None;
            }
            (exported, keyword, statement, name)
        }
        _ => return None,
    };
    let keyword = text(cx, keyword);
    if !matches!(keyword, "import" | "module")
        || first.start_position().row != statement.end_position().row
    {
        return None;
    }
    let (root, path) = if name.kind() == "identifier" {
        let root = text(cx, name);
        (root, Cow::Borrowed(root))
    } else {
        dotted_name(cx, name)?
    };
    Some(Directive {
        pos: pos_of(first),
        keyword,
        exported,
        root,
        path,
    })
}

fn terminated_name<'t>(mut parts: impl Iterator<Item = Node<'t>>) -> Option<Node<'t>> {
    let name = parts.next()?;
    (parts.next()?.kind() == ";" && parts.next().is_none()).then_some(name)
}

fn dotted_name<'s>(cx: &Cx<'_, 's>, expression: Node<'_>) -> Option<(&'s str, Cow<'s, str>)> {
    let mut cursor = expression.walk();
    while cursor.node().kind() == "field_expression" {
        if !cursor.goto_first_child() {
            return None;
        }
    }
    if cursor.node().kind() != "identifier" {
        return None;
    }
    let root = text(cx, cursor.node());
    let mut path = Cow::Borrowed(root);
    while cursor.goto_parent() {
        let node = cursor.node();
        let field = child_by_field(node, "field")?;
        if field.kind() != "field_identifier" || child_by_field(node, "operator")?.kind() != "." {
            return None;
        }
        let part = text(cx, field);
        if node.end_byte() - node.start_byte() == path.len() + 1 + part.len() {
            path = Cow::Borrowed(text(cx, node));
        } else {
            let name = path.to_mut();
            name.push('.');
            name.push_str(part);
        }
    }
    Some((root, path))
}
