use sloplint_core::facts::{Param, PrimitiveKind, Visibility};
use tree_sitter::Node;

use super::imports::{items_of, same_spelling, split_alias};
use super::{COMMENT_KINDS, declared_names, module_level, name_text};
use crate::header_comments::is_directive_comment;
use crate::hooks::{
    Cx, FileSetKind, FunctionHead, child_by_field, last_named_child, named_children, pos_of,
    preceding_comments, text, trimmed,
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
    let params = params_of(cx, n);
    let return_type = child_by_field(n, "return_type").map(|ty| trimmed(cx, ty));
    let missing_annotations = missing_annotations_of(n.kind(), &params);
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
        params,
        shadow_params: Vec::new(),
        receiver: None,
        return_type,
        missing_annotations,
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

fn missing_annotations_of<'s>(kind: &str, params: &[Param<'s>]) -> Vec<&'s str> {
    if matches!(kind, "template_declaration" | "macro_declaration") {
        return Vec::new();
    }
    params
        .iter()
        .filter(|param| param.ty.is_none() && param.has_default)
        .map(|param| param.name)
        .collect()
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

pub(super) fn untyped_throws(cx: &Cx<'_, '_>, n: Node<'_>) -> bool {
    if matches!(n.kind(), "template_declaration" | "macro_declaration") {
        return false;
    }
    let Some(list) = child_by_field(n, "pragmas") else {
        return false;
    };
    named_children(list).into_iter().any(|pragma| {
        pragma.kind() == "colon_expression"
            && child_by_field(pragma, "left")
                .is_some_and(|left| same_spelling(text(cx, left), "raises"))
            && child_by_field(pragma, "right").is_some_and(|right| match right.kind() {
                "identifier" | "accent_quoted" | "dot_expression" => element_broad(cx, n, right),
                _ => named_children(right)
                    .into_iter()
                    .any(|child| element_broad(cx, n, child)),
            })
    })
}

fn element_broad(cx: &Cx<'_, '_>, func: Node<'_>, node: Node<'_>) -> bool {
    let broad =
        |name: &str| same_spelling(name, "CatchableError") || same_spelling(name, "Exception");
    match node.kind() {
        "identifier" | "accent_quoted" => {
            broad(text(cx, node)) && !shadowed(cx, func, text(cx, node))
        }
        "dot_expression" => {
            child_by_field(node, "left").is_some_and(|left| same_spelling(text(cx, left), "system"))
                && !locally_bound(cx, func, "system")
                && child_by_field(node, "right").is_some_and(|right| {
                    matches!(right.kind(), "identifier" | "accent_quoted") && broad(text(cx, right))
                })
        }
        _ => false,
    }
}

fn shadowed(cx: &Cx<'_, '_>, func: Node<'_>, name: &str) -> bool {
    locally_bound(cx, func, name)
        || cx.ancestors().any(|scope| locally_bound(cx, scope, name))
        || module_shadow_names(cx)
            .iter()
            .any(|bound| same_spelling(bound, name))
}

fn locally_bound(cx: &Cx<'_, '_>, decl: Node<'_>, name: &str) -> bool {
    params_of(cx, decl)
        .iter()
        .any(|param| same_spelling(param.name, name))
        || child_by_field(decl, "generic_parameters")
            .is_some_and(|params| generic_binds(cx, params, name))
}

fn generic_binds(cx: &Cx<'_, '_>, params: Node<'_>, name: &str) -> bool {
    let mut names = Vec::new();
    let lists = named_children(params)
        .into_iter()
        .flat_map(named_children)
        .filter(|list| list.kind() == "symbol_declaration_list");
    for list in lists {
        declared_names(list, &mut names);
    }
    names
        .into_iter()
        .any(|n| same_spelling(name_text(cx, n), name))
}

fn module_shadow_names<'a, 's>(cx: &'a Cx<'_, 's>) -> &'a [&'s str] {
    cx.file_names(FileSetKind::Type, || {
        let Some(root) = cx.root() else {
            return Vec::new();
        };
        let mut names = Vec::new();
        let mut nodes = Vec::new();
        module_level(
            root,
            &["type_section", "include_statement", "import_from_statement"],
            &mut nodes,
        );
        for node in nodes {
            match node.kind() {
                "type_section" => names.extend(
                    named_children(node)
                        .into_iter()
                        .filter_map(|decl| {
                            crate::hooks::find_named_child(decl, |part| {
                                part.kind() == "type_symbol_declaration"
                            })
                        })
                        .filter_map(|symbol| child_by_field(symbol, "name"))
                        .map(|name| name_text(cx, name)),
                ),
                "include_statement" => names.extend(["CatchableError", "Exception"]),
                "import_from_statement" => {
                    let module = child_by_field(node, "module");
                    if module
                        .is_none_or(|m| !same_spelling(text(cx, m).trim_matches('"'), "system"))
                    {
                        names.extend(
                            items_of(node)
                                .into_iter()
                                .filter(|item| Some(item.id()) != module.map(|module| module.id()))
                                .filter_map(|item| {
                                    let (path, alias) = split_alias(cx, item);
                                    alias.or_else(|| {
                                        matches!(path.kind(), "identifier" | "accent_quoted")
                                            .then(|| text(cx, path))
                                    })
                                }),
                        );
                    }
                }
                _ => unreachable!("module_level returned an unselected declaration"),
            }
        }
        names
    })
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
