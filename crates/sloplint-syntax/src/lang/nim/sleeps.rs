use std::collections::HashSet;

use sloplint_core::facts::Pos;
use tree_sitter::Node;

use super::{COMMENT_KINDS, FUNCTION_KINDS, declared_names, name_text, operator_text};
use crate::hooks::{
    Cx, FileSetKind, child_by_field, first_of_kind, named_children, only_named_child_matching,
    pos_of, text,
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum TargetKind {
    Module,
    Function,
}

pub(crate) fn blocking_sleep(n: Node<'_>, cx: &Cx<'_, '_>) -> Option<Pos> {
    if n.kind() != "call" {
        return None;
    }
    let function = child_by_field(n, "function")?;
    let (kind, name) = match function.kind() {
        "identifier" => (TargetKind::Function, text(cx, function)),
        "dot_expression" => {
            let left = child_by_field(function, "left")?;
            let right = child_by_field(function, "right")?;
            if left.kind() != "identifier" || text(cx, right) != "sleep" {
                return None;
            }
            (TargetKind::Module, text(cx, left))
        }
        _ => return None,
    };
    let slot = match kind {
        TargetKind::Module => FileSetKind::SleepModules,
        TargetKind::Function => FileSetKind::SleepFunctions,
    };
    let names = cx.file_names(slot, || imported_names(cx, kind));
    if names.binary_search(&name).is_err() {
        return None;
    }
    let list = first_of_kind(n, &["argument_list"])?;
    let args: Vec<_> = named_children(list)
        .into_iter()
        .filter(|arg| !COMMENT_KINDS.contains(&arg.kind()))
        .collect();
    if args.len() != 1 {
        return None;
    }
    let value = if args[0].kind() == "equal_expression" {
        child_by_field(args[0], "right")?
    } else {
        args[0]
    };
    if nonpositive_literal(value, cx) {
        return None;
    }
    Some(pos_of(n))
}

fn imported_names<'s>(cx: &Cx<'_, 's>, wanted: TargetKind) -> Vec<&'s str> {
    let Some(root) = cx.root() else {
        return Vec::new();
    };
    let mut modules = Vec::new();
    let mut functions = Vec::new();
    let mut shadowed = HashSet::new();
    let mut bindings = Vec::new();
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        match node.kind() {
            "import_statement" => {
                let excepted = excepted_names(cx, node);
                for item in import_items(node) {
                    for (is_os, binding) in os_specs(cx, item) {
                        if is_os {
                            modules.push(binding);
                            if !excepted.contains("sleep") {
                                functions.push("sleep");
                            }
                        }
                    }
                }
                continue;
            }
            "import_from_statement" => {
                if let Some(module) = child_by_field(node, "module") {
                    for (is_os, binding) in os_specs(cx, module) {
                        if !is_os {
                            continue;
                        }
                        let items = import_items(node);
                        if items.iter().any(|item| item.kind() == "nil_literal") {
                            modules.push(binding);
                        } else if items.iter().any(|item| text(cx, *item) == "sleep") {
                            functions.push("sleep");
                        }
                    }
                }
                continue;
            }
            kind if FUNCTION_KINDS.contains(&kind) => {
                bindings.extend(child_by_field(node, "name"));
                for field in ["parameters", "generic_parameters"] {
                    if let Some(list) = child_by_field(node, field) {
                        super::items::section_names(list, &mut bindings);
                    }
                }
            }
            "var_section" | "let_section" | "const_section" => {
                super::items::section_names(node, &mut bindings);
            }
            "for" => {
                if let Some(targets) = child_by_field(node, "left") {
                    declared_names(targets, &mut bindings);
                }
            }
            _ => {}
        }
        shadowed.extend(bindings.drain(..).map(|name| name_text(cx, name)));
        stack.extend(named_children(node));
    }
    let mut out = match wanted {
        TargetKind::Module => modules,
        TargetKind::Function => functions,
    };
    out.retain(|name| !shadowed.contains(name));
    out.sort_unstable();
    out.dedup();
    out
}

fn import_items(n: Node<'_>) -> Vec<Node<'_>> {
    let mut items = Vec::new();
    for child in named_children(n) {
        match child.kind() {
            "expression_list" => items.extend(
                named_children(child)
                    .into_iter()
                    .filter(|node| !COMMENT_KINDS.contains(&node.kind())),
            ),
            "except_clause" => {}
            kind if COMMENT_KINDS.contains(&kind) => {}
            _ => items.push(child),
        }
    }
    items
}

fn excepted_names<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> HashSet<&'s str> {
    let mut names = HashSet::new();
    for child in named_children(n) {
        if child.kind() == "except_clause" {
            for item in import_items(child) {
                names.insert(text(cx, item));
            }
        }
    }
    names
}

fn os_specs<'s>(cx: &Cx<'_, 's>, item: Node<'_>) -> Vec<(bool, &'s str)> {
    let (path, alias) = split_alias(cx, item);
    let prefix = if path.kind() == "prefix_expression" {
        child_by_field(path, "operator")
    } else {
        child_by_field(path, "left")
    };
    if let Some(prefix) = prefix
        && let Some(group) = first_of_kind(path, &["array_construction"])
    {
        let raw_prefix = text(cx, prefix).trim().trim_end_matches('/');
        return named_children(group)
            .into_iter()
            .filter(|member| !COMMENT_KINDS.contains(&member.kind()))
            .map(|member| {
                let (m, a) = split_alias(cx, member);
                let seg = text(cx, m).trim().trim_matches('"');
                let is_os = raw_prefix == "std" && seg == "os";
                (is_os, a.unwrap_or(seg))
            })
            .collect();
    }
    let raw = text(cx, path).trim().trim_matches('"');
    let is_os = matches!(raw, "os" | "std/os");
    let binding = alias.unwrap_or_else(|| raw.rsplit('/').next().unwrap_or(raw));
    vec![(is_os, binding)]
}

fn split_alias<'t, 's>(cx: &Cx<'_, 's>, item: Node<'t>) -> (Node<'t>, Option<&'s str>) {
    if child_by_field(item, "operator").is_some_and(|op| op.kind() == "as")
        && let Some(left) = child_by_field(item, "left")
        && let Some(right) = child_by_field(item, "right")
    {
        return (left, Some(text(cx, right)));
    }
    (item, None)
}

fn nonpositive_literal(mut n: Node<'_>, cx: &Cx<'_, '_>) -> bool {
    let mut negative = false;
    loop {
        match n.kind() {
            "integer_literal" => break,
            "parenthesized" => {}
            "prefix_expression" => match operator_text(cx, n) {
                Some("-") => negative = !negative,
                Some("+") => {}
                _ => return false,
            },
            _ => return false,
        }
        let Some(operand) = only_named_child_matching(n, |child| {
            child.kind() != "operator" && !COMMENT_KINDS.contains(&child.kind())
        }) else {
            return false;
        };
        n = operand;
    }
    let mut literal = text(cx, n);
    if let Some(magnitude) = literal.strip_prefix('-') {
        negative = !negative;
        literal = magnitude;
    }
    if negative {
        return true;
    }
    let digits = match literal.as_bytes() {
        [b'0', b'x' | b'X' | b'o' | b'O' | b'b' | b'B', ..] => &literal[2..],
        _ => literal,
    };
    digits
        .bytes()
        .take_while(|&byte| !matches!(byte, b'\'' | b'i' | b'I' | b'u' | b'U'))
        .all(|byte| matches!(byte, b'0' | b'_'))
}
