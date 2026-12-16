//! POSIX wall-clock sleeps, recognised only when the declaring system header
//! is included and nothing in the file declares or macros the callee name.

use sloplint_core::facts::Pos;
use tree_sitter::Node;

use crate::hooks::{Cx, FileSetKind, child_by_field, code_children, named_children, pos_of, text};
use crate::lang::c_family::{C_DECLARATORS, angles, unwrap};

const SLEEP_NAMES: &[&str] = &["sleep", "usleep", "nanosleep"];

pub(crate) fn blocking_sleep(n: Node<'_>, cx: &Cx<'_, '_>) -> Option<Pos> {
    if n.kind() != "call_expression" {
        return None;
    }
    let function = child_by_field(n, "function")?;
    if function.kind() != "identifier" {
        return None;
    }
    let name = text(cx, function);
    let (header, wanted, check_zero) = match name {
        "sleep" | "usleep" => ("unistd.h", 1, true),
        "nanosleep" => ("time.h", 2, false),
        _ => return None,
    };
    let headers = cx.file_names(FileSetKind::SleepModules, || included_headers(cx));
    if headers.binary_search(&header).is_err() {
        return None;
    }
    let declared = cx.file_names(FileSetKind::SleepFunctions, || declared_sleeps(cx));
    if declared.binary_search(&name).is_ok() {
        return None;
    }
    let args = code_children(child_by_field(n, "arguments")?);
    if args.len() != wanted || (check_zero && zero_literal(args[0], cx)) {
        return None;
    }
    Some(pos_of(n))
}

fn included_headers<'s>(cx: &Cx<'_, 's>) -> Vec<&'s str> {
    let Some(root) = cx.root() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for n in file_nodes(root) {
        if n.kind() != "preproc_include" {
            continue;
        }
        let Some(path) = child_by_field(n, "path") else {
            continue;
        };
        if path.kind() == "system_lib_string" {
            out.push(angles(text(cx, path)));
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}

fn declared_sleeps<'s>(cx: &Cx<'_, 's>) -> Vec<&'s str> {
    let Some(root) = cx.root() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for n in file_nodes(root) {
        match n.kind() {
            "preproc_def" | "preproc_function_def" => {
                if let Some(name) = child_by_field(n, "name") {
                    push_sleep(text(cx, name), &mut out);
                }
            }
            "function_declarator" | "declaration" => {
                let mut cursor = n.walk();
                for d in n.children_by_field_name("declarator", &mut cursor) {
                    if let Some(name) = declarator_name(d, cx) {
                        push_sleep(name, &mut out);
                    }
                }
            }
            "parameter_declaration" => {
                if let Some(d) = child_by_field(n, "declarator")
                    && let Some(name) = declarator_name(d, cx)
                {
                    push_sleep(name, &mut out);
                }
            }
            _ => {}
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}

fn declarator_name<'s>(d: Node<'_>, cx: &Cx<'_, 's>) -> Option<&'s str> {
    let inner = if d.kind() == "init_declarator" {
        child_by_field(d, "declarator")?
    } else {
        d
    };
    let mut leaf = unwrap(inner, C_DECLARATORS.wrap);
    if leaf.kind() == "function_declarator" {
        leaf = unwrap(child_by_field(leaf, "declarator")?, C_DECLARATORS.wrap);
    }
    (leaf.kind() == "identifier").then(|| text(cx, leaf))
}

fn push_sleep<'s>(name: &'s str, out: &mut Vec<&'s str>) {
    if SLEEP_NAMES.contains(&name) {
        out.push(name);
    }
}

fn file_nodes<'t>(root: Node<'t>) -> Vec<Node<'t>> {
    let mut stack = vec![root];
    let mut out = Vec::new();
    while let Some(n) = stack.pop() {
        out.push(n);
        stack.extend(named_children(n));
    }
    out
}

fn zero_literal(n: Node<'_>, cx: &Cx<'_, '_>) -> bool {
    let mut current = n;
    loop {
        match current.kind() {
            "parenthesized_expression" => {
                let Some(inner) = current.named_child(0) else {
                    return false;
                };
                current = inner;
            }
            "cast_expression" => {
                let Some(inner) = child_by_field(current, "value") else {
                    return false;
                };
                current = inner;
            }
            "number_literal" => {
                let raw = text(cx, current);
                let body = raw
                    .strip_prefix("0x")
                    .or_else(|| raw.strip_prefix("0X"))
                    .or_else(|| raw.strip_prefix("0b"))
                    .or_else(|| raw.strip_prefix("0B"))
                    .unwrap_or(raw)
                    .trim_end_matches(['u', 'U', 'l', 'L']);
                return !body.is_empty() && body.bytes().all(|b| b == b'0' || b == b'\'');
            }
            _ => return false,
        }
    }
}
