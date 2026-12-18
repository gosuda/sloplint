use tree_sitter::Node;

use crate::hooks::{
    Cx, DeclPieces, child_by_field, first_of_kind, has_child_kind, pos_of, slice, text,
};

pub(super) fn is_broad<'t>(cx: &Cx<'t, '_>, method: Node<'t>, mut ty: Node<'_>) -> bool {
    if ty.kind() == "annotated_type" {
        let Some(inner) = first_of_kind(ty, &["type_identifier", "scoped_type_identifier"]) else {
            return false;
        };
        ty = inner;
    }
    match ty.kind() {
        "scoped_type_identifier" => split_name(ty)
            .is_some_and(|(scope, name)| catchall(text(cx, name)) && java_lang(cx, scope)),
        "type_identifier" => {
            let name = text(cx, ty);
            catchall(name)
                && !std::iter::once(method)
                    .chain(cx.ancestors())
                    .any(|scope| shadows(cx, scope, name, method.start_byte()))
        }
        _ => false,
    }
}

fn catchall(name: &str) -> bool {
    matches!(name, "Exception" | "Throwable")
}

fn split_name(path: Node<'_>) -> Option<(Node<'_>, Node<'_>)> {
    if !matches!(
        path.kind(),
        "scoped_identifier" | "scoped_type_identifier" | "field_access"
    ) {
        return None;
    }
    let mut cursor = path.walk();
    let mut parts = path.named_children(&mut cursor).filter(|part| {
        !part.is_extra() && !matches!(part.kind(), "annotation" | "marker_annotation")
    });
    let (scope, name) = (parts.next()?, parts.next()?);
    (matches!(name.kind(), "identifier" | "type_identifier") && parts.next().is_none())
        .then_some((scope, name))
}

fn java_lang(cx: &Cx<'_, '_>, scope: Node<'_>) -> bool {
    split_name(scope).is_some_and(|(java, lang)| {
        matches!(java.kind(), "identifier" | "type_identifier")
            && text(cx, java) == "java"
            && text(cx, lang) == "lang"
    })
}

pub(in crate::lang::java) fn reflection_class(cx: &Cx<'_, '_>, receiver: Node<'_>) -> bool {
    if receiver.kind() == "identifier" {
        return text(cx, receiver) == "Class"
            && !cx
                .ancestors()
                .any(|scope| shadows(cx, scope, "Class", receiver.start_byte()));
    }
    split_name(receiver)
        .is_some_and(|(scope, name)| text(cx, name) == "Class" && java_lang(cx, scope))
}

fn shadows(cx: &Cx<'_, '_>, node: Node<'_>, name: &str, at: usize) -> bool {
    let (scope, visible_before) = match node.kind() {
        "program" | "class_body" | "interface_body" | "annotation_type_body" | "enum_body" => {
            (node, node.end_byte())
        }
        "block" | "constructor_body" | "switch_block" => (node, at),
        _ => {
            let Some(params) = child_by_field(node, "type_parameters") else {
                return false;
            };
            (params, params.end_byte())
        }
    };
    cx.members.decl_pieces(
        scope,
        || scope_bindings(cx, scope),
        |pieces| {
            pieces.names.iter().any(|&(start, len, _)| {
                start < visible_before && slice(cx.src, start, start + len) == name
            })
        },
    )
}

fn scope_bindings(cx: &Cx<'_, '_>, scope: Node<'_>) -> DeclPieces {
    let mut names = Vec::new();
    let mut record = |decl| {
        if let Some(id) = binding(cx, decl)
            && matches!(text(cx, id), "Throwable" | "Exception" | "Class")
        {
            names.push((id.start_byte(), id.end_byte() - id.start_byte(), pos_of(id)));
        }
    };
    let mut cursor = scope.walk();
    for child in scope.named_children(&mut cursor) {
        if matches!(
            child.kind(),
            "enum_body_declarations" | "switch_block_statement_group"
        ) {
            let mut inner = child.walk();
            for decl in child.named_children(&mut inner) {
                record(decl);
            }
        } else {
            record(child);
        }
    }
    DeclPieces {
        skipped: false,
        names,
    }
}

fn binding<'n>(cx: &Cx<'_, '_>, decl: Node<'n>) -> Option<Node<'n>> {
    match decl.kind() {
        "class_declaration"
        | "interface_declaration"
        | "annotation_type_declaration"
        | "enum_declaration"
        | "record_declaration" => child_by_field(decl, "name"),
        "type_parameter" => first_of_kind(decl, &["type_identifier"]),
        "import_declaration" if !has_child_kind(decl, "asterisk") => {
            let path = first_of_kind(decl, &["scoped_identifier"])?;
            let (scope, name) = split_name(path)?;
            (!java_lang(cx, scope)).then_some(name)
        }
        _ => None,
    }
}
