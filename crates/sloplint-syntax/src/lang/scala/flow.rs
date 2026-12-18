//! Report `else` after a branch that already exits.
//!
//! Scala `if` is an expression, so the finding only fires in statement
//! position with code after the `if`: a trailing `if` feeds its value to the
//! enclosing body, and dropping `else` there would change that value. Calls
//! such as `sys.error` are not syntax-proven exits, so they stay silent.

use sloplint_core::facts::Pos;
use tree_sitter::Node;

use crate::hooks::{Cx, child_by_field, named_children, pos_of};

const TERMINAL: &[&str] = &["return_expression", "throw_expression"];

pub(crate) fn redundant_else(n: Node<'_>, cx: &Cx<'_, '_>) -> Option<Pos> {
    if n.kind() != "if_expression" {
        return None;
    }
    let parent = cx.parent()?;
    if parent.kind() == "if_expression" {
        return None;
    }
    if !matches!(parent.kind(), "block" | "indented_block" | "template_body") {
        return None;
    }
    let alternative = child_by_field(n, "alternative")?;
    if alternative.kind() == "if_expression" {
        return None;
    }
    let consequence = child_by_field(n, "consequence")?;
    let last = last_statement(consequence)?;
    if !TERMINAL.contains(&last.kind()) {
        return None;
    }
    if !can_dedent(alternative) {
        return None;
    }
    if !has_following_code(n) {
        return None;
    }
    let mut cursor = n.walk();
    n.children(&mut cursor)
        .find(|child| !child.is_named() && child.kind() == "else")
        .map(|found| pos_of(found))
}

/// The last statement of a braced or indented block, or the branch itself for
/// a single-expression branch.
fn last_statement(n: Node<'_>) -> Option<Node<'_>> {
    if !matches!(n.kind(), "block" | "indented_block" | "template_body") {
        return Some(n);
    }
    named_children(n)
        .into_iter()
        .rev()
        .find(|child| !matches!(child.kind(), "comment" | "block_comment"))
}

fn can_dedent(n: Node<'_>) -> bool {
    if !matches!(n.kind(), "block" | "indented_block" | "template_body") {
        return true;
    }
    let mut found = false;
    let mut cursor = n.walk();
    for statement in n.named_children(&mut cursor) {
        match statement.kind() {
            "comment" | "block_comment" => continue,
            kind if kind.ends_with("_definition") || kind.ends_with("_declaration") => {
                return false;
            }
            _ => found = true,
        }
    }
    found
}

/// Code after the `if` proves the `if` result is discarded: without a
/// follower the `if` is the body tail and its value matters.
fn has_following_code(n: Node<'_>) -> bool {
    let mut sibling = n.next_named_sibling();
    while let Some(next) = sibling {
        if !matches!(next.kind(), "comment" | "block_comment" | "end_marker") {
            return true;
        }
        sibling = next.next_named_sibling();
    }
    false
}
