use sloplint_core::facts::Pos;
use tree_sitter::Node;

use super::is_comment;
use crate::hooks::{Cx, named_children, pos_of, rfind_named_child, slice, text};

fn follows_loop_header(mut statement: Node<'_>, cx: &Cx<'_, '_>) -> bool {
    while let Some(previous) = statement.prev_sibling() {
        let end = previous.end_byte();
        if slice(cx.src, end, statement.start_byte()).contains(';') {
            return false;
        }
        if is_comment(previous) {
            statement = previous;
            continue;
        }
        return text(cx, previous).ends_with(')')
            && previous
                .named_descendant_for_byte_range(end - 1, end)
                .is_some_and(|owner| matches!(owner.kind(), "while_statement" | "for_statement"));
    }
    false
}

fn branches(n: Node<'_>) -> Option<(Node<'_>, Node<'_>, Pos)> {
    let condition = n.child_by_field_name("condition")?;
    let mut cursor = n.walk();
    let mut children = n.children(&mut cursor);
    children.find(|child| *child == condition)?;
    let consequence = children.find(|child| child.is_named() && !is_comment(*child))?;
    let keyword = children.find(|child| !child.is_named() && child.kind() == "else")?;
    let alternative = children.find(|child| child.is_named() && !is_comment(*child))?;
    Some((consequence, alternative, pos_of(keyword)))
}

fn branch_exits(consequence: Node<'_>, cx: &Cx<'_, '_>) -> bool {
    let exit = if consequence.kind() == "block" {
        let Some(last) = rfind_named_child(consequence, |child| !is_comment(child)) else {
            return false;
        };
        if follows_loop_header(last, cx) {
            return false;
        }
        last
    } else {
        consequence
    };
    match exit.kind() {
        "return_expression" | "throw_expression" => true,
        "identifier" => matches!(text(cx, exit), "break" | "continue"),
        "labeled_expression" => exit
            .child(0)
            .is_some_and(|label| matches!(text(cx, label), "break@" | "continue@")),
        _ => false,
    }
}

fn is_statement_decl(kind: &str) -> bool {
    kind.ends_with("_declaration") || kind == "type_alias"
}

fn branch_keeps_scope(alternative: Node<'_>) -> bool {
    if alternative.kind() == "block" {
        let mut found = false;
        for stmt in named_children(alternative) {
            if is_comment(stmt) {
                continue;
            }
            if is_statement_decl(stmt.kind()) {
                return false;
            }
            found = true;
        }
        found
    } else {
        if alternative.kind() == "if_expression" {
            return false;
        }
        !is_statement_decl(alternative.kind())
            && !matches!(alternative.kind(), "line_comment" | "block_comment")
    }
}

pub(crate) fn redundant_else(n: Node<'_>, cx: &Cx<'_, '_>) -> Option<Pos> {
    if n.kind() != "if_expression" {
        return None;
    }
    let block = cx.parent().filter(|parent| parent.kind() == "block")?;
    if !cx.parent_of(block).is_some_and(|owner| {
        matches!(
            owner.kind(),
            "function_body"
                | "secondary_constructor"
                | "for_statement"
                | "while_statement"
                | "do_while_statement"
        )
    }) {
        return None;
    }
    let (consequence, alternative, else_pos) = branches(n)?;
    if alternative.kind() == "if_expression" {
        return None;
    }
    if !branch_keeps_scope(alternative) {
        return None;
    }
    if !branch_exits(consequence, cx) || follows_loop_header(n, cx) {
        return None;
    }
    Some(else_pos)
}
