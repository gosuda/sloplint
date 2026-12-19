use sloplint_core::facts::{Arg, ArgShape, AssertShape, Assertion, CallKind, FieldCopy};
use sloplint_core::text::{longest_static_chunk, longest_static_chunk_interp};
use tree_sitter::Node;

use super::{COMMENT_KINDS, STRING_KINDS, name_text, operator_text};
use crate::hooks::{
    CallHead, Cx, child_by_field, first_of_kind, ident_root, named_children, narrow, pos_of, slice,
    string_arg_shape, text, trimmed,
};

const COLLECTION_KINDS: &[&str] = &[
    "array_construction",
    "curly_construction",
    "tuple_construction",
];

const CODE_BODY_KINDS: &[&str] = &[
    "statement_list",
    "do_block",
    "proc_expression",
    "func_expression",
    "iterator_expression",
];

const DYNAMIC_NAMES: &[(&str, &str, usize)] = &[
    ("ident", "name", 0),
    ("newIdentNode", "i", 0),
    ("symAddr", "name", 1),
    ("checkedSymAddr", "name", 1),
];

pub(super) fn callee_of<'s>(
    cx: &Cx<'_, 's>,
    n: Node<'_>,
) -> Option<(&'s str, Option<&'s str>, bool)> {
    if n.kind() == "dot_generic_call" {
        let receiver = child_by_field(n, "first_argument")?;
        let function = child_by_field(n, "function")?;
        let callee = slice(cx.src, receiver.start_byte(), function.end_byte());
        return Some((callee, root_of(cx, receiver), is_path(receiver)));
    }
    let mut function = child_by_field(n, "function")?;
    if function.kind() == "bracket_expression" {
        function = child_by_field(function, "left")?;
    }
    Some((
        trimmed(cx, function),
        root_of(cx, function),
        is_path(function),
    ))
}

pub(super) fn is_path(mut n: Node<'_>) -> bool {
    while n.kind() == "dot_expression" {
        let Some(left) = child_by_field(n, "left") else {
            return false;
        };
        n = left;
    }
    matches!(n.kind(), "identifier" | "accent_quoted")
}

fn root_of<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> Option<&'s str> {
    ident_root(cx, n, &["left"]).map(|(root, _)| root)
}

pub(super) fn call_head<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> Option<CallHead<'s>> {
    let host = cx
        .parent()
        .filter(|parent| n.kind() == "generalized_string" && parent.kind() == "call")
        .unwrap_or(n);
    let block = child_by_field(host, "function")
        .filter(|function| function.kind() == "generalized_string")
        .filter(|_| {
            first_of_kind(host, &["argument_list"])
                .is_some_and(|args| first_of_kind(args, &["statement_list", "do_block"]).is_some())
        });
    if block.is_some() && host != n {
        return None;
    }
    let invocation = block.unwrap_or(n);
    let (callee, callee_root, is_simple_path) = callee_of(cx, invocation)?;
    let literal = (invocation.kind() == "generalized_string").then(|| Arg {
        shape: string_arg_shape(cx, invocation, &["string_content"]),
        start_line: pos_of(invocation).line,
        end_line: narrow(invocation.end_position().row) + 1,
    });
    let args = arguments(n).into_iter().map(|arg| Arg {
        shape: shape_of(cx, arg),
        start_line: pos_of(arg).line,
        end_line: narrow(arg.end_position().row) + 1,
    });
    Some(CallHead {
        callee,
        kind: CallKind::Plain,
        callee_root,
        is_simple_path,
        initializes_binding: initializes_binding(cx, n),
        args: literal.into_iter().chain(args).collect(),
    })
}

fn arguments(n: Node<'_>) -> Vec<Node<'_>> {
    let Some(list) = first_of_kind(n, &["argument_list"]) else {
        return Vec::new();
    };
    let mut cursor = list.walk();
    list.named_children(&mut cursor)
        .filter(|arg| !COMMENT_KINDS.contains(&arg.kind()))
        .collect()
}

fn argument<'t>(
    cx: &Cx<'_, '_>,
    args: &[Node<'t>],
    parameter: &str,
    position: usize,
) -> Option<Node<'t>> {
    for &arg in args {
        if arg.kind() == "equal_expression"
            && child_by_field(arg, "left").is_some_and(|name| name_text(cx, name) == parameter)
        {
            return child_by_field(arg, "right");
        }
    }
    args.get(position)
        .copied()
        .filter(|arg| arg.kind() != "equal_expression")
}

fn initializes_binding(cx: &Cx<'_, '_>, n: Node<'_>) -> bool {
    let Some(parent) = cx.parent() else {
        return false;
    };
    let holds = |field| child_by_field(parent, field).is_some_and(|value| value.id() == n.id());
    match parent.kind() {
        "variable_declaration" => holds("value"),
        "assignment" => {
            holds("right")
                && child_by_field(parent, "left").is_some_and(|left| left.kind() == "identifier")
        }
        _ => false,
    }
}

fn shape_of<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> ArgShape<'s> {
    match n.kind() {
        kind if STRING_KINDS.contains(&kind) => string_arg_shape(cx, n, &["string_content"]),
        kind if COLLECTION_KINDS.contains(&kind) => ArgShape::Collection,
        kind if CODE_BODY_KINDS.contains(&kind) => ArgShape::CodeBody,
        "generalized_string" => generalized_shape(cx, n),
        "prefix_expression" => prefix_shape(cx, n),
        "infix_expression" => concat_shape(cx, n),
        "identifier" => ArgShape::Ident(text(cx, n)),
        "equal_expression" | "colon_expression" => match child_by_field(n, "right") {
            Some(value) if value.kind() == "identifier" => ArgShape::NamedIdent(text(cx, value)),
            Some(value) => shape_of(cx, value),
            None => ArgShape::Other,
        },
        _ => ArgShape::Other,
    }
}

fn content_of<'s>(cx: &Cx<'_, 's>, literal: Node<'_>) -> &'s str {
    named_children(literal)
        .into_iter()
        .find(|child| child.kind() == "string_content")
        .map_or("", |content| text(cx, content))
}

fn generalized_shape<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> ArgShape<'s> {
    if child_by_field(n, "function")
        .is_some_and(|function| matches!(text(cx, function), "fmt" | "strformat.fmt"))
    {
        return ArgShape::Str {
            longest_static: longest_static_chunk_interp(content_of(cx, n)),
        };
    }
    ArgShape::Other
}

fn prefix_shape<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> ArgShape<'s> {
    let Some(operand) = named_children(n).pop() else {
        return ArgShape::Other;
    };
    match (operator_text(cx, n), operand.kind()) {
        (Some("&"), kind) if STRING_KINDS.contains(&kind) => ArgShape::Str {
            longest_static: longest_static_chunk_interp(content_of(cx, operand)),
        },
        (Some("@"), "array_construction") => ArgShape::Collection,
        _ => ArgShape::Other,
    }
}

fn concat_shape<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> ArgShape<'s> {
    let mut pieces = Vec::new();
    let mut pending = vec![n];
    while let Some(node) = pending.pop() {
        if STRING_KINDS.contains(&node.kind()) {
            pieces.push(content_of(cx, node));
        } else if node.kind() == "infix_expression" && operator_text(cx, node) == Some("&") {
            pending.extend(child_by_field(node, "left"));
            pending.extend(child_by_field(node, "right"));
        }
    }
    if pieces.is_empty() {
        return ArgShape::Other;
    }
    ArgShape::Concat {
        longest_static: longest_static_chunk(&pieces),
    }
}

pub(super) fn field_copy<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> Option<FieldCopy<'s>> {
    if n.kind() != "call" {
        return None;
    }
    let list = first_of_kind(n, &["argument_list"])?;
    let mut cursor = list.walk();
    let fields = list
        .named_children(&mut cursor)
        .filter(|arg| !COMMENT_KINDS.contains(&arg.kind()));
    let mut source = None;
    let mut count = 0;
    for field in fields {
        if field.kind() != "colon_expression" {
            return None;
        }
        let current = copied_from(cx, field);
        if count == 0 {
            source = current;
        } else if source != current {
            source = None;
        }
        count += 1;
    }
    (count > 0).then_some(FieldCopy {
        pos: pos_of(n),
        fields: count,
        source,
    })
}

fn copied_from<'s>(cx: &Cx<'_, 's>, field: Node<'_>) -> Option<&'s str> {
    let key = child_by_field(field, "left")?;
    let value = child_by_field(field, "right").filter(|value| value.kind() == "dot_expression")?;
    let source = child_by_field(value, "left")?;
    let mut prefix = source;
    while prefix.kind() == "dot_expression" {
        if child_by_field(prefix, "right")?.kind() != "identifier" {
            return None;
        }
        prefix = child_by_field(prefix, "left")?;
    }
    if prefix.kind() != "identifier" {
        return None;
    }
    let member = child_by_field(value, "right")?;
    (text(cx, member) == text(cx, key)).then(|| text(cx, source))
}

pub(super) fn dynamic_symbol(cx: &Cx<'_, '_>, n: Node<'_>) -> Option<&'static str> {
    if n.kind() != "call" {
        return None;
    }
    let function = child_by_field(n, "function")?;
    let receiver = (function.kind() == "dot_expression")
        .then(|| child_by_field(function, "left"))
        .flatten();
    let name = match receiver {
        Some(_) => child_by_field(function, "right")?,
        None => function,
    };
    let name = text(cx, name);
    let &(what, parameter, position) = DYNAMIC_NAMES
        .iter()
        .find(|(candidate, ..)| *candidate == name)?;
    let args = arguments(n);
    let operand = match receiver.filter(|_| args.len() <= position) {
        Some(receiver) if position == 0 => receiver,
        Some(_) => argument(cx, &args, parameter, position - 1)?,
        None => argument(cx, &args, parameter, position)?,
    };
    (!STRING_KINDS.contains(&operand.kind())).then_some(what)
}

pub(super) fn assertion(cx: &Cx<'_, '_>, n: Node<'_>) -> Option<Assertion> {
    if n.kind() != "call" {
        return None;
    }
    let (callee, ..) = callee_of(cx, n)?;
    if !matches!(callee, "assert" | "doAssert") {
        return None;
    }
    let args = arguments(n);
    let tested = argument(cx, &args, "cond", 0)?;
    let shape = match tested.kind() {
        "identifier" => AssertShape::BareName,
        "infix_expression" if matches!(operator_text(cx, tested), Some("==" | "!=")) => {
            AssertShape::TopEqNe
        }
        _ => AssertShape::Other,
    };
    Some(Assertion {
        pos: pos_of(n),
        has_message: argument(cx, &args, "msg", 1).is_some(),
        comparison: shape == AssertShape::TopEqNe,
        shape,
        in_typecheck: false,
        value_is_bool_literal: tested.kind() == "identifier"
            && matches!(text(cx, tested), "true" | "false"),
    })
}
