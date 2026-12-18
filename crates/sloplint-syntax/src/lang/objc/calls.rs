//! ObjC call heads, message targets, and argument shapes.

use sloplint_core::facts::{Arg, ArgShape};
use tree_sitter::Node;

use crate::hooks::{
    Cx, Link, child_by_field, find_named_child, first_named_child, named_children, narrow, text,
};
use crate::lang::c::string_shape;

pub(super) fn argument_value(node: Node<'_>) -> bool {
    !node.is_extra() && node.kind() != "type_qualifier"
}

const RECEIVER_CHAIN: u8 = 14;
const RECEIVER_IDENT: u8 = 15;

pub(crate) fn msg_root<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> Option<&'s str> {
    let root = cx.chain_root(RECEIVER_CHAIN, n, receiver_step);
    let leaf = cx.chain_root(RECEIVER_IDENT, n, leaf_step);
    (root == leaf && is_ident_text(root)).then_some(root)
}
fn is_ident_text(root: &str) -> bool {
    let mut chars = root.chars();
    match chars.next() {
        Some(first) if !first.is_ascii_digit() => {}
        _ => return false,
    }
    root.chars()
        .all(|c| !c.is_ascii() || c.is_ascii_alphanumeric() || c == '_' || c == '$')
}
fn receiver_step<'n>(current: Node<'n>) -> Link<'n> {
    if current.kind() == "message_expression" {
        return Link::Root(current);
    }
    if current.kind() == "field_expression"
        && let Some(next) = child_by_field(current, "argument")
    {
        return Link::Next(next);
    }
    Link::Root(current)
}
fn leaf_step<'n>(current: Node<'n>) -> Link<'n> {
    if current.kind() == "message_expression" {
        return Link::Root(current);
    }
    if current.kind() == "field_expression"
        && let Some(next) = child_by_field(current, "argument")
    {
        return Link::Next(next);
    }
    if current.kind() == "identifier" {
        return Link::Root(current);
    }
    match first_named_child(current) {
        Some(inner) => Link::Next(inner),
        None => Link::Root(current),
    }
}
pub(crate) fn first_selector<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> Option<&'s str> {
    child_by_field(n, "receiver")?;
    let mut cursor = n.walk();
    n.children_by_field_name("method", &mut cursor)
        .find(|c| c.kind() == "identifier")
        .map(|c| text(cx, c))
}
pub(super) fn call_expression(node: Node<'_>) -> Option<Node<'_>> {
    if node.kind() == "message_call_head" {
        node.parent()
    } else {
        Some(node)
    }
}

pub(super) fn arguments(node: Node<'_>) -> Option<Node<'_>> {
    child_by_field(call_expression(node)?, "arguments")
}

pub(crate) fn message_args<'s>(cx: &Cx<'_, 's>, node: Node<'_>) -> Vec<Arg<'s>> {
    let mut cursor = node.walk();
    let mut args: Vec<_> = node
        .children_by_field_name("argument", &mut cursor)
        .map(|arg| mk_arg(cx, arg))
        .collect();
    if node.kind() == "message_prefix"
        && let Some(parent) = node.parent()
    {
        let tail = arguments(parent)
            .and_then(|args| find_named_child(args, |child| child.kind() == "message_tail"))
            .unwrap_or(parent);
        let mut cursor = tail.walk();
        args.extend(
            tail.children_by_field_name("argument", &mut cursor)
                .map(|arg| mk_arg(cx, arg)),
        );
    }
    args
}
fn mk_arg<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> Arg<'s> {
    Arg {
        shape: arg_shape(cx, n),
        start_line: narrow(n.start_position().row) + 1,
        end_line: narrow(n.end_position().row) + 1,
    }
}
pub(crate) fn call_args<'s>(cx: &Cx<'_, 's>, args_node: Node<'_>) -> Vec<Arg<'s>> {
    let mut args = Vec::new();
    for c in named_children(args_node) {
        if !argument_value(c) {
            continue;
        }
        args.push(mk_arg(cx, c));
    }
    args
}
fn arg_shape<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> ArgShape<'s> {
    match n.kind() {
        "identifier" => ArgShape::Ident(text(cx, n)),
        "compound_literal_expression" => {
            child_by_field(n, "value").map_or(ArgShape::Other, init_arg_shape)
        }
        "initializer_list" => init_arg_shape(n),
        "array_literal" => array_arg_shape(n),
        "dictionary_literal" => ArgShape::Other,
        "block_literal" => ArgShape::CodeBody,
        _ => string_shape(cx, n),
    }
}
fn init_arg_shape<'s>(n: Node<'_>) -> ArgShape<'s> {
    let mut code = false;
    for c in named_children(n) {
        match c.kind() {
            "comment" => {}
            "initializer_pair" => return ArgShape::Other,
            "block_literal" => code = true,
            "parenthesized_expression"
                if first_named_child(c).is_some_and(|inner| inner.kind() == "block_literal") =>
            {
                code = true;
            }
            _ => {}
        }
    }
    if code {
        return ArgShape::CodeBody;
    }
    ArgShape::Collection
}
fn array_arg_shape<'s>(n: Node<'_>) -> ArgShape<'s> {
    for c in named_children(n) {
        if c.kind() == "block_literal" {
            return ArgShape::CodeBody;
        }
    }
    ArgShape::Collection
}
