use std::collections::{HashMap, HashSet};

use tree_sitter::Node;

use crate::hooks::{Cx, FileSetKind, child_by_field, text};

fn simple_type<'s>(cx: &Cx<'_, 's>, ty: Node<'_>) -> Option<&'s str> {
    let ty = super::unwrapped_type(ty)?;
    matches!(ty.kind(), "type_identifier" | "predefined_type").then(|| text(cx, ty))
}

pub(super) fn is_boolean(cx: &Cx<'_, '_>, annotation: Node<'_>) -> bool {
    let Some(name) = simple_type(cx, annotation) else {
        return false;
    };
    if name == "boolean" {
        return true;
    }
    let names = cx.file_names(FileSetKind::Member, || file_aliases(cx));
    names.binary_search(&name).is_ok() && !super::type_shadowed(cx, name)
}

fn file_aliases<'s>(cx: &Cx<'_, 's>) -> Vec<&'s str> {
    let Some(root) = cx.root() else {
        return Vec::new();
    };
    let mut aliases: HashMap<&str, Vec<&str>> = HashMap::new();
    let mut cursor = root.walk();
    for node in root.named_children(&mut cursor) {
        let decl = child_by_field(node, "declaration").unwrap_or(node);
        if decl.kind() != "type_alias_declaration"
            || child_by_field(decl, "type_parameters").is_some()
        {
            continue;
        }
        let (Some(name), Some(value)) =
            (child_by_field(decl, "name"), child_by_field(decl, "value"))
        else {
            continue;
        };
        if let Some(base) = simple_type(cx, value) {
            aliases.entry(base).or_default().push(text(cx, name));
        }
    }
    let mut pending = aliases.remove("boolean").unwrap_or_default();
    let mut names = HashSet::new();
    while let Some(name) = pending.pop() {
        if names.insert(name)
            && let Some(children) = aliases.remove(name)
        {
            pending.extend(children);
        }
    }
    let mut ordered = names.into_iter().collect::<Vec<_>>();
    ordered.sort_unstable();
    ordered
}
