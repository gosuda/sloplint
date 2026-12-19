use std::collections::HashMap;

use sloplint_core::facts::{ScrutineeKind, WildcardArm};
use tree_sitter::Node;

use crate::hooks::{
    Cx, any_named_child, child_by_field, find_named_child, has_child_kind, pos_of, text,
};

fn scrutinee(cx: &Cx<'_, '_>) -> ScrutineeKind {
    let subject = cx.ancestors().find_map(|host| match host.kind() {
        "switch_statement" => child_by_field(host, "value"),
        "switch_expression" => find_named_child(host, |child| !child.is_extra()),
        _ => None,
    });
    match subject.map(|node| node.kind()) {
        Some("identifier") => ScrutineeKind::Ident,
        Some("member_access_expression") => ScrutineeKind::Field,
        Some("generic_name" | "qualified_name") => ScrutineeKind::Path,
        _ => ScrutineeKind::Other,
    }
}

fn count_label<'s>(cx: &Cx<'_, 's>, arm: Node<'_>, counts: &mut HashMap<&'s str, u32>) {
    let Some(label) = find_named_child(arm, |child| !child.is_extra()) else {
        return;
    };
    let mut cursor = label.walk();
    loop {
        let node = cursor.node();
        match node.kind() {
            "member_access_expression" => {
                if let Some(owner) = child_by_field(node, "expression") {
                    *counts.entry(text(cx, owner)).or_default() += 1;
                }
            }
            "expression"
            | "pattern"
            | "constant_pattern"
            | "or_pattern"
            | "and_pattern"
            | "negated_pattern"
            | "parenthesized_pattern"
            | "recursive_pattern"
                if cursor.goto_first_child() =>
            {
                continue;
            }
            _ => {}
        }
        while !cursor.goto_next_sibling() {
            if !cursor.goto_parent() {
                return;
            }
        }
    }
}

fn variant_count(cx: &Cx<'_, '_>, arm: Node<'_>) -> u32 {
    let mut counts = HashMap::new();
    let mut active = arm.id();
    for container in cx.ancestors() {
        if child_by_field(container, "alternative").is_some_and(|alt| alt.id() == active) {
            active = container.id();
            continue;
        }
        let mut cursor = container.walk();
        for sibling in container.named_children(&mut cursor) {
            if sibling.kind() == arm.kind() && sibling.id() != arm.id() {
                count_label(cx, sibling, &mut counts);
            }
        }
        if matches!(container.kind(), "switch_body" | "switch_expression") {
            break;
        }
        active = container.id();
    }
    counts.into_values().max().unwrap_or(0)
}

pub(crate) fn match_arm<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> Option<WildcardArm> {
    if !matches!(n.kind(), "switch_section" | "switch_expression_arm") {
        return None;
    }
    let default_section = n.kind() == "switch_section" && has_child_kind(n, "default");
    if !default_section && !any_named_child(n, |c| c.kind() == "discard") {
        return None;
    }
    let variant_count = variant_count(cx, n);
    Some(WildcardArm {
        pos: pos_of(n),
        enum_like: variant_count >= 2,
        scrutinee: scrutinee(cx),
        variant_count,
        has_nullable_ctor: false,
    })
}
