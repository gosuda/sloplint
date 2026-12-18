use std::collections::BTreeMap;

use sloplint_core::facts::{Arg, ArgShape, AssertShape, Assertion, Param, Pos, PrimitiveKind};
use sloplint_core::text::longest_static_chunk;
use tree_sitter::Node;

use crate::hooks::{
    Cx, FileSetKind, child_by_field, first_named_child, first_named_child_matching, has_child_kind,
    narrow, only_named_child_matching, pos_of, string_arg_shape, strip_quotes, text,
};

use super::{EXIT_COMMANDS, command_word, is_bash_ident, shadowed_command, visit_commands};

pub(super) const SHUNIT_CHECKS: [&str; 2] = ["assertTrue", "assertFalse"];

const SCOPE_COMMANDS: [&str; 9] = [
    "set", "shift", "eval", "exec", "source", "builtin", "command", "caller", "trap",
];

const SPREADS: [&str; 4] = ["$@", "${@", "[@]", "@}"];

pub(super) fn sole_command(function: Node<'_>) -> Option<Node<'_>> {
    let body = child_by_field(function, "body")?;
    if body.kind() != "compound_statement"
        || has_child_kind(body, "&")
        || child_by_field(function, "redirect").is_some()
    {
        return None;
    }
    let command = only_named_child_matching(body, |child| child.kind() != "comment")?;
    (command.kind() == "command"
        && first_named_child(command)?.kind() == "command_name"
        && child_by_field(command, "redirect").is_none())
    .then_some(command)
}

fn quoted_position<'s>(cx: &Cx<'_, 's>, arg: Node<'_>) -> Option<&'s str> {
    if arg.kind() != "string" {
        return None;
    }
    let expansion = first_named_child(arg)?;
    let raw = text(cx, expansion);
    if raw != strip_quotes(text(cx, arg)) {
        return None;
    }
    let digits = match expansion.kind() {
        "simple_expansion" => raw.strip_prefix('$').filter(|digits| digits.len() == 1)?,
        "expansion" => raw.strip_prefix("${")?.strip_suffix('}')?,
        _ => return None,
    };
    let position = digits.trim_start_matches('0');
    (digits.bytes().all(|b| b.is_ascii_digit()) && !position.is_empty()).then_some(position)
}

fn fixed_field(cx: &Cx<'_, '_>, arg: Node<'_>) -> bool {
    let raw = text(cx, arg);
    match arg.kind() {
        "number" | "raw_string" | "ansi_c_string" | "arithmetic_expansion" => true,
        "word" => !raw.contains(['*', '?', '[', '{']),
        "string" => !SPREADS.iter().any(|spread| raw.contains(spread)),
        _ => false,
    }
}

fn fixed_arity(cx: &Cx<'_, '_>, command: Node<'_>) -> Option<usize> {
    let mut cursor = command.walk();
    let mut count = 0;
    for arg in command.children_by_field_name("argument", &mut cursor) {
        if !fixed_field(cx, arg) {
            return None;
        }
        count += 1;
    }
    Some(count)
}

fn conflicting_arities<'s>(cx: &Cx<'_, 's>) -> Vec<&'s str> {
    let mut arities = BTreeMap::new();
    let mut record = |name: &'s str, arity: Option<usize>| {
        let seen = arities.entry(name).or_insert(arity);
        if *seen != arity {
            *seen = None;
        }
    };
    visit_commands(cx, |node| {
        let Some(name) = child_by_field(node, "name") else {
            return;
        };
        if node.kind() == "function_definition" {
            if let Some(call) = sole_command(node) {
                record(text(cx, name), fixed_arity(cx, call));
            }
            return;
        }
        record(text(cx, name), fixed_arity(cx, node));
        let mut cursor = node.walk();
        for arg in node.children_by_field_name("argument", &mut cursor) {
            let value = strip_quotes(text(cx, arg));
            if is_bash_ident(value) {
                record(value, None);
            }
        }
    });
    arities
        .into_iter()
        .filter_map(|(name, arity)| arity.is_none().then_some(name))
        .collect()
}

pub(super) fn positional_params<'s>(
    cx: &Cx<'_, 's>,
    name: &'s str,
    command: Node<'_>,
) -> Option<Vec<Param<'s>>> {
    let callee = text(cx, child_by_field(command, "name")?);
    if !is_bash_ident(callee)
        || callee == name
        || EXIT_COMMANDS.contains(&callee)
        || SCOPE_COMMANDS.contains(&callee)
    {
        return None;
    }
    let mut cursor = command.walk();
    let mut params = Vec::new();
    for arg in command.children_by_field_name("argument", &mut cursor) {
        params.push(Param {
            name: quoted_position(cx, arg)?,
            ty: None,
            primitive_kind: PrimitiveKind::Other,
            has_default: false,
            bool_default: false,
            keyword_only: false,
            is_variadic: false,
        });
    }
    params.sort_unstable_by_key(|param| (param.name.len(), param.name));
    params.dedup_by_key(|param| param.name);
    if params.last()?.name.parse::<usize>().ok()? != params.len() {
        return None;
    }
    let conflicts = cx.file_names(FileSetKind::Member, || conflicting_arities(cx));
    conflicts.binary_search(&name).is_err().then_some(params)
}

fn bash_ident_name(text: &str) -> &str {
    let s = text.strip_prefix('$').unwrap_or(text);
    s.strip_prefix('{')
        .and_then(|rest| rest.strip_suffix('}'))
        .unwrap_or(s)
}

fn exit_status(cx: &Cx<'_, '_>, arg: Node<'_>) -> bool {
    let raw = text(cx, arg);
    let expansion = match arg.kind() {
        "string" => strip_quotes(raw),
        "simple_expansion" | "expansion" => raw,
        _ => return false,
    };
    matches!(expansion, "$?" | "${?}")
}

fn bare_parameter(cx: &Cx<'_, '_>, arg: Node<'_>) -> bool {
    if exit_status(cx, arg) || quoted_position(cx, arg).is_some() {
        return true;
    }
    let raw = strip_quotes(text(cx, arg));
    arg.kind() == "string"
        && raw.starts_with('$')
        && raw.is_ascii()
        && is_bash_ident(bash_ident_name(raw))
}

fn shunit_runner<'s>(cx: &Cx<'_, 's>) -> Option<&'s str> {
    if !cx
        .ancestors()
        .any(|parent| parent.kind() == "function_definition")
    {
        return None;
    }
    let root = cx.root()?;
    let mut cursor = root.walk();
    if !cursor.goto_last_child() {
        return None;
    }
    let runner = loop {
        let node = cursor.node();
        if node.is_named() && node.kind() != "comment" {
            break node;
        }
        if !cursor.goto_previous_sibling() {
            return None;
        }
    };
    if runner.kind() != "command" || runner.named_child_count() != 2 {
        return None;
    }
    let loader = text(cx, child_by_field(runner, "name")?);
    let arg = child_by_field(runner, "argument")?;
    if !matches!(loader, "." | "source") || !matches!(arg.kind(), "word" | "string" | "raw_string")
    {
        return None;
    }
    let path = strip_quotes(text(cx, arg));
    (path.rsplit('/').next() == Some("shunit2")
        && path
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'/' | b'.' | b'-' | b'_')))
    .then_some(loader)
}

pub(super) fn shunit_assertion(n: Node<'_>, cx: &Cx<'_, '_>) -> Option<Assertion> {
    let name = command_word(cx, n)?;
    if !SHUNIT_CHECKS.contains(&name) {
        return None;
    }
    let mut cursor = n.walk();
    let mut arity = 0;
    let mut condition = None;
    for arg in n.children_by_field_name("argument", &mut cursor) {
        if !fixed_field(cx, arg) && !exit_status(cx, arg) {
            return None;
        }
        arity += 1;
        condition = Some(arg);
    }
    if !matches!(arity, 1 | 2) || !bare_parameter(cx, condition?) {
        return None;
    }
    let loader = shunit_runner(cx)?;
    if shadowed_command(cx, loader) || shadowed_command(cx, name) {
        return None;
    }
    Some(Assertion {
        pos: pos_of(n),
        has_message: arity == 2,
        comparison: false,
        shape: AssertShape::BareName,
        in_typecheck: false,
        value_is_bool_literal: false,
    })
}

fn concat_operand_len<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> u32 {
    match bash_arg_shape(cx, n) {
        ArgShape::Str { longest_static } | ArgShape::Concat { longest_static } => longest_static,
        ArgShape::Ident(_)
        | ArgShape::NamedIdent(_)
        | ArgShape::Collection
        | ArgShape::CodeBody
        | ArgShape::Other => 0,
    }
}

fn bash_concat_shape<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> ArgShape<'s> {
    let mut longest = 0;
    let mut cursor = n.walk();
    for child in n.named_children(&mut cursor) {
        longest = longest.max(concat_operand_len(cx, child));
    }
    ArgShape::Concat {
        longest_static: longest,
    }
}

fn bash_string_shape<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> ArgShape<'s> {
    if let Some(position) = quoted_position(cx, n) {
        return ArgShape::Ident(position);
    }
    if first_named_child_matching(n, &["string_content"]).is_none()
        && let Some(inner) = only_named_child_matching(n, |c| c.kind() == "simple_expansion")
    {
        return ArgShape::Ident(bash_ident_name(text(cx, inner)));
    }
    string_arg_shape(cx, n, &["string_content"])
}

fn bash_arg_shape<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> ArgShape<'s> {
    match n.kind() {
        "word" => ArgShape::Str {
            longest_static: match text(cx, n) {
                // The grammar emits a lone backslash at EOF as a literal word.
                "\\" => 1,
                word => longest_static_chunk(&[word]),
            },
        },
        "string" => bash_string_shape(cx, n),
        "raw_string" => ArgShape::Str {
            longest_static: narrow(text(cx, n).chars().count().saturating_sub(2)),
        },
        "ansi_c_string" => ArgShape::Str {
            longest_static: narrow(text(cx, n).chars().count().saturating_sub(3)),
        },
        "translated_string" => match first_named_child_matching(n, &["string"]) {
            Some(inner) => string_arg_shape(cx, inner, &["string_content"]),
            None => ArgShape::Other,
        },
        "concatenation" => bash_concat_shape(cx, n),
        "simple_expansion" | "variable_name" => ArgShape::Ident(bash_ident_name(text(cx, n))),
        _ => ArgShape::Other,
    }
}

pub(super) fn bash_call_args<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> Vec<Arg<'s>> {
    let mut out = Vec::new();
    let mut append_args = |owner: Node<'_>| {
        let (field, target_count) = match owner.kind() {
            "command" | "heredoc_redirect" => ("argument", 0),
            "file_redirect" => ("destination", 1),
            _ => return,
        };
        let mut cursor = owner.walk();
        for arg in owner
            .children_by_field_name(field, &mut cursor)
            .skip(target_count)
        {
            out.push(Arg {
                shape: bash_arg_shape(cx, arg),
                start_line: narrow(arg.start_position().row) + 1,
                end_line: narrow(arg.end_position().row) + 1,
            });
        }
    };
    append_args(n);
    let mut tail = n;
    for parent in cx.ancestors() {
        match parent.kind() {
            "pipeline" | "list" | "negated_command" if parent.end_byte() == tail.end_byte() => {}
            "redirected_statement" if child_by_field(parent, "body") == Some(tail) => {
                let mut cursor = parent.walk();
                for redirect in parent.children_by_field_name("redirect", &mut cursor) {
                    append_args(redirect);
                }
            }
            _ => break,
        }
        tail = parent;
    }
    out
}

fn nonblocking_sleep_arg(cx: &Cx<'_, '_>, index: usize, arg: Node<'_>) -> bool {
    let raw = text(cx, arg);
    let literal = match arg.kind() {
        "string" | "raw_string" => strip_quotes(raw),
        "ansi_c_string" => strip_quotes(raw.trim_start_matches('$')),
        _ => raw,
    };
    if index == 0 && literal == "--" {
        return true;
    }
    let number = literal
        .strip_suffix(['s', 'm', 'h', 'd'])
        .unwrap_or(literal);
    number.parse::<f64>() == Ok(0.0)
        && !number
            .bytes()
            .take_while(|&b| !matches!(b, b'e' | b'E'))
            .any(|b| matches!(b, b'1'..=b'9'))
}

pub(super) fn bash_blocking_sleep(cx: &Cx<'_, '_>, n: Node<'_>) -> Option<Pos> {
    if n.kind() != "command" {
        return None;
    }
    let name = child_by_field(n, "name")?;
    let name_text = text(cx, name);
    if name_text != "sleep" && !name_text.ends_with("/sleep") {
        return None;
    }
    let mut cursor = n.walk();
    if n.children_by_field_name("argument", &mut cursor)
        .enumerate()
        .all(|(index, arg)| nonblocking_sleep_arg(cx, index, arg))
    {
        return None;
    }
    if name_text == "sleep" && shadowed_command(cx, name_text) {
        return None;
    }
    Some(pos_of(n))
}
