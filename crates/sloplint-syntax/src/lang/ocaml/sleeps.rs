use sloplint_core::{facts::Pos, lang::Lang};
use tree_sitter::Node;

use crate::hooks::{Cx, child_by_field, pos_of, text};

fn is_zero_number(node: Node<'_>, cx: &Cx<'_, '_>) -> bool {
    if node.kind() != "number" {
        return false;
    }
    let raw = text(cx, node).replace('_', "");
    !raw.is_empty() && raw.chars().all(|c| c == '0' || c == '.')
}

pub(crate) fn blocking_sleep(n: Node<'_>, cx: &Cx<'_, '_>) -> Option<Pos> {
    if cx.lang != Lang::Ocaml || n.kind() != "application_expression" {
        return None;
    }
    let func = child_by_field(n, "function")?;
    if !matches!(
        text(cx, func),
        "Unix.sleep" | "Unix.sleepf" | "Thread.delay"
    ) {
        return None;
    }
    if cx.ancestors().any(|ancestor| {
        matches!(
            ancestor.kind(),
            "module_type_of" | "attribute" | "item_attribute" | "floating_attribute"
        )
    }) {
        return None;
    }
    let mut cursor = n.walk();
    let mut args = n.children_by_field_name("argument", &mut cursor);
    let single = match (args.next(), args.next()) {
        (Some(only), None) => only,
        _ => return Some(pos_of(n)),
    };
    (!is_zero_number(single, cx)).then(|| pos_of(n))
}
