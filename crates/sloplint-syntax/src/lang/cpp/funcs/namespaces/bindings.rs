use std::collections::{HashMap, HashSet};

use sloplint_core::facts::{Function, FunctionBinding, FunctionSymbols};
use tree_sitter::Node;

use super::{ScopeMembers, directive_target, qualified_tail, scope_members};
use crate::hooks::{Cx, child_by_field, first_named_child_matching, narrow, pos_of, text};
use crate::lang::c_family::{self, CPP_DECLARATORS};
use crate::lang::cpp::{funcs, guarded};

/// Declaration groups for definitions and reads of function names defined
/// more than once. A group is identified by its first definition. A read
/// stays unresolved when a using declaration, a non-std directive, a later
/// definition in the nearest defining scope, or a class with bases on the
/// lookup path could change its referent.
pub(in super::super::super) fn function_bindings<'s>(
    cx: &Cx<'_, 's>,
    root: Node<'_>,
    functions: &[Function<'s>],
) -> FunctionSymbols<'s> {
    let mut seen = HashSet::new();
    let repeated: HashSet<_> = functions
        .iter()
        .filter(|f| !f.in_test && !f.name.is_empty() && !seen.insert(f.name))
        .map(|f| f.name)
        .collect();
    if repeated.is_empty() {
        return FunctionSymbols::Lexical;
    }

    let index = cx.cpp_scope_members(|| scope_members(cx));
    let mut groups = HashMap::new();
    let mut definitions = Vec::new();
    let mut references = Vec::new();
    let mut derived = HashSet::new();
    let mut imported = HashSet::new();
    let mut directive = false;
    let mut stack = vec![(root, 0)];
    while let Some((node, mut scope)) = stack.pop() {
        match node.kind() {
            "namespace_definition"
            | "class_specifier"
            | "struct_specifier"
            | "union_specifier"
            | "guarded_class" => {
                let Some(&owner) = index.declared_scopes.get(&node.id()) else {
                    continue;
                };
                if has_bases(node) {
                    derived.insert(owner);
                }
                scope = owner;
            }
            "friend_declaration" => continue,
            "using_declaration" => {
                if let Some(target) = directive_target(cx, node) {
                    let path = target.strip_prefix("::").unwrap_or(target);
                    directive |= path != "std" && !path.starts_with("std::");
                } else if let Some(path) =
                    first_named_child_matching(node, &["identifier", "qualified_identifier"])
                    && let Some(tail) = qualified_tail(cx, path, |_| {})
                {
                    imported.insert(text(cx, tail));
                }
                continue;
            }
            "function_definition" | "guarded_function" => {
                let Some((owner, leaf)) = index.definition(cx, scope, node) else {
                    continue;
                };
                scope = owner;
                let name = text(cx, leaf);
                if repeated.contains(name) {
                    let pos = pos_of(leaf);
                    let first = groups.entry((owner, name)).or_insert(pos);
                    *first = (*first).min(pos);
                    definitions.push((pos.byte, owner, name));
                }
            }
            "qualified_identifier" => {
                if let Some((Some(owner), leaf)) = index.resolve(cx, scope, node)
                    && repeated.contains(text(cx, leaf))
                {
                    references.push((leaf, owner, true));
                }
                continue;
            }
            "identifier" | "field_identifier" => {
                if repeated.contains(text(cx, node)) {
                    references.push((node, scope, false));
                }
                continue;
            }
            _ => {}
        }
        let mut cursor = node.walk();
        stack.extend(node.named_children(&mut cursor).map(|child| (child, scope)));
    }
    let mut bindings: HashMap<u32, FunctionBinding> = definitions
        .into_iter()
        .map(|(byte, owner, name)| {
            let declaration = groups[&(owner, name)];
            let binding = FunctionBinding {
                declaration,
                qualified: false,
            };
            (byte, binding)
        })
        .collect();
    for (leaf, scope, qualified) in references {
        let name = text(cx, leaf);
        let byte = narrow(leaf.start_byte());
        let declaration = if qualified {
            groups.get(&(scope, name)).copied()
        } else if directive || imported.contains(name) {
            None
        } else {
            index
                .lineage(scope)
                .find_map(|id| match groups.get(&(id, name)) {
                    Some(&first) => Some(Some(first)),
                    None => derived.contains(&id).then_some(None),
                })
                .flatten()
                .filter(|first| first.byte <= byte)
        };
        if let Some(declaration) = declaration {
            bindings.entry(byte).or_insert(FunctionBinding {
                declaration,
                qualified,
            });
        }
    }
    FunctionSymbols::Scoped(bindings)
}

/// Inherited members can answer an unqualified lookup inside a class with any
/// base, including the `#if` arms of a `guarded_class` head.
fn has_bases(class: Node<'_>) -> bool {
    let mut stack = vec![class];
    while let Some(node) = stack.pop() {
        let mut cursor = node.walk();
        for child in node.named_children(&mut cursor) {
            match child.kind() {
                "base_class_clause" => return true,
                kind if kind.ends_with("_in_guarded_class") => stack.push(child),
                _ => {}
            }
        }
    }
    false
}

impl<'s> ScopeMembers<'s> {
    fn definition<'t>(
        &self,
        cx: &Cx<'_, 's>,
        enclosing: usize,
        node: Node<'t>,
    ) -> Option<(usize, Node<'t>)> {
        let outer = if node.kind() == "guarded_function" {
            guarded::signature(cx, node)?.1
        } else {
            child_by_field(node, "declarator")?
        };
        let (name, Some(fd)) = funcs::declarator_parts(outer)? else {
            return None;
        };
        let path = c_family::unwrap(child_by_field(fd, "declarator")?, CPP_DECLARATORS.wrap);
        if path.kind() != "qualified_identifier" {
            return Some((enclosing, name));
        }
        let (owner, leaf) = self.resolve(cx, enclosing, path)?;
        let owner = owner.filter(|&id| self.lineage(id).any(|scope| scope == enclosing))?;
        Some((owner, leaf))
    }
}
