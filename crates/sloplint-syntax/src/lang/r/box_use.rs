use std::borrow::Cow;

use sloplint_core::facts::{Import, ImportKind, ImportScope, Pos};
use tree_sitter::Node;

use super::{R_STDLIB, argument_nodes, operator_text};
use crate::hooks::{Cx, child_by_field, pos_of, strip_quotes, trimmed};

pub(super) fn box_call(cx: &Cx<'_, '_>, call: Node<'_>) -> Option<&'static str> {
    let function = child_by_field(call, "function")?;
    if function.kind() != "namespace_operator"
        || trimmed(cx, child_by_field(function, "operator")?) != "::"
        || identifier(cx, child_by_field(function, "lhs")?)? != "box"
    {
        return None;
    }
    match identifier(cx, child_by_field(function, "rhs")?)? {
        "use" => Some("use"),
        "export" => Some("export"),
        _ => None,
    }
}

pub(super) struct Binding<'s> {
    pos: Pos,
    pub(super) name: &'s str,
    pub(super) alias: Option<&'s str>,
    pub(super) kind: ImportKind,
}

pub(super) struct Spec<'s> {
    pub(super) segments: Vec<&'s str>,
    pub(super) bindings: Vec<Binding<'s>>,
    pub(super) complete: bool,
}

pub(super) fn imports<'s>(cx: &Cx<'_, 's>, call: Node<'_>, out: &mut Vec<Import<'s>>) -> bool {
    if box_call(cx, call) != Some("use") {
        return false;
    }
    if cx
        .ancestors()
        .any(|n| matches!(n.kind(), "function_definition" | "call"))
    {
        return true;
    }
    for spec in argument_nodes(call)
        .into_iter()
        .filter_map(|arg| parse_spec(cx, arg))
    {
        let (module, external_root) = match spec.segments.as_slice() {
            [name] => (
                Cow::Borrowed(*name),
                (!matches!(*name, "." | "..") && !R_STDLIB.contains(name)).then_some(*name),
            ),
            segments => (Cow::Owned(segments.join("/")), None),
        };
        let paths = std::iter::repeat_n(module, spec.bindings.len());
        for (binding, path) in spec.bindings.into_iter().zip(paths) {
            out.push(Import {
                pos: binding.pos,
                module: path,
                name: binding.name,
                alias: binding.alias,
                kind: binding.kind,
                scope: ImportScope::Module,
                in_test: false,
                is_reexport: false,
                external_root,
            });
        }
    }
    true
}

pub(super) fn parse_spec<'s>(cx: &Cx<'_, 's>, spec: Node<'_>) -> Option<Spec<'s>> {
    let (segments, selection) = module_spec(cx, child_by_field(spec, "value")?)?;
    let mut bindings = Vec::new();
    let alias = alias(cx, spec)?;
    if selection.is_none() || alias.is_some() {
        bindings.push(Binding {
            pos: pos_of(spec),
            name: segments.last()?,
            alias,
            kind: ImportKind::Namespace,
        });
    }
    let mut complete = true;
    if let Some(selection) = selection {
        for item in argument_nodes(selection) {
            match attachment(cx, item) {
                Some(binding) => bindings.push(binding),
                None => complete = false,
            }
        }
    }
    Some(Spec {
        segments,
        bindings,
        complete,
    })
}

fn attachment<'s>(cx: &Cx<'_, 's>, item: Node<'_>) -> Option<Binding<'s>> {
    let value = child_by_field(item, "value")?;
    let alias = alias(cx, item)?;
    let (name, kind) = if value.kind() == "dots" && alias.is_none() {
        ("*", ImportKind::Wildcard)
    } else {
        (identifier(cx, value)?, ImportKind::Named)
    };
    Some(Binding {
        pos: pos_of(item),
        name,
        alias,
        kind,
    })
}

fn alias<'s>(cx: &Cx<'_, 's>, arg: Node<'_>) -> Option<Option<&'s str>> {
    match child_by_field(arg, "name") {
        Some(node) => identifier(cx, node).map(Some),
        None => Some(None),
    }
}

fn module_spec<'s, 't>(
    cx: &Cx<'_, 's>,
    value: Node<'t>,
) -> Option<(Vec<&'s str>, Option<Node<'t>>)> {
    let mut segments = Vec::new();
    let mut selection = None;
    let mut current = Some(value);
    while let Some(node) = current {
        let mut segment = node;
        current = None;
        if node.kind() == "binary_operator" && operator_text(cx, node) == "/" {
            segment = child_by_field(node, "rhs")?;
            current = Some(child_by_field(node, "lhs")?);
        }
        if segment.kind() == "subset" && segments.is_empty() {
            selection = Some(segment);
            segment = child_by_field(segment, "function")?;
        }
        segments.push(identifier(cx, segment).filter(|name| !name.contains('/'))?);
    }
    segments.reverse();
    Some((segments, selection))
}

pub(super) fn identifier<'s>(cx: &Cx<'_, 's>, node: Node<'_>) -> Option<&'s str> {
    let name = strip_quotes(trimmed(cx, node));
    (node.kind() == "identifier" && !name.is_empty() && !name.contains('\\')).then_some(name)
}
