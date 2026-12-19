//! Lean redundant `else` after a direct `return` in a discarded do-block guard.

use sloplint_core::facts::Pos;
use tree_sitter::Node;

use super::COMMENT_KINDS;
use super::calls::flatten_app;
use crate::hooks::{Cx, any_named_child, child_by_field, pos_of, text};

fn is_return(cx: &Cx<'_, '_>, branch: Node<'_>) -> bool {
    let (head, _) = flatten_app(branch);
    head.kind() == "identifier" && text(cx, head) == "return"
}

fn has_later_statement(n: Node<'_>) -> bool {
    let mut next = n.next_named_sibling();
    while let Some(sibling) = next {
        if !COMMENT_KINDS.contains(&sibling.kind()) {
            return true;
        }
        next = sibling.next_named_sibling();
    }
    false
}

/// Dedenting a `let` or `have` would extend its scope over the statements
/// after the guard.
fn declares(alternative: Node<'_>) -> bool {
    match alternative.kind() {
        "let" | "have" => true,
        "do_block" => any_named_child(alternative, |stmt| matches!(stmt.kind(), "let" | "have")),
        _ => false,
    }
}

/// A non-final `if c then return … else …` statement of a `do` block: the
/// alternative's value is discarded, so it can follow the guard unchanged.
/// Hypothesis binders and else-if chains stay.
pub(crate) fn redundant_else(cx: &Cx<'_, '_>, n: Node<'_>) -> Option<Pos> {
    if n.kind() != "if_then_else"
        || child_by_field(n, "hyp").is_some()
        || cx.parent()?.kind() != "do_block"
        || !has_later_statement(n)
        || !is_return(cx, child_by_field(n, "then")?)
    {
        return None;
    }
    let alternative = child_by_field(n, "else")?;
    if alternative.kind() == "if_then_else" || declares(alternative) {
        return None;
    }
    let mut cursor = n.walk();
    let keyword = n
        .children(&mut cursor)
        .find(|child| child.kind() == "else")?;
    Some(pos_of(keyword))
}
