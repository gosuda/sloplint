//! Cpp call heads, argument shapes, and assertion facts.

use sloplint_core::facts::{Arg, ArgShape, AssertShape, Assertion};
use tree_sitter::Node;

use crate::hooks::{Cx, child_by_field, named_children, pos_of, text};
use crate::lang::c::string_shape;
use crate::lang::c_family::{self, bin_op, first_arg};

pub(crate) fn callee_root<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> Option<&'s str> {
    let mut current = n;
    loop {
        match current.kind() {
            "identifier" | "namespace_identifier" | "this" | "base" => {
                return Some(text(cx, current));
            }
            "field_expression" => {
                let next = child_by_field(current, "argument")?;
                current = next
            }
            "member_access_expression" => {
                let next = child_by_field(current, "expression")?;
                current = next
            }
            "qualified_identifier" => {
                if let Some(scope) = child_by_field(current, "scope") {
                    current = scope;
                } else {
                    current = child_by_field(current, "name")?;
                }
            }
            _ => return None,
        }
    }
}

pub(crate) fn is_simple_path(n: Node<'_>) -> bool {
    let mut current = n;
    loop {
        match current.kind() {
            "identifier"
            | "field_identifier"
            | "namespace_identifier"
            | "type_identifier"
            | "this"
            | "base"
            | "destructor_name" => return true,
            "field_expression" => {
                let Some(next) = child_by_field(current, "argument") else {
                    return false;
                };
                current = next;
            }
            "member_access_expression" => {
                let Some(next) = child_by_field(current, "expression") else {
                    return false;
                };
                current = next;
            }
            "qualified_identifier" => return qualified_ok(current),
            _ => return false,
        }
    }
}

fn qualified_ok(n: Node<'_>) -> bool {
    let mut current = n;
    loop {
        if current.kind() != "qualified_identifier" {
            return false;
        }
        if child_by_field(current, "scope")
            .is_some_and(|s| !matches!(s.kind(), "namespace_identifier" | "identifier"))
        {
            return false;
        }
        match child_by_field(current, "name") {
            None => return false,
            Some(found) if found.kind() == "qualified_identifier" => current = found,
            Some(found) => {
                return matches!(
                    found.kind(),
                    "identifier" | "field_identifier" | "type_identifier" | "destructor_name"
                );
            }
        }
    }
}

pub(crate) fn call_args<'s>(cx: &Cx<'_, 's>, args_node: Node<'_>) -> Vec<Arg<'s>> {
    c_family::call_args(cx, args_node, arg_shape)
}

fn arg_shape<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> ArgShape<'s> {
    match n.kind() {
        "identifier" => ArgShape::Ident(text(cx, n)),
        "initializer_list" => init_shape(n),
        "lambda_expression" => ArgShape::CodeBody,
        _ => string_shape(cx, n),
    }
}

pub(crate) fn callee_text<'s>(cx: &Cx<'_, 's>, mut func: Node<'_>) -> &'s str {
    loop {
        match func.kind() {
            "call_expression" => match child_by_field(func, "function") {
                Some(next) => func = next,
                None => return text(cx, func),
            },
            "field_expression" => {
                if receiver_holds_call_or_index(func) {
                    return member_name(cx, func);
                }
                return text(cx, func);
            }
            _ => return text(cx, func),
        }
    }
}

fn receiver_holds_call_or_index(node: Node<'_>) -> bool {
    let mut current = node;
    loop {
        match current.kind() {
            "field_expression" => match child_by_field(current, "argument") {
                Some(next) => current = next,
                None => return false,
            },
            "call_expression" | "subscript_expression" => return true,
            "parenthesized_expression" => match current.named_child(0) {
                Some(next) => current = next,
                None => return false,
            },
            _ => return false,
        }
    }
}

fn member_name<'s>(cx: &Cx<'_, 's>, func: Node<'_>) -> &'s str {
    child_by_field(func, "field")
        .map(|name| text(cx, name))
        .unwrap_or_else(|| text(cx, func))
}

fn init_shape<'s>(n: Node<'_>) -> ArgShape<'s> {
    let mut code = false;
    for c in named_children(n) {
        if c.kind() == "initializer_pair" {
            return ArgShape::Other;
        }
        if c.kind() == "lambda_expression" {
            code = true;
        }
    }
    if code {
        ArgShape::CodeBody
    } else {
        ArgShape::Collection
    }
}

pub(crate) fn gtest_assert<'s>(cx: &Cx<'_, 's>, n: Node<'_>, callee: &'s str) -> Assertion {
    let mut has_message = false;
    if let Some(parent) = cx.parent()
        && parent.kind() == "binary_expression"
        && child_by_field(parent, "left").is_some_and(|l| l == n)
        && bin_op(cx, parent).is_some_and(|op| op == "<<")
    {
        has_message = true;
    }
    let suffix = &callee["ASSERT_".len()..];
    let comparison = matches!(suffix, "EQ" | "NE" | "STREQ" | "STRNE");
    Assertion {
        pos: pos_of(n),
        has_message,
        comparison,
        shape: if comparison {
            AssertShape::TopEqNe
        } else {
            AssertShape::Other
        },
        in_typecheck: false,
        value_is_bool_literal: false,
    }
}

pub(crate) fn catch2_assert<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> Assertion {
    let arg = first_arg(n).filter(|a| a.kind() == "binary_expression");
    let comparison = arg.is_some_and(|a| bin_op(cx, a).is_some_and(|op| op == "==" || op == "!="));
    Assertion {
        pos: pos_of(n),
        has_message: false,
        comparison,
        shape: if comparison {
            AssertShape::TopEqNe
        } else {
            AssertShape::Other
        },
        in_typecheck: false,
        value_is_bool_literal: false,
    }
}
