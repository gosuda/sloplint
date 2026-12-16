//! Resolve standard thread sleeps from imports and visible bindings.

use sloplint_core::facts::Pos;
use tree_sitter::Node;

use super::items::{decl_names, unquote};
use super::patterns::shadow_names;
use crate::hooks::{Cx, any_named_child, child_by_field, named_children, pos_of, text};
use crate::lang::java::sleeps::scopes;

pub(crate) fn blocking_sleep(n: Node<'_>, cx: &Cx<'_, '_>) -> Option<Pos> {
    if n.kind() != "call_expression" {
        return None;
    }
    let mut func = child_by_field(n, "function")?;
    if func.kind() == "generic_function" {
        func = child_by_field(func, "function")?;
    }
    let standard = match func.kind() {
        "field_expression"
            if child_by_field(func, "field")
                .is_some_and(|field| unquote(text(cx, field)) == "sleep") =>
        {
            let receiver = child_by_field(func, "value")?;
            match receiver_segments(cx, receiver).as_slice() {
                ["Thread"] => {
                    !scopes::shadowed(cx, n, "Thread", "import_declaration")
                        && !thread_import_conflict(cx, n)
                }
                // `_root_` anchors at the root package so a local `java` binding cannot redirect it.
                ["_root_", "java", "lang", "Thread"] => true,
                ["java", "lang", "Thread"] => {
                    !scopes::shadowed(cx, n, "java", "import_declaration")
                }
                _ => false,
            }
        }
        "identifier" if unquote(text(cx, func)) == "sleep" => {
            static_sleep_import(cx) && !shadowed(cx, n, "sleep")
        }
        _ => false,
    };
    if !standard {
        return None;
    }
    let args_node = child_by_field(n, "arguments")?;
    let collected: Vec<Node<'_>> = if args_node.kind() == "arguments" {
        named_children(args_node)
            .into_iter()
            .filter(|arg| !matches!(arg.kind(), "comment" | "block_comment"))
            .collect()
    } else {
        vec![args_node]
    };
    if collected.len() > 2 {
        return None;
    }
    let first = *collected.first()?;
    let second = collected.get(1).copied();
    let millis = int_value(first, cx);
    let nanos = second.and_then(|arg| int_value(arg, cx));
    if millis.is_some_and(|value| value < 0)
        || nanos.is_some_and(|value| !(0..=999_999).contains(&value))
        || (millis == Some(0) && (second.is_none() || nanos == Some(0)))
    {
        return None;
    }
    Some(pos_of(n))
}

/// Dotted receiver segments of `Thread.sleep` or `java.lang.Thread.sleep`.
fn receiver_segments<'s>(cx: &Cx<'_, 's>, mut current: Node<'_>) -> Vec<&'s str> {
    let mut segments = Vec::new();
    loop {
        match current.kind() {
            "identifier" | "this" => {
                segments.push(unquote(text(cx, current)));
                break;
            }
            "stable_identifier" | "stable_type_identifier" => {
                segments.extend(text(cx, current).split('.').map(unquote));
                break;
            }
            "field_expression" => {
                let Some(field) = child_by_field(current, "field") else {
                    return Vec::new();
                };
                segments.push(unquote(text(cx, field)));
                let Some(value) = child_by_field(current, "value") else {
                    return Vec::new();
                };
                current = value;
            }
            _ => return Vec::new(),
        }
    }
    segments.reverse();
    segments
}

fn thread_import_conflict(cx: &Cx<'_, '_>, at: Node<'_>) -> bool {
    cx.levels.iter().flatten().any(|&node| {
        node.kind() == "import_declaration"
            && node.end_byte() <= at.start_byte()
            && import_shadows_thread(cx, node)
    })
}

fn shadowed(cx: &Cx<'_, '_>, at: Node<'_>, name: &str) -> bool {
    for scope in cx.ancestors() {
        if scope.start_byte() > at.start_byte() || scope.end_byte() < at.end_byte() {
            continue;
        }
        if matches!(scope.kind(), "case_clause" | "for_expression") {
            let mut names = Vec::new();
            shadow_names(cx, scope, &mut names);
            if names.iter().any(|binder| unquote(binder) == name) {
                return true;
            }
        }
        if scope.kind() == "lambda_expression"
            && child_by_field(scope, "parameters")
                .is_some_and(|param| unquote(text(cx, param)) == name)
        {
            return true;
        }
        if any_named_child(scope, |node| match node.kind() {
            "import_declaration" => {
                name == "Thread"
                    && node.end_byte() <= at.start_byte()
                    && import_shadows_thread(cx, node)
            }
            "parameters" | "class_parameters" | "bindings" => {
                node.end_byte() <= at.start_byte()
                    && any_named_child(node, |param| {
                        matches!(param.kind(), "parameter" | "class_parameter" | "binding")
                            && child_by_field(param, "name")
                                .is_some_and(|id| unquote(text(cx, id)) == name)
                    })
            }
            _ => binds_term(cx, node, name),
        }) {
            return true;
        }
    }
    false
}

fn declarator_shadows_thread(segments: &[&str]) -> bool {
    segments.last() == Some(&"Thread")
        && segments != ["java", "lang", "Thread"]
        && segments != ["Thread"]
}

fn wildcard_shadows_thread(prefix: &[&str]) -> bool {
    prefix.last() != Some(&"Thread") && !matches!(prefix, [] | ["java", "lang"] | ["scala"])
}

fn selector_shadows_thread(cx: &Cx<'_, '_>, prefix: &[&str], selector: Node<'_>) -> bool {
    match selector.kind() {
        "identifier" | "operator_identifier" => {
            let mut full = prefix.to_vec();
            full.push(unquote(text(cx, selector)));
            declarator_shadows_thread(&full)
        }
        "as_renamed_identifier" | "arrow_renamed_identifier" => {
            let Some(name_node) = child_by_field(selector, "name") else {
                return false;
            };
            let original = unquote(text(cx, name_node));
            let mut full = prefix.to_vec();
            full.push(original);
            let Some(alias_node) = child_by_field(selector, "alias") else {
                return declarator_shadows_thread(&full);
            };
            let alias = unquote(text(cx, alias_node));
            (alias == "Thread" && full != ["java", "lang", "Thread"])
                || (original == "Thread" && full == ["java", "lang", "Thread"] && alias != "Thread")
        }
        "namespace_wildcard" => wildcard_shadows_thread(prefix),
        _ => false,
    }
}

fn import_shadows_thread(cx: &Cx<'_, '_>, n: Node<'_>) -> bool {
    let mut segments: Vec<&str> = Vec::new();
    let mut cursor = n.walk();
    for child in n.children(&mut cursor) {
        match child.kind() {
            "identifier" | "operator_identifier" => {
                let segment = unquote(text(cx, child));
                if !(segments.is_empty() && segment == "_root_") {
                    segments.push(segment);
                }
            }
            "," => {
                if declarator_shadows_thread(&segments) {
                    return true;
                }
                segments.clear();
            }
            "namespace_selectors" => {
                if any_named_child(child, |sel| selector_shadows_thread(cx, &segments, sel)) {
                    return true;
                }
                segments.clear();
            }
            "as_renamed_identifier" | "arrow_renamed_identifier" => {
                if selector_shadows_thread(cx, &segments, child) {
                    return true;
                }
                segments.clear();
            }
            "namespace_wildcard" => {
                if wildcard_shadows_thread(&segments) {
                    return true;
                }
                segments.clear();
            }
            _ => {}
        }
    }
    declarator_shadows_thread(&segments)
}

fn thread_prefix_root(prefix: &[&str]) -> Option<&'static str> {
    match prefix {
        ["java", "lang", "Thread"] => Some("java"),
        ["Thread"] => Some("Thread"),
        _ => None,
    }
}

fn declarator_binds_sleep(segments: &[&str]) -> Option<&'static str> {
    match segments {
        ["java", "lang", "Thread", "sleep"] => Some("java"),
        ["Thread", "sleep"] => Some("Thread"),
        _ => None,
    }
}

fn selector_binds_sleep(
    cx: &Cx<'_, '_>,
    prefix: &[&str],
    selector: Node<'_>,
) -> Option<&'static str> {
    match selector.kind() {
        "identifier" | "operator_identifier" if unquote(text(cx, selector)) == "sleep" => {
            thread_prefix_root(prefix)
        }
        "as_renamed_identifier" | "arrow_renamed_identifier" => {
            let original = child_by_field(selector, "name")?;
            if unquote(text(cx, original)) != "sleep" {
                return None;
            }
            let bound = child_by_field(selector, "alias")
                .map(|alias| unquote(text(cx, alias)))
                .unwrap_or("sleep");
            if bound == "sleep" {
                thread_prefix_root(prefix)
            } else {
                None
            }
        }
        "namespace_wildcard" => thread_prefix_root(prefix),
        _ => None,
    }
}

fn static_sleep_root(cx: &Cx<'_, '_>, n: Node<'_>) -> Option<&'static str> {
    let mut segments: Vec<&str> = Vec::new();
    let mut cursor = n.walk();
    for child in n.children(&mut cursor) {
        match child.kind() {
            "identifier" | "operator_identifier" => {
                let segment = unquote(text(cx, child));
                if !(segments.is_empty() && segment == "_root_") {
                    segments.push(segment);
                }
            }
            "," => {
                if let Some(root) = declarator_binds_sleep(&segments) {
                    return Some(root);
                }
                segments.clear();
            }
            "namespace_selectors" => {
                let mut found = None;
                let mut sel_cursor = child.walk();
                for sel in child.children(&mut sel_cursor) {
                    if sel.is_named() {
                        found = selector_binds_sleep(cx, &segments, sel).or(found);
                    }
                }
                if found.is_some() {
                    return found;
                }
                segments.clear();
            }
            "as_renamed_identifier" | "arrow_renamed_identifier" => {
                if let Some(root) = selector_binds_sleep(cx, &segments, child) {
                    return Some(root);
                }
                segments.clear();
            }
            "namespace_wildcard" => {
                if let Some(root) = thread_prefix_root(&segments) {
                    return Some(root);
                }
                segments.clear();
            }
            _ => {}
        }
    }
    declarator_binds_sleep(&segments)
}

fn static_sleep_import(cx: &Cx<'_, '_>) -> bool {
    cx.levels.iter().flatten().any(|&node| {
        node.kind() == "import_declaration"
            && static_sleep_root(cx, node).is_some_and(|root| !shadowed(cx, node, root))
    })
}

fn binds_term(cx: &Cx<'_, '_>, node: Node<'_>, name: &str) -> bool {
    match node.kind() {
        "function_definition"
        | "function_declaration"
        | "object_definition"
        | "given_definition"
        | "enum_definition"
        | "val_declaration"
        | "var_declaration" => {
            let mut cursor = node.walk();
            node.children_by_field_name("name", &mut cursor)
                .any(|id| unquote(text(cx, id)) == name)
        }
        "class_definition" | "trait_definition" => {
            name == "Thread"
                && child_by_field(node, "name").is_some_and(|id| unquote(text(cx, id)) == name)
        }
        "val_definition" | "var_definition" => {
            let mut names = Vec::new();
            decl_names(cx, node, &mut names);
            names.iter().any(|(binder, _)| *binder == name)
        }
        _ => false,
    }
}

fn int_value(mut n: Node<'_>, cx: &Cx<'_, '_>) -> Option<i64> {
    let mut negative = false;
    loop {
        match n.kind() {
            "parenthesized_expression" => {
                let mut children = named_children(n).into_iter();
                n = children.next()?;
                if children.next().is_some() {
                    return None;
                }
            }
            "prefix_expression" => {
                // The operator is an anonymous token; the operand is the only named child.
                let operator = n.child(0)?;
                if operator.is_named() {
                    return None;
                }
                let mut children = named_children(n).into_iter();
                n = children.next()?;
                if children.next().is_some() {
                    return None;
                }
                match text(cx, operator) {
                    "-" => negative = !negative,
                    "+" => {}
                    _ => return None,
                }
            }
            "integer_literal" => return literal_value(text(cx, n), negative),
            _ => return None,
        }
    }
}

fn literal_value(raw: &str, negative: bool) -> Option<i64> {
    let digits = raw.replace('_', "");
    let digits = digits.strip_suffix(['L', 'l']).unwrap_or(&digits);
    let (radix, digits) = match digits.as_bytes() {
        [b'0', b'x' | b'X', ..] => (16, &digits[2..]),
        [b'0', b'b' | b'B', ..] => (2, &digits[2..]),
        _ => (10, digits),
    };
    let value = i64::from_str_radix(digits, radix).ok()?;
    Some(if negative {
        value.wrapping_neg()
    } else {
        value
    })
}
