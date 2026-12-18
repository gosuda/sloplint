use tree_sitter::Node;

use crate::hooks::{Cx, child_by_field, find_named_child, only_named_child_matching, text};
use crate::lang::c_family::{CPP_DECLARATORS, has_static, same_tokens};

pub(super) fn first_arm(n: Node<'_>) -> Option<(Node<'_>, Node<'_>)> {
    let arm = find_named_child(n, |c| c.kind().ends_with("_in_guarded_signature"))?;
    Some((arm, declarator(arm)?))
}

fn declarator(arm: Node<'_>) -> Option<Node<'_>> {
    only_named_child_matching(arm, |c| {
        c.kind() == "function_declarator" || CPP_DECLARATORS.wrap.contains(&c.kind())
    })
}

pub(super) fn signature<'t>(cx: &Cx<'_, '_>, n: Node<'t>) -> Option<(Node<'t>, Node<'t>)> {
    let (first, decl) = first_arm(n)?;
    let ty = child_by_field(first, "type");
    let local = has_static(cx, first);
    let qualifier = |node: Node<'_>| (node.kind() == "type_qualifier").then(|| text(cx, node));
    let mut left = first.walk();
    let mut arm = first;
    while let Some(next) = child_by_field(arm, "alternative") {
        let mut right = next.walk();
        let same_type = match (ty, child_by_field(next, "type")) {
            (Some(a), Some(b)) => same_tokens(cx, a, b),
            (None, None) => true,
            _ => false,
        };
        if !same_tokens(cx, decl, declarator(next)?)
            || !same_type
            || local != has_static(cx, next)
            || !first
                .named_children(&mut left)
                .filter_map(qualifier)
                .eq(next.named_children(&mut right).filter_map(qualifier))
        {
            return None;
        }
        arm = next;
    }
    Some((first, decl))
}
