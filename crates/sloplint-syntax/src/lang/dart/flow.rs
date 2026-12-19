use sloplint_core::facts::Pos;
use tree_sitter::Node;

use crate::hooks::{Cx, child_by_field, find_named_child, pos_of, rfind_named_child};

pub(crate) fn redundant_else(n: Node<'_>, cx: &Cx<'_, '_>) -> Option<Pos> {
    if n.kind() != "if_statement" {
        return None;
    }
    // `if (value case pattern)` binds pattern variables across the branches;
    // keep the else attached rather than reasoning about pattern scope.
    let mut cursor = n.walk();
    if n.children(&mut cursor).any(|child| child.kind() == "case") {
        return None;
    }
    if !cx.parent().is_some_and(|parent| parent.kind() == "block") {
        return None;
    }
    let alternative = child_by_field(n, "alternative")?;
    if alternative.kind() == "if_statement" {
        return None;
    }
    let consequence = child_by_field(n, "consequence")?;
    if !branch_exits(consequence) {
        return None;
    }
    if !branch_keeps_scope(alternative) {
        return None;
    }
    let mut cursor = n.walk();
    n.children(&mut cursor)
        .find(|child| child.kind() == "else")
        .map(pos_of)
}

fn branch_exits(consequence: Node<'_>) -> bool {
    if consequence.kind() == "block" {
        rfind_named_child(consequence, executable).is_some_and(is_terminal)
    } else {
        is_terminal(consequence)
    }
}

fn is_terminal(statement: Node<'_>) -> bool {
    match statement.kind() {
        "return_statement" | "break_statement" | "continue_statement" | "rethrow_statement" => true,
        "expression_statement" => {
            find_named_child(statement, |child| child.kind() == "throw_expression").is_some()
        }
        _ => false,
    }
}

fn branch_keeps_scope(alternative: Node<'_>) -> bool {
    if alternative.kind() == "block" {
        let mut found = false;
        let mut cursor = alternative.walk();
        for statement in alternative.named_children(&mut cursor) {
            if !executable(statement) {
                continue;
            }
            if statement.kind().ends_with("_declaration") || statement.kind() == "labeled_statement"
            {
                return false;
            }
            found = true;
        }
        found
    } else {
        if !executable(alternative) {
            return false;
        }
        !alternative.kind().ends_with("_declaration") && alternative.kind() != "labeled_statement"
    }
}

fn executable(n: Node<'_>) -> bool {
    !matches!(
        n.kind(),
        "comment"
            | "block_comment"
            | "documentation_comment"
            | "documentation_block_comment"
            | "empty_statement"
    )
}
