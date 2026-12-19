use sloplint_core::facts::Pos;
use tree_sitter::Node;

use super::syntax::COMMENT_KINDS;
use crate::hooks::{
    Cx, any_named_child, first_named_child_matching, first_of_kind, only_named_child_matching,
    pos_of, rfind_named_child,
};

/// `else` after a branch whose last statement is `return`, `throw`, `break`,
/// or `continue`. The alternative must be its own block, because dropping
/// `else` moves that block up one level.
pub(crate) fn redundant_else(n: Node<'_>, cx: &Cx<'_, '_>) -> Option<Pos> {
    if n.kind() != "if_statement" {
        return None;
    }
    let body = cx.parent().filter(|p| p.kind() == "statements")?;
    let consequence = first_named_child_matching(n, &["statements"])?;
    let last = rfind_named_child(consequence, executable)?;
    if last.kind() != "control_transfer_statement"
        || first_of_kind(last, &["return", "throw_keyword", "break", "continue"]).is_none()
    {
        return None;
    }
    let alternative = rfind_named_child(n, executable)?;
    if alternative == consequence || alternative.kind() != "statements" {
        return None;
    }
    if !any_named_child(alternative, executable)
        || any_named_child(alternative, |s| {
            s.kind().ends_with("_declaration") || s.kind() == "statement_label"
        })
    {
        return None;
    }
    if cx
        .parent_of(body)
        .is_some_and(|owner| owner.kind() == "lambda_literal")
        && only_named_child_matching(body, executable).is_some()
    {
        return None;
    }
    first_named_child_matching(n, &["else"]).map(pos_of)
}

fn executable(n: Node<'_>) -> bool {
    !COMMENT_KINDS.contains(&n.kind())
}
