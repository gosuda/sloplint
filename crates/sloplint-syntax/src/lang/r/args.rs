use sloplint_core::facts::{Arg, ArgShape};
use tree_sitter::Node;

use super::argument_nodes;
use crate::hooks::{
    Cx, binary_concat, binary_operands, child_by_field, narrow, pos_of, string_arg_shape, trimmed,
};

pub(super) fn call_args<'s>(cx: &Cx<'_, 's>, call: Node<'_>) -> Vec<Arg<'s>> {
    argument_nodes(call)
        .into_iter()
        .map(|argument| match child_by_field(argument, "value") {
            Some(value) => arg(shape_of(cx, value), value),
            None => arg(ArgShape::Other, argument),
        })
        .collect()
}

fn arg<'s>(shape: ArgShape<'s>, n: Node<'_>) -> Arg<'s> {
    Arg {
        shape,
        start_line: pos_of(n).line,
        end_line: narrow(n.end_position().row) + 1,
    }
}

fn str_static(cx: &Cx<'_, '_>, n: Node<'_>) -> u32 {
    let ArgShape::Str { longest_static } = string_arg_shape(cx, n, &["string_content"]) else {
        return 0;
    };
    longest_static
}

fn concat_static(cx: &Cx<'_, '_>, n: Node<'_>) -> u32 {
    let mut longest = 0;
    let mut current = n;
    while let Some([left, right]) = binary_operands(cx, current, "+") {
        if right.kind() == "string" {
            longest = longest.max(str_static(cx, right));
        }
        if left.kind() == "string" {
            return longest.max(str_static(cx, left));
        }
        if left.kind() != current.kind() {
            break;
        }
        current = left;
    }
    longest
}

fn shape_of<'s>(cx: &Cx<'_, 's>, value: Node<'_>) -> ArgShape<'s> {
    match value.kind() {
        "string" => string_arg_shape(cx, value, &["string_content"]),
        "binary_operator" if binary_concat(cx, value, "+", &["string"]) => ArgShape::Concat {
            longest_static: concat_static(cx, value),
        },
        "function_definition" | "braced_expression" => ArgShape::CodeBody,
        "identifier" => ArgShape::Ident(trimmed(cx, value)),
        _ => ArgShape::Other,
    }
}
