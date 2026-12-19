//! Call and pattern helpers for TypeScript.

use sloplint_core::facts::{Arg, ArgShape, Pos};
use tree_sitter::Node;

use crate::hooks::{
    Cx, binary_concat, binary_operands, child_by_field, code_children, find_named_child,
    named_children, narrow, only_named_child_matching, pos_of, rfind_named_child, sole_call_id,
    spine_has_call, string_arg_shape, text,
};

pub(crate) fn ts_call_stmt(n: Node<'_>) -> Option<usize> {
    let inner = match n.kind() {
        "return_statement" | "expression_statement" => {
            find_named_child(n, |child| child.kind() != "comment")?
        }
        _ => return None,
    };
    let mut cur = inner;
    loop {
        if cur.kind() == "call_expression" {
            return Some(cur.id());
        }
        if cur.kind() == "await_expression" {
            cur = find_named_child(cur, |child| child.kind() != "comment")?;
        } else {
            return None;
        }
    }
}

pub(crate) fn ts_sole_call(body: Node<'_>) -> Option<usize> {
    sole_call_id(
        body,
        |block| only_named_child_matching(block, |c| c.kind() != "comment"),
        ts_call_stmt,
    )
}

fn wrapped_target(n: Node<'_>) -> Option<Node<'_>> {
    match n.kind() {
        "parenthesized_expression"
        | "non_null_expression"
        | "as_expression"
        | "satisfies_expression" => find_named_child(n, |child| child.kind() != "comment"),
        "type_assertion" => rfind_named_child(n, |child| child.kind() != "comment"),
        _ => None,
    }
}

enum PatternRole {
    Binding,
    Write,
}

pub(crate) fn ts_pat<'s>(cx: &Cx<'_, 's>, n: Node<'_>, out: &mut Vec<(&'s str, Pos)>) {
    collect_pattern(cx, n, out, PatternRole::Binding);
}

pub(super) fn ts_write_targets<'s>(cx: &Cx<'_, 's>, n: Node<'_>, out: &mut Vec<(&'s str, Pos)>) {
    collect_pattern(cx, n, out, PatternRole::Write);
}

fn collect_pattern<'s>(
    cx: &Cx<'_, 's>,
    n: Node<'_>,
    out: &mut Vec<(&'s str, Pos)>,
    role: PatternRole,
) {
    let mut stack = Vec::new();
    let mut next = Some(n);
    while let Some(cur) = next {
        next = match cur.kind() {
            "identifier" | "shorthand_property_identifier_pattern" => {
                out.push((text(cx, cur), pos_of(cur)));
                None
            }
            "member_expression" | "subscript_expression" | "this"
                if matches!(role, PatternRole::Write) =>
            {
                out.extend(ts_root(cx, cur));
                None
            }
            "object_pattern" | "array_pattern" | "rest_pattern" => {
                stack.extend(named_children(cur));
                None
            }
            "pair_pattern" => child_by_field(cur, "value"),
            "assignment_pattern" | "object_assignment_pattern" => child_by_field(cur, "left"),
            _ => wrapped_target(cur),
        }
        .or_else(|| stack.pop());
    }
}

pub(crate) fn ts_declared<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> Vec<(&'s str, Pos)> {
    let mut out = Vec::new();
    for d in named_children(n) {
        if d.kind() != "variable_declarator" {
            continue;
        }
        if let Some(name) = child_by_field(d, "name") {
            ts_pat(cx, name, &mut out);
        }
    }
    out
}

pub(crate) fn ts_root<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> Option<(&'s str, Pos)> {
    let mut cur = n;
    loop {
        match cur.kind() {
            "identifier" | "this" => return Some((text(cx, cur), pos_of(cur))),
            "member_expression" | "subscript_expression" => cur = child_by_field(cur, "object")?,
            _ => cur = wrapped_target(cur)?,
        }
    }
}

pub(crate) fn callee_root<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> Option<&'s str> {
    let mut cur = n;
    loop {
        match cur.kind() {
            "identifier" | "this" | "super" => return Some(text(cx, cur)),
            "member_expression" | "subscript_expression" => {
                cur = child_by_field(cur, "object")?;
            }
            "parenthesized_expression"
            | "non_null_expression"
            | "as_expression"
            | "satisfies_expression" => cur = cur.named_child(0)?,
            _ => return None,
        }
    }
}

pub(crate) fn collapsed_callee<'s>(cx: &Cx<'_, 's>, func: Node<'_>) -> Option<&'s str> {
    if func.kind() != "member_expression" {
        return None;
    }
    let property = child_by_field(func, "property")?;
    if !matches!(
        property.kind(),
        "identifier" | "property_identifier" | "private_property_identifier"
    ) {
        return None;
    }
    spine_has_call(
        func,
        "object",
        &[
            "parenthesized_expression",
            "non_null_expression",
            "as_expression",
            "satisfies_expression",
        ],
    )
    .then_some(text(cx, property))
}

pub(crate) fn ts_shape<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> ArgShape<'s> {
    match n.kind() {
        "string" => string_arg_shape(cx, n, &["string_fragment"]),
        "template_string" => concat_shape(cx, n),
        "array" => array_shape(n),
        "object" => ArgShape::Other,
        "arrow_function" | "function_expression" | "generator_function" => ArgShape::CodeBody,
        "identifier" => ArgShape::Ident(text(cx, n)),
        _ if binary_concat(cx, n, "+", &["string", "template_string"]) => concat_shape(cx, n),
        _ => ArgShape::Other,
    }
}

fn concat_shape<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> ArgShape<'s> {
    let mut best = 0u32;
    let mut stack = vec![n];
    while let Some(cur) = stack.pop() {
        match cur.kind() {
            "binary_expression" => {
                if let Some(operands) = binary_operands(cx, cur, "+") {
                    stack.extend(operands);
                }
            }
            "parenthesized_expression" => {
                stack.extend(cur.named_child(0));
            }
            "string" | "template_string" => {
                if let ArgShape::Str { longest_static } =
                    string_arg_shape(cx, cur, &["string_fragment"])
                {
                    best = best.max(longest_static);
                }
            }
            _ => {}
        }
    }
    ArgShape::Concat {
        longest_static: best,
    }
}

fn array_shape(n: Node<'_>) -> ArgShape<'static> {
    let mut cursor = n.walk();
    for child in n.children(&mut cursor) {
        if matches!(
            child.kind(),
            "arrow_function" | "function_expression" | "generator_function" | "statement_block"
        ) {
            return ArgShape::CodeBody;
        }
    }
    ArgShape::Collection
}

pub(crate) fn ts_args<'s>(cx: &Cx<'_, 's>, args: Node<'_>) -> Vec<Arg<'s>> {
    let items = match args.kind() {
        "template_string" => vec![args],
        _ => code_children(args),
    };
    items
        .into_iter()
        .map(|c| Arg {
            shape: ts_shape(cx, c),
            start_line: pos_of(c).line,
            end_line: narrow(c.end_position().row) + 1,
        })
        .collect()
}
