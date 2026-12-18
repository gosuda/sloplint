use sloplint_core::facts::{AmbientKind, Pos};
use tree_sitter::Node;

use crate::hooks::{Cx, FileSetKind, child_by_field, named_children, pos_of, text};

use super::is_bash_ident;

fn push_assign_name<'s>(cx: &Cx<'_, 's>, name: Node<'_>, out: &mut Vec<(&'s str, Pos)>) {
    if name.kind() == "variable_name" {
        out.push((text(cx, name), pos_of(name)));
    } else if name.kind() == "subscript"
        && let Some(inner) = child_by_field(name, "name")
    {
        out.push((text(cx, inner), pos_of(inner)));
    }
}

fn push_for_variable<'s>(cx: &Cx<'_, 's>, n: Node<'_>, out: &mut Vec<(&'s str, Pos)>) {
    if cx.in_forked_scope() {
        return;
    }
    let Some(var) = child_by_field(n, "variable") else {
        return;
    };
    if var.kind() == "variable_name" {
        out.push((text(cx, var), pos_of(var)));
    }
}

fn word_target(word: &str) -> Option<&str> {
    let (head, tail) = word.split_once('=')?;
    if tail.starts_with('=') {
        return None;
    }
    let head = head.strip_suffix(['+', '-', '*', '/', '%']).unwrap_or(head);
    is_bash_ident(head).then_some(head)
}

fn push_decl_command_names<'s>(cx: &Cx<'_, 's>, n: Node<'_>, out: &mut Vec<(&'s str, Pos)>) {
    for child in named_children(n) {
        if child.kind() == "variable_assignment" {
            if let Some(name) = child_by_field(child, "name") {
                push_assign_name(cx, name, out);
            }
        } else if child.kind() == "variable_name" {
            out.push((text(cx, child), pos_of(child)));
        }
    }
}

fn top_declared<'s>(cx: &Cx<'_, 's>) -> Vec<&'s str> {
    let Some(root) = cx.root() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut cursor = root.walk();
    if !cursor.goto_first_child() {
        return out;
    }
    loop {
        let node = cursor.node();
        if node.kind() == "function_definition" {
            if cursor.goto_next_sibling() {
                continue;
            }
        } else {
            if node.kind() == "declaration_command" {
                let mut names = Vec::new();
                push_decl_command_names(cx, node, &mut names);
                out.extend(names.into_iter().map(|(name, _)| name));
            }
            if cursor.goto_first_child() {
                continue;
            }
        }
        loop {
            if cursor.goto_next_sibling() {
                break;
            }
            if !cursor.goto_parent() {
                return out;
            }
        }
    }
}

pub(super) fn push_let_write<'s>(
    cx: &Cx<'_, 's>,
    n: Node<'_>,
    out: &mut Vec<(AmbientKind, &'s str, Pos)>,
) {
    let Some(name_node) = child_by_field(n, "name") else {
        return;
    };
    if text(cx, name_node) != "let" {
        return;
    }
    let declared = cx.file_names(FileSetKind::Scope, || top_declared(cx));
    if declared.is_empty() {
        return;
    }
    for child in named_children(n) {
        if child.id() == name_node.id() {
            continue;
        }
        if let Some(target) = word_target(text(cx, child))
            && declared.contains(&target)
        {
            out.push((AmbientKind::GlobalWrite, target, pos_of(child)));
        }
    }
}

pub(super) fn decl_keyword<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> &'s str {
    for i in 0..n.child_count() {
        if let Some(child) = n.child(i)
            && !child.is_named()
        {
            let keyword = text(cx, child);
            if matches!(
                keyword,
                "local" | "declare" | "typeset" | "export" | "readonly"
            ) {
                return keyword;
            }
        }
    }
    ""
}

fn decl_is_local_form<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> bool {
    if !matches!(decl_keyword(cx, n), "local" | "declare" | "typeset") {
        return false;
    }
    let mut words = named_children(n)
        .into_iter()
        .filter(|child| child.kind() == "word");
    !words.any(|word| {
        let flag = text(cx, word);
        flag.starts_with('-') && flag.contains('g')
    })
}

fn push_decl_names<'s>(cx: &Cx<'_, 's>, n: Node<'_>, out: &mut Vec<(&'s str, Pos)>) {
    if cx.ancestors().any(|a| a.kind() == "function_definition") && !decl_is_local_form(cx, n) {
        return;
    }
    push_decl_command_names(cx, n, out);
}

pub(super) fn decl_names<'s>(cx: &Cx<'_, 's>, n: Node<'_>, out: &mut Vec<(&'s str, Pos)>) {
    if n.kind() == "for_statement" {
        push_for_variable(cx, n, out);
        return;
    }
    if n.kind() == "variable_assignment" {
        if let Some(parent) = cx.parent() {
            let kind = parent.kind();
            if kind == "declaration_command" || kind == "command" {
                return;
            }
        }
        if cx.in_forked_scope() {
            return;
        }
        if let Some(name) = child_by_field(n, "name") {
            push_assign_name(cx, name, out);
        }
        return;
    }
    if n.kind() != "declaration_command" {
        return;
    }
    push_decl_names(cx, n, out);
}
