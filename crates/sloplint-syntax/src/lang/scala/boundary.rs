use tree_sitter::Node;

use super::items::unquote;
use super::type_scope::type_name_shadowed;
use crate::hooks::{Cx, child_by_field, find_named_child, first_named_child, text};

pub(crate) fn untyped_throws(n: Node<'_>, cx: &Cx<'_, '_>) -> bool {
    let Some(return_type) = child_by_field(n, "return_type") else {
        return false;
    };
    let Some(ty) = unwrap_type(return_type) else {
        return false;
    };
    if ty.kind() != "generic_type" {
        return false;
    }
    let Some(head) = child_by_field(ty, "type").or_else(|| first_named_child(ty)) else {
        return false;
    };
    if head.kind() == "type_arguments" {
        return false;
    }
    let Some(args) = child_by_field(ty, "type_arguments")
        .or_else(|| find_named_child(ty, |c| c.kind() == "type_arguments"))
    else {
        return false;
    };
    let mut first = None;
    let mut count = 0usize;
    let mut cursor = args.walk();
    for child in args.named_children(&mut cursor) {
        if matches!(child.kind(), "comment" | "block_comment") {
            continue;
        }
        count += 1;
        if count == 1 {
            first = Some(child);
        }
        if count > 2 {
            return false;
        }
    }
    if count != 2 {
        return false;
    }
    let Some(first) = first else {
        return false;
    };
    let Some(head_shadow) = standard_head(cx, head) else {
        return false;
    };
    let Some(first) = unwrap_type(first) else {
        return false;
    };
    let Some(error_shadow) = standard_error(cx, first) else {
        return false;
    };
    head_shadow.is_none_or(|name| !type_name_shadowed(head, cx, name))
        && error_shadow.is_none_or(|name| !type_name_shadowed(first, cx, name))
}

fn standard_head(cx: &Cx<'_, '_>, head: Node<'_>) -> Option<Option<&'static str>> {
    if path_is(cx, head, &["Either"]) {
        Some(Some("Either"))
    } else if path_is(cx, head, &["scala", "Either"])
        || path_is(cx, head, &["scala", "util", "Either"])
    {
        Some(Some("scala"))
    } else if path_is(cx, head, &["_root_", "scala", "Either"])
        || path_is(cx, head, &["_root_", "scala", "util", "Either"])
    {
        Some(None)
    } else {
        None
    }
}

fn standard_error(cx: &Cx<'_, '_>, first: Node<'_>) -> Option<Option<&'static str>> {
    if path_is(cx, first, &["Throwable"]) {
        Some(Some("Throwable"))
    } else if path_is(cx, first, &["Exception"]) {
        Some(Some("Exception"))
    } else if path_is(cx, first, &["java", "lang", "Throwable"])
        || path_is(cx, first, &["java", "lang", "Exception"])
    {
        Some(Some("java"))
    } else if path_is(cx, first, &["_root_", "java", "lang", "Throwable"])
        || path_is(cx, first, &["_root_", "java", "lang", "Exception"])
    {
        Some(None)
    } else {
        None
    }
}

fn unwrap_type(mut n: Node<'_>) -> Option<Node<'_>> {
    while matches!(n.kind(), "annotated_type" | "parenthesized_type") {
        n = first_named_child(n)?;
    }
    Some(n)
}

fn path_is(cx: &Cx<'_, '_>, node: Node<'_>, expected: &[&str]) -> bool {
    let mut index = 0;
    path_matches(cx, node, expected, &mut index) && index == expected.len()
}

fn path_matches(cx: &Cx<'_, '_>, node: Node<'_>, expected: &[&str], index: &mut usize) -> bool {
    match node.kind() {
        "type_identifier" | "identifier" => segment_is(text(cx, node), expected, index),
        "scoped_type_identifier" | "stable_type_identifier" | "stable_identifier" => {
            if node.named_child_count() == 0 {
                return text(cx, node)
                    .split('.')
                    .all(|part| segment_is(part, expected, index));
            }
            let mut cursor = node.walk();
            node.named_children(&mut cursor).all(|child| {
                matches!(child.kind(), "comment" | "block_comment")
                    || path_matches(cx, child, expected, index)
            })
        }
        _ => false,
    }
}

fn segment_is(raw: &str, expected: &[&str], index: &mut usize) -> bool {
    let Some(part) = expected.get(*index) else {
        return false;
    };
    *index += 1;
    unquote(raw.trim()) == *part
}
