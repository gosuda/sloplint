use crate::hooks::{
    Cx, FunctionHead, child_by_field, first_named_child_matching, named_children,
    preceding_comments, trimmed,
};
use sloplint_core::facts::{Param, Pos, PrimitiveKind};
use tree_sitter::Node;

use super::{COMMENT_KINDS, is_test_path, name_of, tlaplus_visibility};

fn bound_params<'s>(cx: &Cx<'_, 's>, bound: Node<'_>, params: &mut Vec<Param<'s>>) {
    let (ty, primitive_kind) = match child_by_field(bound, "set").map(|set| set.kind()) {
        Some("boolean_set") => (Some("BOOLEAN"), PrimitiveKind::Bool),
        Some("string_set") => (Some("STRING"), PrimitiveKind::Str),
        _ => (None, PrimitiveKind::Other),
    };
    let mut cursor = bound.walk();
    for intro in bound.children_by_field_name("intro", &mut cursor) {
        match intro.kind() {
            "identifier" => params.push(Param {
                ty,
                primitive_kind,
                ..plain_param(cx, intro)
            }),
            "tuple_of_identifiers" => params.push(plain_param(cx, intro)),
            _ => {}
        }
    }
}

fn operator_params<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> Vec<Param<'s>> {
    let name_id = child_by_field(n, "name").map(|name| name.id());
    let mut params = Vec::new();
    for child in named_children(n) {
        if Some(child.id()) == name_id {
            continue;
        }
        match child.kind() {
            "identifier" => params.push(plain_param(cx, child)),
            "operator_declaration" => {
                if let Some(name) = child_by_field(child, "name") {
                    params.push(plain_param(cx, name));
                }
            }
            "operator_args" => {
                for arg in named_children(child) {
                    if arg.kind() == "identifier" {
                        params.push(plain_param(cx, arg));
                    }
                }
            }
            "quantifier_bound" => bound_params(cx, child, &mut params),
            _ => {}
        }
    }
    params
}

fn plain_param<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> Param<'s> {
    Param {
        name: trimmed(cx, n),
        ty: None,
        primitive_kind: PrimitiveKind::Other,
        has_default: false,
        bool_default: false,
        keyword_only: false,
        is_variadic: false,
    }
}

/// Single applied operator a definition forwards to: `Wrap(a) == Target(a)`
/// records the body so the passthrough rule can see the forward; inline
/// operators keep the non-simple call shape the rule ignores.
fn sole_body_call(n: Node<'_>) -> Option<usize> {
    let body = child_by_field(n, "definition")?;
    matches!(
        body.kind(),
        "bound_infix_op"
            | "bound_prefix_op"
            | "bound_postfix_op"
            | "bound_nonfix_op"
            | "bound_op"
            | "prefixed_op"
            | "function_evaluation"
    )
    .then_some(body.id())
}

fn function_head<'s>(
    cx: &Cx<'_, 's>,
    n: Node<'_>,
    name: (&'s str, Pos),
    params: Vec<Param<'s>>,
) -> FunctionHead<'s> {
    let (doc, doc_pos) = preceding_comments(cx, n, COMMENT_KINDS, &[]);
    FunctionHead {
        shadow_params: Vec::new(),
        name: name.0,
        name_pos: name.1,
        visibility: tlaplus_visibility(cx),
        signature_forced: false,
        entry_point: false,
        in_test: is_test_path(cx.path),
        is_overload: false,
        is_deprecated: false,
        is_decorated: false,
        is_trait_item: false,
        region: None,
        params,
        receiver: None,
        return_type: None,
        missing_annotations: Vec::new(),
        doc,
        doc_pos,
        sole_call: None,
    }
}

fn proc_params<'s>(cx: &Cx<'_, 's>, decl: Node<'_>) -> Vec<Param<'s>> {
    let mut params = Vec::new();
    for child in named_children(decl) {
        if child.kind() == "pcal_proc_var_decl"
            && let Some(name) = first_named_child_matching(child, &["identifier"])
        {
            params.push(plain_param(cx, name));
        }
    }
    params
}

pub(super) fn function<'s>(n: Node<'_>, cx: &Cx<'_, 's>) -> Option<FunctionHead<'s>> {
    match n.kind() {
        "operator_definition" | "function_definition" => {
            let name = name_of(cx, n)?;
            let params = operator_params(cx, n);
            let mut head = function_head(cx, n, name, params);
            head.sole_call = sole_body_call(n);
            Some(head)
        }
        "theorem" => {
            let name = name_of(cx, n)?;
            Some(function_head(cx, n, name, Vec::new()))
        }
        "pcal_macro" => {
            // `pcal_macro` wraps the `pcal_macro_decl` head plus the
            // macro body, so the Function role must sit on the wrapper
            // for the body to land inside the function scope.
            let decl = first_named_child_matching(n, &["pcal_macro_decl"])?;
            let name = name_of(cx, decl)?;
            let name_id = child_by_field(decl, "name").map(|named| named.id());
            let mut params = Vec::new();
            for child in named_children(decl) {
                if child.kind() == "identifier" && Some(child.id()) != name_id {
                    params.push(plain_param(cx, child));
                }
            }
            Some(function_head(cx, n, name, params))
        }
        "pcal_procedure" => {
            let decl = first_named_child_matching(n, &["pcal_proc_decl"])?;
            let name = name_of(cx, decl)?;
            let params = proc_params(cx, decl);
            Some(function_head(cx, n, name, params))
        }
        "pcal_process" => {
            let name = name_of(cx, n)?;
            Some(function_head(cx, n, name, Vec::new()))
        }
        _ => None,
    }
}
