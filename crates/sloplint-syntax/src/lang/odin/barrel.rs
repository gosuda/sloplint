use std::collections::HashMap;

use sloplint_core::facts::{TypeDeclaration, TypeModule, TypeSource, TypeTarget};
use tree_sitter::Node;

use super::funcs::attr_has;
use crate::hooks::{Cx, child_by_field, first_of_kind, has_child_kind, strip_quotes, text};

pub(super) fn type_module(cx: &Cx<'_, '_>, root: Node<'_>) -> Option<TypeModule> {
    let header = first_of_kind(root, &["package_declaration"])?;
    let package = first_of_kind(header, &["identifier"])?;
    if text(cx, package) == "_" {
        return None;
    }
    let directory = cx.path.rsplit_once('/').map_or("", |(dir, _)| dir);
    let mut imports = Imports::default();
    let mut declarations = Vec::new();
    let mut forwarding = true;
    let mut cursor = root.walk();
    for node in root.named_children(&mut cursor) {
        match node.kind() {
            "comment" | "block_comment" => continue,
            "package_declaration" if node == header => continue,
            _ if node.start_byte() < header.start_byte() => return None,
            "import_declaration" => {
                forwarding = forwarding && imports.bind(cx, node, directory).is_some();
                continue;
            }
            "struct_declaration"
            | "union_declaration"
            | "enum_declaration"
            | "bit_field_declaration"
            | "const_declaration"
                if !attr_has(cx, node, "private") => {}
            _ => {
                forwarding = false;
                continue;
            }
        }
        let mut children = node.walk();
        let mut parts = node
            .named_children(&mut children)
            .filter(|part| !matches!(part.kind(), "attributes" | "comment" | "block_comment"));
        let name = text(cx, parts.next().filter(|n| n.kind() == "identifier")?);
        if name == "_" {
            forwarding = false;
            continue;
        }
        let target = if node.kind() == "const_declaration" {
            let value = parts.next()?;
            if parts.next().is_some() || !has_child_kind(node, "::") {
                forwarding = false;
                continue;
            }
            if has_child_kind(value, "distinct") || has_child_kind(value, "bit_set") {
                None
            } else if forwarding && let Some(target) = imports.target(cx, value) {
                Some(target)
            } else {
                forwarding = false;
                continue;
            }
        } else {
            None
        };
        forwarding &= target.is_some();
        declarations.push(TypeDeclaration {
            name: name.into(),
            target,
        });
    }
    if !forwarding {
        declarations.retain(|decl| decl.target.is_none());
        imports.sources.clear();
    }
    if declarations.is_empty() {
        return None;
    }
    Some(TypeModule {
        package: directory.into(),
        declarations,
        sources: imports.sources,
    })
}

#[derive(Default)]
struct Imports<'s> {
    bindings: HashMap<&'s str, Option<usize>>,
    same_package: Option<usize>,
    sources: Vec<TypeSource>,
}

impl<'s> Imports<'s> {
    fn bind(&mut self, cx: &Cx<'_, 's>, node: Node<'_>, directory: &str) -> Option<()> {
        if has_child_kind(node, "foreign") || has_child_kind(node, "using") {
            return None;
        }
        let path = strip_quotes(text(cx, first_of_kind(node, &["string"])?));
        let binding = child_by_field(node, "alias")
            .map_or(path.rsplit(['/', ':']).next()?, |alias| text(cx, alias));
        if binding == "_" || path.contains('\\') {
            return None;
        }
        if let Some((collection, package)) = path.split_once(':') {
            if collection.is_empty()
                || collection.contains('/')
                || package.is_empty()
                || package.contains(':')
            {
                return None;
            }
            return self.bindings.insert(binding, None).is_none().then_some(());
        }
        let mut parts: Vec<_> = directory.split_terminator('/').collect();
        for segment in path.split('/') {
            match segment {
                "" => return None,
                "." => {}
                ".." => {
                    parts.pop()?;
                }
                _ => parts.push(segment),
            }
        }
        let resolved = parts.join("/");
        if resolved == directory
            || self
                .bindings
                .insert(binding, Some(self.sources.len()))
                .is_some()
        {
            return None;
        }
        self.sources
            .push(TypeSource::Package(resolved.into_boxed_str()));
        Some(())
    }

    fn target(&mut self, cx: &Cx<'_, 's>, value: Node<'_>) -> Option<TypeTarget> {
        let (source, name) = match value.kind() {
            "identifier" => {
                let source = self.same_package.get_or_insert_with(|| {
                    let source = self.sources.len();
                    self.sources.push(TypeSource::SamePackage);
                    source
                });
                (*source, text(cx, value))
            }
            "member_expression" if value.named_child_count() == 2 && has_child_kind(value, ".") => {
                let qualifier = value.named_child(0).filter(|n| n.kind() == "identifier")?;
                let name = value.named_child(1).filter(|n| n.kind() == "identifier")?;
                (
                    self.bindings.get(text(cx, qualifier)).copied().flatten()?,
                    text(cx, name),
                )
            }
            _ => return None,
        };
        Some(TypeTarget {
            source,
            name: name.into(),
        })
    }
}
