use tree_sitter::Node;

use sloplint_core::facts::PrimitiveKind;

use crate::hooks::{Cx, FileSetKind, FunctionHead, text};

use super::{code_children, head_name, is_module_level, lambda_init, module_forms, scope};

pub(super) fn apply<'s>(
    cx: &Cx<'_, 's>,
    n: Node<'_>,
    kids: &[Node<'_>],
    head: &mut FunctionHead<'s>,
) {
    let mut binding_typed = (is_module_level(cx) && externally_typed(cx, head.name))
        || head_name(cx, n) == Some("define/contract");
    if scope::typed(cx) {
        let colon_at = |nodes: &[Node<'_>], index: usize| {
            nodes
                .get(index)
                .is_some_and(|node| node.kind() == "symbol" && text(cx, *node) == ":")
        };
        if colon_at(kids, 2) {
            if kids.get(1).is_some_and(|second| second.kind() == "symbol") {
                binding_typed = true;
            }
            if let Some(ty) = kids.get(3) {
                head.return_type = Some(text(cx, *ty));
            }
        } else if let Some(lambda) = lambda_init(cx, kids) {
            let lambda_kids = code_children(lambda);
            if colon_at(&lambda_kids, 2)
                && let Some(ty) = lambda_kids.get(3)
            {
                head.return_type = Some(text(cx, *ty));
            }
        }
    }
    if scope::typed(cx) && !binding_typed {
        let mut missing: Vec<&'s str> = head
            .params
            .iter()
            .filter(|param| param.ty.is_none())
            .map(|param| param.name)
            .collect();
        if head.return_type.is_none() {
            missing.push("return");
        }
        head.missing_annotations = missing;
    }
}

fn externally_typed(cx: &Cx<'_, '_>, name: &str) -> bool {
    scope::typed(cx)
        && cx
            .file_names(FileSetKind::Annotation, || declared_names(cx))
            .binary_search(&name)
            .is_ok()
}

fn declared_names<'s>(cx: &Cx<'_, 's>) -> Vec<&'s str> {
    let mut out = Vec::new();
    let Some(root) = cx.root() else {
        return out;
    };
    for form in module_forms(cx, root) {
        if head_name(cx, form) == Some(":")
            && let Some(child) = super::code_child(form, 1).filter(|child| child.kind() == "symbol")
        {
            out.push(text(cx, child));
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}

pub(super) fn primitive_kind(annotation: &str) -> PrimitiveKind {
    match annotation {
        "String" => PrimitiveKind::Str,
        "Boolean" => PrimitiveKind::Bool,
        "Integer"
        | "Natural"
        | "Exact-Nonnegative-Integer"
        | "Exact-Positive-Integer"
        | "Positive-Integer"
        | "Nonnegative-Integer"
        | "Fixnum"
        | "Index"
        | "Byte" => PrimitiveKind::Int,
        "Float" | "Flonum" | "Real" | "Positive-Float" | "Nonnegative-Float" => {
            PrimitiveKind::Float
        }
        _ => PrimitiveKind::Other,
    }
}
