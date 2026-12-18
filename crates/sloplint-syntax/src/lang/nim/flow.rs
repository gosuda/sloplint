use sloplint_core::facts::Pos;
use tree_sitter::Node;

use super::COMMENT_KINDS;
use crate::hooks::{Cx, child_by_field, pos_of, rfind_named_child};

pub(crate) fn redundant_else(n: Node<'_>, cx: &Cx<'_, '_>) -> Option<Pos> {
    if n.kind() != "if" || !cx.parent().is_some_and(|p| p.kind() == "statement_list") {
        return None;
    }
    let alternative = child_by_field(n, "alternative").filter(|a| a.kind() == "else_branch")?;
    let consequence = child_by_field(n, "consequence")?;
    let last = rfind_named_child(consequence, |child| !COMMENT_KINDS.contains(&child.kind()))?;
    if !matches!(
        last.kind(),
        "return_statement" | "raise_statement" | "break_statement" | "continue_statement"
    ) {
        return None;
    }
    let body = child_by_field(alternative, "consequence")?;
    let mut cursor = body.walk();
    let mut nonempty = false;
    for statement in body.named_children(&mut cursor) {
        let kind = statement.kind();
        if kind.ends_with("_section") || kind.ends_with("_declaration") {
            return None;
        }
        nonempty |= !COMMENT_KINDS.contains(&kind);
    }
    nonempty.then(|| pos_of(alternative))
}
