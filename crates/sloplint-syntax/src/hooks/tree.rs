use sloplint_core::facts::Pos;
use tree_sitter::Node;

use super::{Cx, child_by_field, pos_of, text};

pub(crate) fn any_preceding(
    n: Node<'_>,
    target: &str,
    skip: &[&str],
    mut hit: impl FnMut(Node<'_>) -> bool,
) -> bool {
    let mut cur = n.prev_sibling();
    while let Some(sib) = cur {
        if sib.kind() == target {
            if hit(sib) {
                return true;
            }
        } else if !skip.contains(&sib.kind()) {
            break;
        }
        cur = sib.prev_sibling();
    }
    false
}

pub(crate) fn earliest_preceding<'a>(n: Node<'a>, target: &str, skip: &[&str]) -> Option<Node<'a>> {
    let mut cur = n.prev_sibling();
    let mut found = None;
    while let Some(sib) = cur {
        if sib.kind() == target {
            found = Some(sib);
        } else if !skip.contains(&sib.kind()) {
            break;
        }
        cur = sib.prev_sibling();
    }
    found
}

pub(crate) fn ident_root<'s>(
    cx: &Cx<'_, 's>,
    n: Node<'_>,
    object_fields: &[&str],
) -> Option<(&'s str, Pos)> {
    let mut current = n;
    loop {
        if current.named_child_count() == 0 {
            return Some((text(cx, current), pos_of(current)));
        }
        let next = object_fields
            .iter()
            .find_map(|field| current.child_by_field_name(field))?;
        current = next;
    }
}

pub(crate) fn spine_has_call(n: Node<'_>, object_field: &str, transparent: &[&str]) -> bool {
    let mut current = n;
    loop {
        match current.kind() {
            "call_expression" | "new_expression" => return true,
            "member_expression" | "subscript_expression" | "selector_expression" => {
                let Some(next) = child_by_field(current, object_field) else {
                    return false;
                };
                current = next;
            }
            kind if transparent.contains(&kind) => {
                let Some(next) = current.named_child(0) else {
                    return false;
                };
                current = next;
            }
            _ => return false,
        }
    }
}

pub(crate) fn sole_call_id(
    body: Node<'_>,
    block_stmt: impl FnOnce(Node<'_>) -> Option<Node<'_>>,
    stmt_call: impl FnOnce(Node<'_>) -> Option<usize>,
) -> Option<usize> {
    if body.kind() == "call_expression" {
        return Some(body.id());
    }
    if body.kind() != "statement_block" {
        return None;
    }
    stmt_call(block_stmt(body)?)
}
