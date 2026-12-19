use tree_sitter::Node;

use super::{ABSOLUTE, Binding, Item, MAX_DEPTH, Module, append_path, external, identifier};
use crate::hooks::{Cx, child_by_field, find_named_child, text};

pub(super) struct UseTree<'a, 's> {
    pub(super) module: &'a mut Module<'s>,
    pub(super) public: bool,
    pub(super) path: &'a mut Vec<&'s str>,
}

impl<'s> UseTree<'_, 's> {
    pub(super) fn visit(&mut self, cx: &Cx<'_, 's>, n: Node<'_>, depth: usize) {
        if depth >= MAX_DEPTH || n.is_extra() {
            return;
        }
        match n.kind() {
            "scoped_use_list" => {
                match child_by_field(n, "path") {
                    Some(prefix) if append_path(cx, prefix, self.path).is_none() => return,
                    None => self.path.push(ABSOLUTE),
                    _ => {}
                }
                if let Some(list) = child_by_field(n, "list") {
                    self.visit(cx, list, depth + 1);
                }
            }
            "use_list" => {
                let base = self.path.len();
                let mut cursor = n.walk();
                for child in n.named_children(&mut cursor) {
                    self.visit(cx, child, depth + 1);
                    self.path.truncate(base);
                }
            }
            _ => self.bind(cx, n),
        }
    }

    fn bind(&mut self, cx: &Cx<'_, 's>, n: Node<'_>) {
        if n.kind() == "use_wildcard" {
            if let Some(prefix) = find_named_child(n, |c| !c.is_extra())
                && append_path(cx, prefix, self.path).is_none()
            {
                return;
            }
            self.module
                .globs
                .push((self.public, self.path.as_slice().into()));
            return;
        }
        let leaf = if n.kind() == "use_as_clause" {
            let Some(path) = child_by_field(n, "path") else {
                return;
            };
            path
        } else {
            n
        };
        if leaf.kind() != "self" && append_path(cx, leaf, self.path).is_none() {
            return;
        }
        let Some(&name) = self.path.last() else {
            return;
        };
        let local = child_by_field(n, "alias").map_or(name, |a| identifier(text(cx, a)));
        let binding = if self.path.len() == 1 && local == name {
            Binding::Item(external(name).unwrap_or(Item::Other))
        } else {
            Binding::Import(self.path.as_slice().into())
        };
        self.module.names.insert(local, (self.public, binding));
    }
}
