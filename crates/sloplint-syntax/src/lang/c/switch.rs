use sloplint_core::facts::ScrutineeKind;
use tree_sitter::Node;

use crate::hooks::{
    Cx, child_by_field, first_named_child, narrow, only_named_child_matching, text,
};

pub(super) fn switch_scrutinee(switch: Node<'_>) -> ScrutineeKind {
    let cond = child_by_field(switch, "condition").and_then(|cond| {
        if cond.kind() == "parenthesized_expression" {
            first_named_child(cond)
        } else {
            Some(cond)
        }
    });
    match cond.map(|node| node.kind()) {
        Some("identifier") => ScrutineeKind::Ident,
        Some("field_expression") => ScrutineeKind::Field,
        _ => ScrutineeKind::Other,
    }
}
/// A label belongs to the innermost enclosing switch wherever it sits in that
/// switch's body (preprocessor groups, labeled statements, blocks); labels of
/// a nested switch stay with it. Counting names keeps a label repeated across
/// `#if`/`#else` arms one variant.
pub(super) fn case_labels<'s>(cx: &Cx<'_, 's>, body: Node<'_>) -> u32 {
    let mut names = Vec::new();
    let mut cursor = body.walk();
    loop {
        let node = cursor.node();
        if node.kind() == "case_statement"
            && let Some(name) = label_name(cx, node)
        {
            names.push(name);
        }
        if node.kind() != "switch_statement" && cursor.goto_first_child() {
            continue;
        }
        loop {
            if cursor.goto_next_sibling() {
                break;
            }
            if !cursor.goto_parent() {
                names.sort_unstable();
                names.dedup();
                return narrow(names.len());
            }
        }
    }
}
fn label_name<'s>(cx: &Cx<'_, 's>, label: Node<'_>) -> Option<&'s str> {
    let mut value = child_by_field(label, "value")?;
    while value.kind() == "parenthesized_expression" {
        value = only_named_child_matching(value, |child| child.kind() != "comment")?;
    }
    (value.kind() == "identifier").then(|| text(cx, value))
}
