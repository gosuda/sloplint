//! `else` after an unconditional exit adds nesting without a reachable path.

use sloplint_core::facts::Pos;
use tree_sitter::Node;

use super::field_text;
use crate::hooks::{Cx, child_by_field, find_named_child, pos_of, rfind_named_child};

pub(crate) fn redundant_else(n: Node<'_>, cx: &Cx<'_, '_>) -> Option<Pos> {
    if (n.kind() != "if" && n.kind() != "unless") || !cx.parent().is_some_and(statement_position) {
        return None;
    }
    // An `elsif` chain tests another condition; only a terminal `else` is dead weight.
    let alternative = child_by_field(n, "alternative").filter(|a| a.kind() == "else")?;
    let consequence = child_by_field(n, "consequence")?;
    let last = rfind_named_child(consequence, |child| child.kind() != "comment")?;
    if !exits(cx, last) {
        return None;
    }
    find_named_child(alternative, |child| child.kind() != "comment")?;
    Some(pos_of(alternative))
}

/// The `if` value is discarded in a statement sequence, so removing `else`
/// and dedenting its body cannot change what the surrounding code observes.
fn statement_position(parent: Node<'_>) -> bool {
    matches!(
        parent.kind(),
        "program" | "body_statement" | "then" | "else" | "block_body" | "ensure" | "do"
    )
}

fn exits(cx: &Cx<'_, '_>, n: Node<'_>) -> bool {
    match n.kind() {
        "return" | "break" | "next" => true,
        // Paren-less calls share the method/receiver fields.
        "call" | "command_call" => exits_call(cx, n),
        _ => false,
    }
}

const EXIT_METHODS: [&str; 5] = ["raise", "fail", "exit", "abort", "exit!"];

fn exits_call(cx: &Cx<'_, '_>, n: Node<'_>) -> bool {
    let Some(name) = field_text(cx, n, "method").filter(|name| EXIT_METHODS.contains(name)) else {
        return false;
    };
    match field_text(cx, n, "receiver") {
        None => !shadows_exit(cx, name),
        Some("Kernel" | "::Kernel") => true,
        _ => false,
    }
}

fn shadows_exit(cx: &Cx<'_, '_>, name: &str) -> bool {
    let mut receiver = None;
    for owner in cx.ancestors() {
        match owner.kind() {
            "method" => receiver = Some(""),
            "singleton_method" => receiver = field_text(cx, owner, "object"),
            "singleton_class" if receiver == Some("") => receiver = field_text(cx, owner, "value"),
            "class" | "module" | "singleton_class" | "program" => {
                let target = receiver.unwrap_or(if owner.kind() == "program" {
                    ""
                } else {
                    "self"
                });
                return cx.literal_targets(
                    owner.id(),
                    || exit_overrides(cx, owner),
                    |methods| {
                        methods
                            .iter()
                            .any(|entry| entry.rsplit_once('.') == Some((target, name)))
                    },
                );
            }
            _ => {}
        }
    }
    false
}

fn exit_overrides(cx: &Cx<'_, '_>, owner: Node<'_>) -> Vec<String> {
    let mut methods = Vec::new();
    let body = child_by_field(owner, "body").unwrap_or(owner);
    let mut stack = vec![(body, "")];
    while let Some((node, receiver)) = stack.pop() {
        let receiver = match node.kind() {
            "class" | "module" => continue,
            "singleton_class" => field_text(cx, node, "value").unwrap_or("self"),
            "method" | "singleton_method" => {
                if let Some(name) =
                    field_text(cx, node, "name").filter(|name| EXIT_METHODS.contains(name))
                {
                    let target = field_text(cx, node, "object").unwrap_or(receiver);
                    methods.push(format!("{target}.{name}"));
                }
                continue;
            }
            _ => receiver,
        };
        let mut cursor = node.walk();
        stack.extend(
            node.named_children(&mut cursor)
                .map(|child| (child, receiver)),
        );
    }
    methods
}
