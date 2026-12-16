use std::collections::{HashMap, HashSet};

use sloplint_core::facts::Visibility;
use tree_sitter::Node;

use super::{alternatives, has_mod};
use crate::hooks::{Cx, child_by_field, first_named_child_matching, text, trimmed};

#[derive(PartialEq, Eq, Hash)]
enum Segment<'s> {
    Namespace(&'s str),
    Type(&'s str, usize),
    Branch(u16, Option<&'s str>),
    NamespaceChoice,
    SharedBody,
    FileChoice(usize),
}

#[derive(Default)]
pub(crate) struct PartialParts<'s> {
    scopes: HashMap<(usize, Segment<'s>), usize>,
    undeclared: HashMap<usize, usize>,
    declared: HashMap<usize, Visibility>,
}

fn file_namespace_guards(root: Node<'_>) -> HashSet<usize> {
    let mut guards = HashSet::new();
    let mut pending = vec![root];
    let mut edges = Vec::new();
    while let Some(container) = pending.pop() {
        let mut cursor = container.walk();
        for child in container.named_children(&mut cursor) {
            match child.kind() {
                "file_scoped_namespace_declaration" => {
                    guards.insert(container.id());
                }
                "preproc_if" | "preproc_elif" | "preproc_else" => {
                    edges.push((container.id(), child.id()));
                    pending.push(child);
                }
                _ => {}
            }
        }
    }
    for (parent, child) in edges.into_iter().rev() {
        if guards.contains(&child) {
            guards.insert(parent);
        }
    }
    guards
}

impl<'s> PartialParts<'s> {
    fn collect(cx: &Cx<'_, 's>) -> Self {
        let mut index = Self::default();
        let Some(root) = cx.root() else {
            return index;
        };
        let file_guards = file_namespace_guards(root);
        let mut stack = vec![(root, 0)];
        while let Some((node, outer)) = stack.pop() {
            let mut scope = outer;
            let mut cursor = node.walk();
            for child in node.named_children(&mut cursor) {
                match child.kind() {
                    "file_scoped_namespace_declaration" => {
                        scope = index.namespace(cx, child, outer);
                    }
                    "namespace_declaration" => {
                        let inner = index.namespace(cx, child, scope);
                        stack.extend(child_by_field(child, "body").map(|body| (body, inner)));
                    }
                    "preproc_if" => {
                        index.branches(cx, child, scope, &mut stack);
                        if file_guards.contains(&child.id()) {
                            scope = index.scope(scope, Segment::FileChoice(child.id()));
                        }
                    }
                    "class_declaration"
                    | "struct_declaration"
                    | "record_declaration"
                    | "interface_declaration" => {
                        if let Some(part) = index.type_part(cx, child, scope) {
                            stack.extend(child_by_field(child, "body").map(|body| (body, part)));
                        }
                    }
                    _ => {}
                }
            }
        }
        index
    }

    fn type_part(&mut self, cx: &Cx<'_, 's>, node: Node<'_>, scope: usize) -> Option<usize> {
        let name = child_by_field(node, "name")?;
        let Some(name) = super::items::stable_name(cx, name) else {
            return Some(self.scope(scope, Segment::FileChoice(node.id())));
        };
        let part = self.scope(scope, Segment::Type(text(cx, name), arity(node)));
        if has_mod(cx, node, "partial") {
            if let Some(access) = declared_access(cx, node) {
                self.declared.entry(part).or_insert(access);
            } else {
                self.undeclared.insert(node.id(), part);
            }
        }
        Some(part)
    }

    fn scope(&mut self, parent: usize, segment: Segment<'s>) -> usize {
        let next = self.scopes.len() + 1;
        *self.scopes.entry((parent, segment)).or_insert(next)
    }

    fn branch(&mut self, cx: &Cx<'_, 's>, arm: Node<'_>, parent: usize) -> usize {
        let condition = child_by_field(arm, "condition").map(|node| trimmed(cx, node));
        self.scope(parent, Segment::Branch(arm.kind_id(), condition))
    }

    fn branches<'t>(
        &mut self,
        cx: &Cx<'_, 's>,
        head: Node<'t>,
        mut branch: usize,
        stack: &mut Vec<(Node<'t>, usize)>,
    ) {
        for arm in alternatives(head) {
            branch = self.branch(cx, arm, branch);
            stack.push((arm, branch));
        }
    }

    fn namespace(&mut self, cx: &Cx<'_, 's>, declaration: Node<'_>, parent: usize) -> usize {
        let Some(name) = child_by_field(declaration, "name") else {
            return parent;
        };
        if name.kind() != "preproc_if" {
            return self.qualified(cx, name, parent);
        }
        let mut scope = self.scope(parent, Segment::NamespaceChoice);
        for arm in alternatives(name) {
            scope = self.branch(cx, arm, scope);
            if let Some(path) = child_by_field(arm, "name") {
                scope = self.qualified(cx, path, scope);
            }
        }
        self.scope(scope, Segment::SharedBody)
    }

    fn qualified(&mut self, cx: &Cx<'_, 's>, name: Node<'_>, parent: usize) -> usize {
        if name.kind() != "qualified_name" {
            return self.scope(parent, Segment::Namespace(text(cx, name)));
        }
        let parent = child_by_field(name, "qualifier")
            .map_or(parent, |qualifier| self.qualified(cx, qualifier, parent));
        child_by_field(name, "name").map_or(parent, |last| {
            self.scope(parent, Segment::Namespace(text(cx, last)))
        })
    }
}

fn arity(n: Node<'_>) -> usize {
    first_named_child_matching(n, &["type_parameter_list"]).map_or(0, |list| {
        let mut cursor = list.walk();
        list.named_children(&mut cursor)
            .filter(|p| p.kind() == "type_parameter")
            .count()
    })
}

pub(crate) fn declared_access(cx: &Cx<'_, '_>, n: Node<'_>) -> Option<Visibility> {
    if has_mod(cx, n, "private") {
        Some(Visibility::Private)
    } else if has_mod(cx, n, "public") || has_mod(cx, n, "protected") {
        Some(Visibility::Exported)
    } else if has_mod(cx, n, "internal") {
        Some(Visibility::Restricted)
    } else {
        None
    }
}

pub(crate) fn partial_access(cx: &Cx<'_, '_>, n: Node<'_>) -> Option<Visibility> {
    if !has_mod(cx, n, "partial") {
        return None;
    }
    let index = cx.csharp_partial_parts(|| PartialParts::collect(cx));
    index.declared.get(index.undeclared.get(&n.id())?).copied()
}
