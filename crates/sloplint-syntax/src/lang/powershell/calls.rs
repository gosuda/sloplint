mod words;

use sloplint_core::facts::{Arg, ArgShape, CallKind};
use sloplint_core::text::longest_static_chunk_with_escape;
use tree_sitter::Node;

use crate::hooks::{
    CallHead, Cx, any_named_child, child_by_field, find_named_child, first_named_child,
    first_named_child_matching, first_of_kind, named_children, narrow, slice, text, trimmed,
};

use super::funcs::{ps_var_name, single_named};
use super::{Quote, word_syntax};
use words::{ps_expandable_run, ps_word_shape};

#[derive(Clone, Copy)]
enum StringUse {
    Literal,
    Format,
}

fn here_body(raw: &str) -> &str {
    let Some((_, body)) = raw.split_once('\n') else {
        return "";
    };
    body.rsplit_once('\n').map_or("", |(content, _)| {
        content.strip_suffix('\r').unwrap_or(content)
    })
}

fn expandable_body<'s>(raw: &'s str, inner: Node<'_>) -> &'s str {
    if inner.kind() == "expandable_here_string_literal" {
        return here_body(raw);
    }
    if inner.child(0).is_some_and(|node| node.kind() == "\"\"") {
        return raw.strip_circumfix("\"\"", "\"\"").unwrap_or_default();
    }
    let mark = |ch| Quote::of(ch) == Some(Quote::Expandable);
    let Some(body) = raw.strip_prefix("`\"").or_else(|| raw.strip_prefix(mark)) else {
        return "";
    };
    body.strip_suffix("`\"")
        .or_else(|| body.strip_suffix(mark))
        .unwrap_or_default()
}

fn ps_string_shape<'s>(cx: &Cx<'_, 's>, n: Node<'_>, usage: StringUse) -> ArgShape<'s> {
    let Some(inner) = first_of_kind(
        n,
        &[
            "expandable_string_literal",
            "expandable_here_string_literal",
            "verbatim_here_string_characters",
        ],
    ) else {
        let body = Quote::Verbatim.body(text(cx, n)).unwrap_or_default();
        return ArgShape::Str {
            longest_static: narrow(Quote::Verbatim.literal_len(body)),
        };
    };
    let raw = text(cx, inner);
    if inner.kind() == "verbatim_here_string_characters" {
        return ArgShape::Str {
            longest_static: narrow(here_body(raw).chars().count()),
        };
    }
    let here = inner.kind() == "expandable_here_string_literal";
    let body = expandable_body(raw, inner);
    let measure = |segment: &str| match usage {
        StringUse::Literal => ps_expandable_run(segment, (!here).then_some(Quote::Expandable)),
        StringUse::Format => longest_static_chunk_with_escape(&[segment], b'`'),
    };
    let mut cursor = inner.start_byte() + raw.substr_range(body).map_or(0, |range| range.start);
    let end = cursor + body.len();
    let mut interpolated = here;
    let mut longest_static = 0;
    let mut walk = inner.walk();
    for child in inner.named_children(&mut walk) {
        if !matches!(child.kind(), "variable" | "sub_expression") {
            continue;
        }
        interpolated = true;
        longest_static = longest_static.max(measure(slice(
            cx.src,
            cursor.min(child.start_byte()),
            child.start_byte(),
        )));
        cursor = cursor.max(child.end_byte());
    }
    longest_static = longest_static.max(measure(slice(cx.src, cursor.min(end), end)));
    if interpolated {
        ArgShape::Concat { longest_static }
    } else {
        ArgShape::Str { longest_static }
    }
}

fn ps_concat_static(cx: &Cx<'_, '_>, n: Node<'_>) -> u32 {
    let mut best = 0;
    let mut stack = vec![(n, StringUse::Literal)];
    while let Some((current, usage)) = stack.pop() {
        match current.kind() {
            "string_literal" => {
                let run = match ps_string_shape(cx, current, usage) {
                    ArgShape::Str { longest_static } | ArgShape::Concat { longest_static } => {
                        longest_static
                    }
                    _ => 0,
                };
                best = best.max(run);
            }
            "parenthesized_expression"
            | "sub_expression"
            | "script_block_expression"
            | "array_expression" => {}
            _ => {
                let mut walk = current.walk();
                for child in current.named_children(&mut walk) {
                    let child_usage = if matches!(
                        current.kind(),
                        "format_expression" | "format_argument_expression"
                    ) && child.kind() == current.kind()
                    {
                        StringUse::Format
                    } else {
                        usage
                    };
                    stack.push((child, child_usage));
                }
            }
        }
    }
    best
}

fn ps_collection_shape(n: Node<'_>) -> ArgShape<'static> {
    if subtree_contains(n, &["script_block_expression"]) {
        ArgShape::CodeBody
    } else {
        ArgShape::Collection
    }
}

fn ps_array_shape<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> ArgShape<'s> {
    let inner = unwrap_operand(n);
    if inner.kind() == "string_literal" {
        ps_string_shape(cx, inner, StringUse::Literal)
    } else if inner.kind() == "array_literal_expression"
        && first_of_kind(inner, &["generic_token"]).is_some()
    {
        ArgShape::Other
    } else if inner.named_child_count() > 1 {
        ps_collection_shape(inner)
    } else {
        ArgShape::Other
    }
}

pub(crate) fn ps_arg_value(n: Node<'_>) -> Node<'_> {
    let mut node = n;
    for _ in 0..16 {
        if !matches!(
            node.kind(),
            "argument_expression"
                | "logical_argument_expression"
                | "bitwise_argument_expression"
                | "comparison_argument_expression"
                | "additive_argument_expression"
                | "multiplicative_argument_expression"
                | "format_argument_expression"
                | "range_argument_expression"
                | "logical_expression"
                | "bitwise_expression"
                | "comparison_expression"
                | "additive_expression"
                | "multiplicative_expression"
                | "format_expression"
                | "range_expression"
                | "unary_expression"
                | "array_literal_expression"
                | "parenthesized_expression"
                | "pipeline"
                | "pipeline_chain"
        ) {
            break;
        }
        let Some(one) = single_named(node) else {
            break;
        };
        node = one;
    }
    node
}

fn ps_generic_shape(cx: &Cx<'_, '_>, node: Node<'_>) -> ArgShape<'static> {
    if node.named_child_count() == 0 {
        return ps_word_shape(text(cx, node), &[]);
    }
    let mut dynamics = Vec::new();
    let mut stack = vec![node];
    while let Some(current) = stack.pop() {
        if current.kind() == "variable" || current.kind() == "sub_expression" {
            dynamics.push((
                current.start_byte() - node.start_byte(),
                current.end_byte() - node.start_byte(),
            ));
        } else {
            stack.extend(named_children(current));
        }
    }
    dynamics.sort_unstable_by_key(|&(start, _)| start);
    ps_word_shape(text(cx, node), &dynamics)
}

fn ps_shape<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> ArgShape<'s> {
    let node = ps_arg_value(n);
    match node.kind() {
        "string_literal" => ps_string_shape(cx, node, StringUse::Literal),
        "generic_token" => ps_generic_shape(cx, node),
        "variable" => ArgShape::Ident(ps_var_name(text(cx, node))),
        "command_parameter" => ArgShape::Other,
        "additive_expression" | "additive_argument_expression" => {
            if ps_spine_is_plus(cx, node) {
                ArgShape::Concat {
                    longest_static: ps_concat_static(cx, node),
                }
            } else {
                ArgShape::Other
            }
        }
        "array_literal_expression" => ps_array_shape(cx, node),
        "array_expression" => ps_collection_shape(node),
        "format_expression" | "format_argument_expression" => ArgShape::Concat {
            longest_static: ps_concat_static(cx, node),
        },
        _ => ArgShape::Other,
    }
}
fn ps_spine_is_plus(cx: &Cx<'_, '_>, n: Node<'_>) -> bool {
    let mut cursor = n.walk();
    n.children(&mut cursor)
        .any(|child| trimmed(cx, child) == "+")
}

fn ps_span_arg<'s>(cx: &Cx<'_, 's>, shape_node: Node<'_>, span_node: Node<'_>) -> Arg<'s> {
    Arg {
        shape: ps_shape(cx, shape_node),
        start_line: narrow(span_node.start_position().row) + 1,
        end_line: narrow(span_node.end_position().row) + 1,
    }
}

fn ps_arg<'s>(cx: &Cx<'_, 's>, arg: Node<'_>) -> Arg<'s> {
    ps_span_arg(cx, arg, arg)
}

pub(super) fn pipeline_operand<'a>(cx: &Cx<'_, '_>, n: Node<'a>) -> Option<Node<'a>> {
    let parent = cx.parent()?;
    if parent.kind() != "pipeline_chain" {
        return None;
    }
    let mut prev = n.prev_named_sibling()?;
    while matches!(prev.kind(), "comment" | "redirections") {
        prev = prev.prev_named_sibling()?;
    }
    Some(prev)
}

fn unwrap_operand(mut n: Node<'_>) -> Node<'_> {
    loop {
        let transparent = matches!(
            n.kind(),
            "logical_expression"
                | "bitwise_expression"
                | "comparison_expression"
                | "additive_expression"
                | "multiplicative_expression"
                | "format_expression"
                | "range_expression"
                | "array_expression"
                | "array_literal_expression"
                | "unary_expression"
                | "parenthesized_expression"
                | "pipeline"
                | "pipeline_chain"
        );
        if !transparent || n.named_child_count() != 1 {
            break;
        }
        let Some(one) = n.named_child(0) else {
            break;
        };
        if one.kind() == "comment" {
            break;
        }
        n = one;
    }
    n
}

fn has_dynamic_name(n: Node<'_>) -> bool {
    any_named_child(n, |c| {
        c.kind() == "variable" || c.kind() == "sub_expression"
    })
}

fn ps_command_callee<'s>(name: Node<'_>, callee: &'s str) -> (Option<&'s str>, bool) {
    let kind = name.kind();
    if kind != "command_name" && kind != "command_name_expr" {
        return (None, false);
    }
    if has_dynamic_name(name) {
        return (None, false);
    }
    if kind == "command_name_expr" {
        let inner = first_named_child(name);
        if inner.is_none_or(|c| c.kind() != "command_name") {
            return (None, false);
        }
        if inner.is_some_and(has_dynamic_name) {
            return (None, false);
        }
    }
    (Some(callee), true)
}

fn ps_reaches_target(mut node: Node<'_>, target: Node<'_>) -> bool {
    for _ in 0..16 {
        if node.id() == target.id() {
            return true;
        }
        let Some(one) = single_named(node) else {
            return false;
        };
        node = one;
    }
    false
}

fn ps_initializes_binding(cx: &Cx<'_, '_>, n: Node<'_>) -> bool {
    let mut current = n;
    for _ in 0..16 {
        let Some(parent) = cx.parent_of(current) else {
            return false;
        };
        if parent.kind() == "assignment_expression" {
            return child_by_field(parent, "value").is_some_and(|v| ps_reaches_target(v, current))
                && super::stmts::assignment_variable(parent).is_some();
        }
        if single_named(parent).is_none_or(|one| one.id() != current.id()) {
            return false;
        }
        current = parent;
    }
    false
}

fn ps_other_arg<'s>(arg: Node<'_>) -> Arg<'s> {
    Arg {
        shape: ArgShape::Other,
        start_line: narrow(arg.start_position().row) + 1,
        end_line: narrow(arg.end_position().row) + 1,
    }
}

pub(crate) fn ps_command_call<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> Option<CallHead<'s>> {
    let name = first_named_child_matching(n, &["command_name", "command_name_expr"])?;
    let callee = text(cx, name);
    let mut args = Vec::new();
    match first_of_kind(n, &["command_elements"]) {
        Some(list) => {
            let mut prev_param = false;
            for arg in named_children(list) {
                if arg.kind() == "comment" || arg.kind() == "command_argument_sep" {
                    continue;
                }
                let bare_value = prev_param
                    && arg.kind() == "generic_token"
                    && !text(cx, arg)
                        .contains(|ch| word_syntax(ch) || matches!(ch, '=' | '/' | '\\'));
                prev_param = arg.kind() == "command_parameter";
                if bare_value {
                    args.push(ps_other_arg(arg));
                } else {
                    args.push(ps_arg(cx, arg));
                }
            }
        }
        None => {
            for child in named_children(n) {
                if child.id() != name.id() && child.kind() != "comment" {
                    args.push(ps_arg(cx, child));
                }
            }
        }
    }
    if args.is_empty()
        && let Some(operand) = pipeline_operand(cx, n)
    {
        args.push(ps_span_arg(cx, unwrap_operand(operand), operand));
    }
    let (callee_root, is_simple_path) = ps_command_callee(name, callee);
    Some(CallHead {
        callee,
        kind: CallKind::Plain,
        callee_root,
        is_simple_path,
        initializes_binding: ps_initializes_binding(cx, n),
        args,
    })
}

fn invokation_receiver(n: Node<'_>) -> Option<Node<'_>> {
    find_named_child(n, |c| {
        c.kind() != "member_name" && c.kind() != "argument_list"
    })
}

fn ps_receiver_root<'s>(cx: &Cx<'_, 's>, recv: Node<'_>) -> Option<&'s str> {
    let mut current = recv;
    loop {
        match current.kind() {
            "variable" => return Some(ps_var_name(text(cx, current))),
            "member_access" => {
                let next = first_named_child(current)?;
                current = next
            }
            _ => return None,
        }
    }
}

fn ps_invokation_simple(recv: Option<Node<'_>>) -> bool {
    let Some(mut current) = recv else {
        return false;
    };
    while current.kind() == "member_access" {
        let Some(next) = first_named_child(current) else {
            return false;
        };
        current = next;
    }
    matches!(current.kind(), "variable" | "type_literal")
}

pub(crate) fn ps_invokation_call<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> Option<CallHead<'s>> {
    let member = first_of_kind(n, &["member_name"])?;
    let member_text = text(cx, member);
    let recv = invokation_receiver(n);
    let mut kind = CallKind::Plain;
    let callee: &'s str = match recv {
        Some(r) => {
            if member_text == "new" && r.kind() == "type_literal" {
                kind = CallKind::New;
                let t = text(cx, r);
                t.strip_prefix('[')
                    .and_then(|s| s.strip_suffix(']'))
                    .unwrap_or(t)
            } else if r.kind() == "invokation_expression" {
                member_text
            } else {
                slice(cx.src, r.start_byte(), member.end_byte())
            }
        }
        None => member_text,
    };
    let mut args = Vec::new();
    if let Some(list) = first_of_kind(n, &["argument_list"]) {
        let exprs = first_of_kind(list, &["argument_expression_list"]).unwrap_or(list);
        for arg in named_children(exprs) {
            if arg.kind() != "comment" {
                args.push(ps_arg(cx, arg));
            }
        }
    }
    Some(CallHead {
        callee,
        kind,
        callee_root: recv.and_then(|r| ps_receiver_root(cx, r)),
        is_simple_path: ps_invokation_simple(recv),
        initializes_binding: ps_initializes_binding(cx, n),
        args,
    })
}

pub(crate) fn ps_call<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> Option<CallHead<'s>> {
    if n.kind() == "command" {
        return ps_command_call(cx, n);
    }
    if n.kind() == "invokation_expression" {
        return ps_invokation_call(cx, n);
    }
    None
}

pub(super) fn static_word<'s>(cx: &Cx<'_, 's>, arg: Node<'_>) -> Option<&'s str> {
    let arg = ps_arg_value(arg);
    let raw = text(cx, arg);
    let word = match arg.kind() {
        "generic_token" | "using_path" => raw,
        "string_literal" => Quote::of(raw.chars().next()?)?.body(raw)?,
        _ => return None,
    };
    (!word.is_empty() && !word.contains(word_syntax)).then_some(word)
}

fn subtree_contains(n: Node<'_>, kinds: &[&str]) -> bool {
    let mut stack = vec![n];
    while let Some(current) = stack.pop() {
        if kinds.contains(&current.kind()) {
            return true;
        }
        stack.extend(named_children(current));
    }
    false
}

fn ps_defined_function_name<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> Option<&'s str> {
    let name = first_of_kind(n, &["function_name"])?;
    let raw = text(cx, name);
    let bare = match raw.split_once(':') {
        Some((scope, bare))
            if scope.eq_ignore_ascii_case("global")
                || scope.eq_ignore_ascii_case("script")
                || scope.eq_ignore_ascii_case("local") =>
        {
            bare
        }
        Some(_) => return None,
        None => raw,
    };
    (!bare.is_empty() && !bare.contains('\\')).then_some(bare)
}

fn ps_shadowed_by_preceding_function(cx: &Cx<'_, '_>) -> bool {
    cx.levels.iter().any(|level| {
        level.iter().any(|&sibling| {
            sibling.kind() == "function_statement"
                && ps_defined_function_name(cx, sibling)
                    .is_some_and(|name| name.eq_ignore_ascii_case("invoke-expression"))
        })
    })
}

pub(crate) fn ps_dynamic(n: Node<'_>, cx: &Cx<'_, '_>) -> Option<&'static str> {
    if n.kind() == "command" {
        let name = first_named_child_matching(n, &["command_name", "command_name_expr"])?;
        let t = text(cx, name);
        if t.eq_ignore_ascii_case("iex") {
            return Some("Invoke-Expression");
        }
        if t.eq_ignore_ascii_case("invoke-expression") {
            if name.kind() == "command_name" && ps_shadowed_by_preceding_function(cx) {
                return None;
            }
            return Some("Invoke-Expression");
        }
        if name.kind() == "command_name_expr"
            && subtree_contains(name, &["variable", "sub_expression"])
        {
            return Some("computed command name");
        }
        return None;
    }
    if n.kind() == "invokation_expression" {
        let member = first_of_kind(n, &["member_name"])?;
        if text(cx, member) != "Create" {
            return None;
        }
        let recv = invokation_receiver(n)?;
        if text(cx, recv).eq_ignore_ascii_case("[scriptblock]") {
            return Some("scriptblock creation");
        }
    }
    None
}
