use tree_sitter::Node;

use crate::hooks::{Cx, any_named_child, child_by_field, has_child_kind, text};

pub(crate) fn untyped_throws(n: Node<'_>, cx: &Cx<'_, '_>) -> bool {
    let Some((current, mut abstract_shadow)) = return_node(cx, n) else {
        return false;
    };
    if current.kind() != "constructed_type"
        || !has_child_kind(current, "(")
        || !has_child_kind(current, ",")
    {
        return false;
    }
    let mut cursor = current.walk();
    let mut parts = current
        .named_children(&mut cursor)
        .filter(|child| child.kind() != "comment");
    let Some(_success) = parts.next() else {
        return false;
    };
    let (Some(error), Some(result)) = (parts.next(), parts.next()) else {
        return false;
    };
    if parts.next().is_some()
        || !is_bare_type(cx, result, "result")
        || !is_bare_type(cx, error, "exn")
    {
        return false;
    }
    abstract_shadow = abstract_shadow
        || any_named_child(n, |child| {
            child.kind() == "abstract_type" && abstract_shadows(cx, child)
        });
    !abstract_shadow && !shadowed(cx)
}

fn abstract_shadows(cx: &Cx<'_, '_>, node: Node<'_>) -> bool {
    let mut cursor = node.walk();
    node.named_children(&mut cursor).any(|child| {
        if child.kind() == "type_constructor" {
            return matches!(text(cx, child), "result" | "exn");
        }
        let mut inner = child.walk();
        child.named_children(&mut inner).any(|part| {
            part.kind() == "type_constructor" && matches!(text(cx, part), "result" | "exn")
        })
    })
}

fn shadowed(cx: &Cx<'_, '_>) -> bool {
    cx.levels.iter().rev().any(|level| {
        let Some((&scope, previous)) = level.split_last() else {
            return false;
        };
        scope.kind() == "local_open_expression"
            || previous.iter().rev().any(|&node| shadows(cx, node))
    })
}

fn shadows(cx: &Cx<'_, '_>, node: Node<'_>) -> bool {
    match node.kind() {
        "include_module" | "include_module_type" => true,
        "open_module" | "open_module_signature" => {
            child_by_field(node, "module").is_none_or(|module| text(cx, module) != "Stdlib")
                || stdlib_rebound(cx, node.start_byte())
        }
        "type_definition" => any_named_child(node, |binding| {
            binding.kind() == "type_binding"
                && child_by_field(binding, "name")
                    .is_some_and(|name| matches!(text(cx, name), "result" | "exn"))
        }),
        _ => false,
    }
}

fn stdlib_rebound(cx: &Cx<'_, '_>, at: usize) -> bool {
    cx.levels.iter().any(|level| {
        level.iter().take_while(|n| n.start_byte() < at).any(|&n| {
            n.kind() == "module_definition"
                && any_named_child(n, |binding| {
                    binding.kind() == "module_binding"
                        && any_named_child(binding, |id| {
                            id.kind() == "module_name" && text(cx, id) == "Stdlib"
                        })
                })
        })
    })
}

fn return_node<'t>(cx: &Cx<'_, '_>, n: Node<'t>) -> Option<(Node<'t>, bool)> {
    let mut current = child_by_field(n, "type")?;
    let mut abstract_shadow = false;
    loop {
        if n.kind() == "value_specification" && current.kind() == "function_type" {
            current = child_by_field(current, "codomain")?;
            continue;
        }
        match current.kind() {
            "polymorphic_type" => {
                abstract_shadow = abstract_shadow
                    || any_named_child(current, |child| {
                        child.kind() == "abstract_type" && abstract_shadows(cx, child)
                    });
                current = child_by_field(current, "type")?;
            }
            "parenthesized_type" => {
                let mut cursor = current.walk();
                current = current
                    .named_children(&mut cursor)
                    .find(|child| child.kind() != "comment")?;
            }
            _ => return Some((current, abstract_shadow)),
        }
    }
}

fn is_bare_type(cx: &Cx<'_, '_>, node: Node<'_>, name: &str) -> bool {
    let mut current = node;
    loop {
        match current.kind() {
            "parenthesized_type" => {
                let mut cursor = current.walk();
                let mut children = current
                    .named_children(&mut cursor)
                    .filter(|child| child.kind() != "comment");
                let Some(first) = children.next() else {
                    return false;
                };
                if children.next().is_some() {
                    return false;
                }
                current = first;
            }
            "type_constructor_path" => {
                let mut cursor = current.walk();
                let mut children = current
                    .named_children(&mut cursor)
                    .filter(|child| child.kind() != "comment");
                let Some(child) = children.next() else {
                    return false;
                };
                return children.next().is_none()
                    && child.kind() == "type_constructor"
                    && text(cx, child) == name;
            }
            "type_constructor" => {
                return current.named_child_count() == 0 && text(cx, current) == name;
            }
            _ => return false,
        }
    }
}
