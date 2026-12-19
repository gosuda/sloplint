use tree_sitter::Node;

use super::{dynamic_name_argument, func_parts, is_plain_dynamic_name};
use crate::hooks::{Cx, FileSetKind, child_by_field, text};

fn lookup(name: &str) -> Option<&'static str> {
    match name {
        "dlsym" | "dlvsym" => Some("runtime symbol lookup (dlsym)"),
        "GetProcAddress" => Some("runtime symbol lookup (GetProcAddress)"),
        _ => None,
    }
}

pub(crate) fn runtime_symbol(cx: &Cx<'_, '_>, call: Node<'_>) -> Option<&'static str> {
    let func = child_by_field(call, "function")?;
    let target = match func.kind() {
        "identifier" => func,
        "qualified_identifier" if child_by_field(func, "scope").is_none() => {
            child_by_field(func, "name")?
        }
        _ => return None,
    };
    let name = text(cx, target);
    let diagnostic = lookup(name)?;
    if dynamic_name_argument(call, 1).is_some_and(is_plain_dynamic_name) {
        return None;
    }
    let definitions = cx.file_names(FileSetKind::Member, || local_definitions(cx));
    let visible = definitions
        .iter()
        .any(|&decl| decl == name && visible_from(cx, decl, call, func.kind()));
    (!visible).then_some(diagnostic)
}

fn local_definitions<'s>(cx: &Cx<'_, 's>) -> Vec<&'s str> {
    let mut names = Vec::new();
    let mut stack = Vec::from_iter(cx.root());
    while let Some(scope) = stack.pop() {
        let mut cursor = scope.walk();
        for node in scope.named_children(&mut cursor) {
            match node.kind() {
                "function_definition" => names.extend(definition_name(cx, node)),
                "namespace_definition"
                | "declaration_list"
                | "linkage_specification"
                | "guarded_linkage"
                | "preproc_if"
                | "preproc_ifdef"
                | "preproc_else"
                | "preproc_elif"
                | "template_declaration" => stack.push(node),
                _ => {}
            }
        }
    }
    names
}

fn definition_name<'s>(cx: &Cx<'_, 's>, node: Node<'_>) -> Option<&'s str> {
    let (_, id) = func_parts(node)?;
    let name = text(cx, id);
    lookup(name).map(|_| name)
}

fn namespace<'s>(cx: &Cx<'_, 's>, node: Node<'_>) -> Option<&'s str> {
    (node.kind() == "namespace_definition")
        .then(|| child_by_field(node, "name").map_or("", |name| text(cx, name)))
}

fn segments(path: &str) -> impl Iterator<Item = &str> {
    path.split("::").map(|part| {
        let part = part.trim();
        part.strip_prefix("inline ").map_or(part, str::trim_start)
    })
}

fn visible_from(cx: &Cx<'_, '_>, name: &str, call: Node<'_>, kind: &str) -> bool {
    let Some(range) = cx.src.substr_range(name) else {
        return false;
    };
    if range.start >= call.start_byte() {
        return false;
    }
    let Some(id) = cx
        .root()
        .and_then(|root| root.named_descendant_for_byte_range(range.start, range.end))
    else {
        return false;
    };
    let mut declared: Vec<_> = std::iter::successors(id.parent(), Node::parent)
        .filter_map(|node| namespace(cx, node))
        .collect();
    if declared.is_empty() {
        return true;
    }
    if kind == "qualified_identifier" {
        return false;
    }
    let mut in_scope = cx
        .levels
        .iter()
        .filter_map(|level| namespace(cx, *level.last()?))
        .flat_map(segments);
    declared.reverse();
    declared
        .into_iter()
        .flat_map(segments)
        .all(|part| in_scope.next() == Some(part))
}
