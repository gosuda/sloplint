//! Track global wall-clock sleeps; namespaced or imported lookalikes stay silent.

use sloplint_core::facts::Pos;
use tree_sitter::Node;

use crate::hooks::{
    Cx, FileSetKind, child_by_field, first_named_child_matching, named_children, pos_of, text,
};

const SLEEP_NAMES: &[&str] = &["sleep", "usleep", "time_nanosleep", "time_sleep_until"];

pub(crate) fn blocking_sleep(n: Node<'_>, cx: &Cx<'_, '_>) -> Option<Pos> {
    if n.kind() != "function_call_expression" {
        return None;
    }
    let function = child_by_field(n, "function")?;
    if !matches!(function.kind(), "name" | "qualified_name") {
        return None;
    }
    let raw = text(cx, function);
    let global = raw.strip_prefix('\\').unwrap_or(raw);
    if global.contains('\\') {
        return None;
    }
    if !SLEEP_NAMES
        .iter()
        .any(|name| name.eq_ignore_ascii_case(global))
    {
        return None;
    }
    if function.kind() == "name"
        && cx
            .file_names(FileSetKind::SleepFunctions, || shadowed_sleep_names(cx))
            .iter()
            .any(|name| name.eq_ignore_ascii_case(global))
    {
        return None;
    }
    let arguments = child_by_field(n, "arguments")?;
    let args: Vec<Node<'_>> = named_children(arguments)
        .into_iter()
        .filter(|child| child.kind() == "argument")
        .collect();
    let want = if global.eq_ignore_ascii_case("time_nanosleep") {
        2
    } else {
        1
    };
    if args.len() != want {
        return None;
    }
    if args
        .iter()
        .all(|arg| arg_value(cx, *arg).is_some_and(|value| value <= 0.0))
    {
        return None;
    }
    Some(pos_of(n))
}

fn shadowed_sleep_names<'s>(cx: &Cx<'_, 's>) -> Vec<&'s str> {
    let Some(root) = cx.root() else {
        return Vec::new();
    };
    let mut names = Vec::new();
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        match node.kind() {
            "function_definition" => {
                if let Some(name) = child_by_field(node, "name") {
                    push_sleep_name(text(cx, name), &mut names);
                }
                stack.extend(named_children(node));
            }
            "namespace_use_declaration" => push_use_shadows(cx, node, &mut names),
            _ => stack.extend(named_children(node)),
        }
    }
    names.sort_unstable();
    names.dedup();
    names
}

fn push_sleep_name<'s>(name: &'s str, out: &mut Vec<&'s str>) {
    if SLEEP_NAMES
        .iter()
        .any(|want| want.eq_ignore_ascii_case(name))
    {
        out.push(name);
    }
}

fn push_use_shadows<'s>(cx: &Cx<'_, 's>, decl: Node<'_>, out: &mut Vec<&'s str>) {
    let group = child_by_field(decl, "body");
    let shared_type = match group {
        Some(_) => child_by_field(decl, "type"),
        None => first_named_child_matching(decl, &["namespace_use_clause"])
            .and_then(|first| child_by_field(first, "type")),
    };
    for clause in named_children(group.unwrap_or(decl)) {
        if clause.kind() != "namespace_use_clause" {
            continue;
        }
        let kind = shared_type.or_else(|| child_by_field(clause, "type"));
        if !kind.is_some_and(|ty| text(cx, ty).eq_ignore_ascii_case("function")) {
            continue;
        }
        let binding = child_by_field(clause, "alias")
            .or_else(|| first_named_child_matching(clause, &["name", "qualified_name"]));
        if let Some(name) = binding {
            push_sleep_name(last_segment(text(cx, name)), out);
        }
    }
}

fn last_segment(path: &str) -> &str {
    match path.rfind('\\') {
        Some(at) => &path[at + 1..],
        None => path,
    }
}

fn arg_value(cx: &Cx<'_, '_>, arg: Node<'_>) -> Option<f64> {
    let mut current = named_children(arg)
        .into_iter()
        .find(|child| child.kind() != "name" && child.kind() != "comment")?;
    let mut negative = false;
    loop {
        match current.kind() {
            "unary_op_expression" => {
                let operator = child_by_field(current, "operator")?;
                if !matches!(text(cx, operator), "+" | "-") {
                    return None;
                }
                negative ^= text(cx, operator) == "-";
                current = child_by_field(current, "argument")?;
            }
            "parenthesized_expression" => {
                current = named_children(current)
                    .into_iter()
                    .find(|child| child.kind() != "comment")?;
            }
            "integer" | "float" => return literal_value(cx, current, negative),
            _ => return None,
        }
    }
}

fn literal_value(cx: &Cx<'_, '_>, n: Node<'_>, negative: bool) -> Option<f64> {
    let raw = text(cx, n);
    let value = if raw.bytes().any(|byte| matches!(byte, b'.' | b'e' | b'E')) {
        if raw.bytes().any(|byte| byte == b'_') {
            return None;
        }
        raw.parse::<f64>().ok()?
    } else {
        integer_value(raw)? as f64
    };
    Some(if negative { -value } else { value })
}

fn integer_value(raw: &str) -> Option<i64> {
    let (radix, digits) =
        if let Some(hex) = raw.strip_prefix("0x").or_else(|| raw.strip_prefix("0X")) {
            (16u32, hex)
        } else if let Some(binary) = raw.strip_prefix("0b").or_else(|| raw.strip_prefix("0B")) {
            (2, binary)
        } else if let Some(octal) = raw.strip_prefix("0o").or_else(|| raw.strip_prefix("0O")) {
            (8, octal)
        } else if raw.len() > 1
            && raw.starts_with('0')
            && raw.bytes().all(|byte| matches!(byte, b'0'..=b'7' | b'_'))
        {
            (8, raw)
        } else {
            (10, raw)
        };
    let mut value: i64 = 0;
    for byte in digits.bytes() {
        if byte == b'_' {
            continue;
        }
        let digit = char::from(byte).to_digit(radix)?;
        value = value
            .checked_mul(i64::from(radix))?
            .checked_add(i64::from(digit))?;
    }
    Some(value)
}
