use sloplint_core::facts::{Param, PrimitiveKind, Visibility};
use tree_sitter::Node;

use super::{COMMENT_KINDS, declared_names, name_text};
use crate::header_comments::is_directive_comment;
use crate::hooks::{
    Cx, FunctionHead, child_by_field, last_named_child, named_children, pos_of, preceding_comments,
    text, trimmed,
};

const DOC_KINDS: &[&str] = &["documentation_comment", "block_documentation_comment"];

const WRAPPER_KINDS: &[&str] = &["proc_declaration", "func_declaration", "method_declaration"];

const CALL_KINDS: &[&str] = &["call", "dot_generic_call", "generalized_string"];

pub(super) fn function_head<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> Option<FunctionHead<'s>> {
    let body = child_by_field(n, "body");
    let name_node = child_by_field(n, "name")?;
    let pragmas = pragma_names(cx, n);
    let (mut doc, mut above_pos) = preceding_comments(cx, n, COMMENT_KINDS, &[]);
    if doc.is_empty() {
        above_pos = trailing_docs(cx, n, &mut doc);
    }
    let inner = body.map_or_else(Vec::new, |body| body_docs(n, body));
    doc.extend(inner.iter().map(|node| text(cx, *node)));
    let visibility = if name_node.kind() == "exported_symbol" {
        Visibility::Exported
    } else {
        Visibility::Private
    };
    Some(FunctionHead {
        name: name_text(cx, name_node),
        name_pos: pos_of(name_node),
        visibility,
        signature_forced: n.kind() == "method_declaration" && !pragmas.contains(&"base"),
        entry_point: false,
        in_test: false,
        is_overload: false,
        is_deprecated: pragmas.contains(&"deprecated"),
        is_decorated: pragmas.iter().any(|&name| name != "base"),
        is_trait_item: false,
        region: None,
        params: params_of(cx, n),
        shadow_params: Vec::new(),
        receiver: None,
        return_type: child_by_field(n, "return_type").map(|ty| trimmed(cx, ty)),
        missing_annotations: Vec::new(),
        doc,
        doc_pos: above_pos.or_else(|| inner.first().map(|node| pos_of(*node))),
        sole_call: body
            .filter(|_| WRAPPER_KINDS.contains(&n.kind()))
            .and_then(sole_call),
    })
}

pub(super) fn closure_head<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> FunctionHead<'s> {
    FunctionHead {
        name: "",
        name_pos: pos_of(n),
        visibility: Visibility::Private,
        signature_forced: false,
        entry_point: false,
        in_test: false,
        is_overload: false,
        is_deprecated: false,
        is_decorated: false,
        is_trait_item: false,
        region: None,
        params: params_of(cx, n),
        shadow_params: Vec::new(),
        receiver: None,
        return_type: child_by_field(n, "return_type").map(|ty| trimmed(cx, ty)),
        missing_annotations: Vec::new(),
        doc: Vec::new(),
        doc_pos: None,
        sole_call: None,
    }
}

fn pragma_names<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> Vec<&'s str> {
    let Some(list) = child_by_field(n, "pragmas") else {
        return Vec::new();
    };
    named_children(list)
        .into_iter()
        .filter_map(|pragma| match pragma.kind() {
            "identifier" => Some(text(cx, pragma)),
            "colon_expression" => child_by_field(pragma, "left").map(|key| text(cx, key)),
            "call" => child_by_field(pragma, "function").map(|key| text(cx, key)),
            _ => None,
        })
        .collect()
}

fn trailing_docs<'s>(
    cx: &Cx<'_, 's>,
    n: Node<'_>,
    doc: &mut Vec<&'s str>,
) -> Option<sloplint_core::facts::Pos> {
    let mut previous = *cx.levels.last()?.iter().rev().nth(1)?;
    let header = n.start_position();
    if previous.end_position().row + 1 != header.row {
        return None;
    }
    while !COMMENT_KINDS.contains(&previous.kind()) {
        previous = last_named_child(previous)?;
    }
    let mut row = header.row;
    let mut pos = None;
    let mut current = Some(previous);
    while let Some(comment) = current {
        let start = comment.start_position();
        if !COMMENT_KINDS.contains(&comment.kind())
            || start.column != header.column
            || comment.end_position().row + 1 != row
        {
            break;
        }
        let line = text(cx, comment);
        if !is_directive_comment(line) {
            doc.push(line);
            pos = Some(pos_of(comment));
        }
        row = start.row;
        current = comment.prev_named_sibling();
    }
    doc.reverse();
    pos
}

fn body_docs<'t>(n: Node<'t>, body: Node<'t>) -> Vec<Node<'t>> {
    let mut docs: Vec<Node<'t>> = named_children(n)
        .into_iter()
        .filter(|child| DOC_KINDS.contains(&child.kind()) && child.end_byte() <= body.start_byte())
        .collect();
    docs.extend(
        named_children(body)
            .into_iter()
            .take_while(|child| DOC_KINDS.contains(&child.kind())),
    );
    docs
}

fn sole_call(body: Node<'_>) -> Option<usize> {
    let mut statements = named_children(body)
        .into_iter()
        .filter(|child| !COMMENT_KINDS.contains(&child.kind()));
    let only = statements.next()?;
    if statements.next().is_some() {
        return None;
    }
    let call = if only.kind() == "return_statement" {
        only.named_child(0)?
    } else {
        only
    };
    CALL_KINDS.contains(&call.kind()).then(|| call.id())
}

fn params_of<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> Vec<Param<'s>> {
    let Some(list) = child_by_field(n, "parameters") else {
        return Vec::new();
    };
    let mut params = Vec::new();
    for declaration in named_children(list) {
        let ty = child_by_field(declaration, "type");
        let value = child_by_field(declaration, "value");
        let mut names = Vec::new();
        for names_list in named_children(declaration) {
            if names_list.kind() == "symbol_declaration_list" {
                declared_names(names_list, &mut names);
            }
        }
        params.extend(names.into_iter().map(|name| Param {
            name: name_text(cx, name),
            ty: ty.map(|ty| trimmed(cx, ty)),
            primitive_kind: ty.map_or(PrimitiveKind::Other, |ty| primitive_of(cx, ty)),
            has_default: value.is_some(),
            bool_default: value.is_some_and(|value| matches!(text(cx, value), "true" | "false")),
            keyword_only: false,
            is_variadic: ty.is_some_and(|ty| trimmed(cx, ty).starts_with("varargs[")),
        }));
    }
    params
}

fn primitive_of(cx: &Cx<'_, '_>, ty: Node<'_>) -> PrimitiveKind {
    let Some(name) = ty
        .named_child(0)
        .filter(|inner| inner.kind() == "identifier")
    else {
        return PrimitiveKind::Other;
    };
    match text(cx, name) {
        "string" | "cstring" => PrimitiveKind::Str,
        "bool" => PrimitiveKind::Bool,
        "int" | "int8" | "int16" | "int32" | "int64" | "uint" | "uint8" | "uint16" | "uint32"
        | "uint64" | "Natural" | "Positive" => PrimitiveKind::Int,
        "float" | "float32" | "float64" => PrimitiveKind::Float,
        _ => PrimitiveKind::Other,
    }
}
