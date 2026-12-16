//! Rust module facts for `slop/barrel-file`, keyed by the scan-root path.
//!
//! A file records each top-level out-of-line `mod` whose file is certain: one
//! literal `#[path]` relative to the file's directory, or the bare `<name>.rs`
//! beside a `lib.rs` or `main.rs`. A file of only `pub use` items forwards each
//! `super::<module>::<Name>` leaf to that sibling module; any other file
//! declares its unattributed `pub` types and constants. Other attributes, raw
//! and repeated names stay unmodeled, and an inner attribute drops the file.

use std::borrow::Cow;
use std::collections::HashMap;

use sloplint_core::facts::{Barrel, TypeDeclaration, TypeModule, TypeSource, TypeTarget};
use tree_sitter::Node;

use crate::hooks::{Cx, child_by_field, first_named_child, has_child_kind, named_children, text};

const COMMENTS: [&str; 2] = ["line_comment", "block_comment"];
const TERMINALS: [&str; 6] = [
    "struct_item",
    "enum_item",
    "union_item",
    "type_item",
    "trait_item",
    "const_item",
];

pub(super) fn barrel(root: Node<'_>) -> Option<Barrel> {
    if root.kind() != "source_file" {
        return None;
    }
    let mut uses: usize = 0;
    for child in named_children(root) {
        match child.kind() {
            "line_comment" | "block_comment" | "attribute_item" => {}
            "use_declaration" => {
                if !has_child_kind(child, "visibility_modifier") {
                    return None;
                }
                uses += 1;
            }
            _ => return None,
        }
    }
    if uses == 0 {
        return None;
    }
    Some(Barrel {
        targets: vec![Vec::new(); uses],
    })
}

pub(super) fn type_module(cx: &Cx<'_, '_>, root: Node<'_>) -> Option<TypeModule> {
    let items = named_children(root);
    if items
        .iter()
        .any(|item| item.kind() == "inner_attribute_item")
    {
        return None;
    }
    let mut module = TypeModule {
        package: cx.path.into(),
        declarations: Vec::new(),
        sources: mounts(cx, &items),
    };
    if forwards_only(cx, &items) {
        forwards(cx, &items, &mut module);
    } else {
        terminals(cx, &items, &mut module.declarations);
    }
    (!module.declarations.is_empty() || !module.sources.is_empty()).then_some(module)
}

fn mounts(cx: &Cx<'_, '_>, items: &[Node<'_>]) -> Vec<TypeSource> {
    let (dir, file) = cx.path.rsplit_once('/').unwrap_or(("", cx.path));
    let owns_children = matches!(file, "lib.rs" | "main.rs");
    let mods: Vec<_> = items
        .iter()
        .enumerate()
        .filter(|(_, item)| item.kind() == "mod_item")
        .filter_map(|(at, item)| Some((at, text(cx, child_by_field(*item, "name")?))))
        .collect();
    let mut declared = HashMap::<&str, usize>::new();
    for &(_, name) in &mods {
        *declared.entry(name).or_default() += 1;
    }
    mods.into_iter()
        .filter(|&(at, name)| {
            declared[name] == 1 && plain(name) && child_by_field(items[at], "body").is_none()
        })
        .filter_map(|(at, name)| {
            let mut attrs = attributes(items, at);
            let relative = match (attrs.next(), attrs.next()) {
                (None, _) if owns_children => Cow::Owned(format!("{name}.rs")),
                (Some(attribute), None) => Cow::Borrowed(path_literal(cx, attribute)?),
                _ => return None,
            };
            Some(TypeSource::RustModule {
                name: name.into(),
                path: file_path(dir, &relative)?,
                conventional: matches!(relative, Cow::Owned(_)),
            })
        })
        .collect()
}

fn attributes<'a, 't>(items: &'a [Node<'t>], at: usize) -> impl Iterator<Item = Node<'t>> + 'a {
    items[..at]
        .iter()
        .rev()
        .copied()
        .take_while(|item| item.kind() == "attribute_item" || COMMENTS.contains(&item.kind()))
        .filter(|item| item.kind() == "attribute_item")
}

fn path_literal<'s>(cx: &Cx<'_, 's>, item: Node<'_>) -> Option<&'s str> {
    let attribute = first_named_child(item)?;
    let key = first_named_child(attribute)?;
    let value = child_by_field(attribute, "value")?;
    if key.kind() != "identifier"
        || text(cx, key) != "path"
        || value.kind() != "string_literal"
        || has_child_kind(value, "escape_sequence")
    {
        return None;
    }
    text(cx, value).strip_prefix('"')?.strip_suffix('"')
}

fn file_path(dir: &str, relative: &str) -> Option<Box<str>> {
    if relative
        .split('/')
        .any(|part| matches!(part, "" | "." | ".."))
    {
        return None;
    }
    Some(if dir.is_empty() {
        relative.into()
    } else {
        format!("{dir}/{relative}").into_boxed_str()
    })
}

fn forwards_only(cx: &Cx<'_, '_>, items: &[Node<'_>]) -> bool {
    let mut code = items
        .iter()
        .filter(|item| !COMMENTS.contains(&item.kind()))
        .peekable();
    code.peek().is_some() && code.all(|item| item.kind() == "use_declaration" && public(cx, *item))
}

fn public(cx: &Cx<'_, '_>, item: Node<'_>) -> bool {
    first_named_child(item)
        .is_some_and(|v| v.kind() == "visibility_modifier" && text(cx, v) == "pub")
}

fn plain(name: &str) -> bool {
    !matches!(name, "self" | "super" | "crate" | "_") && !name.starts_with("r#")
}

struct Leaf<'s> {
    bound: &'s str,
    sibling: Option<(&'s str, &'s str)>,
}

fn forwards(cx: &Cx<'_, '_>, items: &[Node<'_>], module: &mut TypeModule) {
    let mut leaves = Vec::new();
    for item in items.iter().filter(|item| item.kind() == "use_declaration") {
        if let Some(clause) = child_by_field(*item, "argument") {
            use_leaves(cx, clause, &mut leaves);
        }
    }
    let mut bound = HashMap::<&str, usize>::new();
    for leaf in &leaves {
        *bound.entry(leaf.bound).or_default() += 1;
    }
    let mut siblings = HashMap::<&str, usize>::new();
    for leaf in leaves {
        let Some((sibling, member)) = leaf.sibling else {
            continue;
        };
        if bound[leaf.bound] != 1 {
            continue;
        }
        let source = *siblings.entry(sibling).or_insert_with(|| {
            let at = module.sources.len();
            module.sources.push(TypeSource::RustSibling(sibling.into()));
            at
        });
        module.declarations.push(TypeDeclaration {
            name: leaf.bound.into(),
            target: Some(TypeTarget {
                source,
                name: member.into(),
            }),
        });
    }
}

fn use_leaves<'s>(cx: &Cx<'_, 's>, clause: Node<'_>, out: &mut Vec<Leaf<'s>>) {
    let mut prefix = Vec::new();
    let mut pending = vec![(clause, Some(0))];
    while let Some((node, depth)) = pending.pop() {
        if let Some(depth) = depth {
            prefix.truncate(depth);
        }
        match node.kind() {
            "use_list" => pending.extend(
                named_children(node)
                    .into_iter()
                    .filter(|child| !COMMENTS.contains(&child.kind()))
                    .map(|child| (child, depth)),
            ),
            "scoped_use_list" => {
                let next =
                    depth.and_then(|_| append_path(cx, child_by_field(node, "path")?, &mut prefix));
                pending.extend(child_by_field(node, "list").map(|list| (list, next)));
            }
            "use_wildcard" => {}
            _ => out.extend(leaf(cx, depth.map(|_| &mut prefix), node)),
        }
    }
}

fn leaf<'s>(
    cx: &Cx<'_, 's>,
    prefix: Option<&mut Vec<&'s str>>,
    node: Node<'_>,
) -> Option<Leaf<'s>> {
    let (path, alias) = if node.kind() == "use_as_clause" {
        (
            child_by_field(node, "path")?,
            child_by_field(node, "alias").map(|name| text(cx, name)),
        )
    } else {
        (node, None)
    };
    let full = prefix.and_then(|parts| {
        append_path(cx, path, parts)?;
        Some(parts.as_slice())
    });
    let last = child_by_field(path, "name").map_or_else(|| text(cx, path), |name| text(cx, name));
    let bound = match alias {
        Some("_") => return None,
        Some(alias) => alias,
        None if last == "self" => full?.iter().rev().nth(1).copied()?,
        None => last,
    };
    let sibling = match full {
        Some(&["super", module, member]) if plain(module) && plain(member) && plain(bound) => {
            Some((module, member))
        }
        _ => None,
    };
    Some(Leaf { bound, sibling })
}

fn append_path<'s>(cx: &Cx<'_, 's>, mut path: Node<'_>, parts: &mut Vec<&'s str>) -> Option<usize> {
    let start = parts.len();
    while path.kind() == "scoped_identifier" {
        parts.push(text(cx, child_by_field(path, "name")?));
        path = child_by_field(path, "path")?;
    }
    if !matches!(path.kind(), "identifier" | "self" | "super" | "crate") {
        return None;
    }
    parts.push(text(cx, path));
    parts[start..].reverse();
    Some(parts.len())
}

fn terminals(cx: &Cx<'_, '_>, items: &[Node<'_>], declarations: &mut Vec<TypeDeclaration>) {
    for (at, item) in items.iter().enumerate() {
        if !TERMINALS.contains(&item.kind())
            || !public(cx, *item)
            || attributes(items, at).next().is_some()
        {
            continue;
        }
        if let Some(name) = child_by_field(*item, "name").map(|name| text(cx, name))
            && plain(name)
        {
            declarations.push(TypeDeclaration {
                name: name.into(),
                target: None,
            });
        }
    }
}
