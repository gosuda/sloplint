use crate::hooks::{Cx, pos_of};
use sloplint_core::facts::Pos;
use tree_sitter::Node;

fn arm_token(node: &Node<'_>) -> bool {
    !node.is_extra() && !matches!(node.kind(), ";" | "{" | "}")
}

fn starts_with_plain_label<'t>(mut arm: impl Iterator<Item = Node<'t>>) -> bool {
    arm.next().is_some_and(|node| node.kind() == "identifier")
        && arm.next().is_some_and(|node| node.kind() == ":")
        && arm.next().is_some_and(|stmt| stmt.is_named())
}

pub(super) fn redundant_else(n: Node<'_>, cx: &Cx<'_, '_>) -> Option<Pos> {
    let mut ancestors = cx.ancestors();
    if n.kind() != "pcal_if"
        || ancestors.next()?.kind() != "pcal_algorithm_body"
        || ancestors.next()?.kind() != "pcal_procedure"
    {
        return None;
    }
    let mut cursor = n.walk();
    let mut parts = n.children(&mut cursor).filter(arm_token);
    let delimiter = parts.find(|node| matches!(node.kind(), "then" | ")"))?;
    let consequence = parts.next()?;
    let keyword = parts.next().filter(|node| node.kind() == "else")?;
    let labelled = match (delimiter.kind(), consequence.kind()) {
        ("then", "pcal_return") => starts_with_plain_label(parts),
        (")", "pcal_algorithm_body") => {
            let alternative = parts
                .next()
                .filter(|node| node.kind() == "pcal_algorithm_body")?;
            let mut then_cursor = consequence.walk();
            let mut else_cursor = alternative.walk();
            consequence
                .children(&mut then_cursor)
                .filter(arm_token)
                .map(|node| node.kind())
                .eq(["pcal_return"])
                && starts_with_plain_label(alternative.children(&mut else_cursor).filter(arm_token))
        }
        _ => return None,
    };
    labelled.then(|| pos_of(keyword))
}
