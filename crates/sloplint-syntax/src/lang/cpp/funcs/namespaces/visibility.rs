use std::collections::HashMap;

use tree_sitter::Node;

use super::{ScopeMembers, directive_target, qualified_tail};
use crate::hooks::{Cx, child_by_field, first_named_child_matching, has_child_kind, text};

#[derive(Default)]
pub(super) struct VisibleNames<'s> {
    declarations: HashMap<&'s str, usize>,
    std_from: Option<usize>,
    other_from: Option<usize>,
}

impl<'s> VisibleNames<'s> {
    pub(super) fn declare(&mut self, name: &'s str, at: usize) {
        let first = self.declarations.entry(name).or_insert(at);
        *first = (*first).min(at);
    }

    pub(super) fn directive(&mut self, target: &str, at: usize) {
        let path = target.strip_prefix("::").unwrap_or(target);
        let first = if path == "std" {
            &mut self.std_from
        } else if path.starts_with("std::") {
            return;
        } else {
            &mut self.other_from
        };
        let start = first.get_or_insert(at);
        *start = (*start).min(at);
    }

    pub(super) fn hides(&self, name: &str, at: usize) -> bool {
        self.other_from.is_some_and(|start| start <= at)
            || self
                .declarations
                .get(name)
                .is_some_and(|&start| start <= at)
    }

    pub(super) fn nominates_std(&self, at: usize) -> bool {
        self.std_from.is_some_and(|start| start <= at)
    }
}

#[derive(Default)]
pub(super) struct BlockNames<'s> {
    scanned: usize,
    names: VisibleNames<'s>,
}

impl<'s> BlockNames<'s> {
    fn index_prefix(&mut self, cx: &Cx<'_, 's>, earlier: &[Node<'_>]) {
        for (position, &item) in earlier.iter().enumerate().skip(self.scanned) {
            let from = position + 1;
            if let Some(target) = directive_target(cx, item) {
                self.names.directive(target, from);
            } else if matches!(
                item.kind(),
                "class_specifier" | "struct_specifier" | "union_specifier"
            ) && let Some(id) = child_by_field(item, "name")
            {
                self.names.declare(text(cx, id), from);
            } else {
                for_alias_names(cx, item, |alias| self.names.declare(alias, from));
            }
        }
        self.scanned = self.scanned.max(earlier.len());
    }

    fn parameters(cx: &Cx<'_, 's>, parent: Node<'_>) -> Self {
        let mut block = Self::default();
        let Some(params) = child_by_field(parent, "parameters")
            .or_else(|| child_by_field(parent, "template_parameters"))
        else {
            return block;
        };
        let mut cursor = params.walk();
        for param in params.named_children(&mut cursor) {
            let id = match param.kind() {
                "type_parameter_declaration" | "variadic_type_parameter_declaration" => {
                    first_named_child_matching(param, &["type_identifier"])
                }
                "optional_type_parameter_declaration" => child_by_field(param, "name"),
                _ => None,
            };
            if let Some(id) = id {
                block.names.declare(text(cx, id), 0);
            }
        }
        block
    }
}

impl<'s> ScopeMembers<'s> {
    pub(super) fn visible_locally(
        &self,
        cx: &Cx<'_, 's>,
        visible: impl Fn(&VisibleNames<'s>, usize) -> bool,
    ) -> bool {
        let mut blocks = self.blocks.borrow_mut();
        cx.levels.windows(2).any(|pair| {
            let Some(&parent) = pair[0].last() else {
                return false;
            };
            let Some((_, earlier)) = pair[1].split_last() else {
                return false;
            };
            let block = match parent.kind() {
                "compound_statement" | "case_statement" => {
                    let block = blocks.entry(parent.id()).or_default();
                    block.index_prefix(cx, earlier);
                    block
                }
                "template_declaration" | "lambda_expression" => blocks
                    .entry(parent.id())
                    .or_insert_with(|| BlockNames::parameters(cx, parent)),
                _ => return false,
            };
            visible(&block.names, earlier.len())
        })
    }
}

/// Names introduced by alias-like declarations: namespace and type aliases,
/// typedefs, and the tail of a non-directive using-declaration.
pub(super) fn for_alias_names<'s>(cx: &Cx<'_, 's>, node: Node<'_>, mut each: impl FnMut(&'s str)) {
    match node.kind() {
        "namespace_alias_definition" | "alias_declaration" => {
            if let Some(name) = child_by_field(node, "name") {
                each(text(cx, name));
            }
        }
        "type_definition" => {
            let mut cursor = node.walk();
            for name in node.children_by_field_name("declarator", &mut cursor) {
                if name.kind() == "type_identifier" {
                    each(text(cx, name));
                }
            }
        }
        "using_declaration" if !has_child_kind(node, "namespace") => {
            if let Some(path) =
                first_named_child_matching(node, &["identifier", "qualified_identifier"])
                && let Some(tail) = qualified_tail(cx, path, |_| {})
            {
                each(text(cx, tail));
            }
        }
        _ => {}
    }
}
