//! Odin `core:time` sleep detection and nonpositive duration checks.

use sloplint_core::facts::Pos;
use tree_sitter::Node;

use super::calls::qualified_callee;
use super::{executable, has_operator};
use crate::hooks::{
    Cx, FileSetKind, any_named_child, child_by_field, find_named_child, first_named_child,
    first_named_child_matching, named_children, pos_of, strip_quotes, text,
};

fn last_segment(path: &str) -> &str {
    let colon = path.rfind(':').map(|at| at + 1).unwrap_or(0);
    let slash = path.rfind('/').map(|at| at + 1).unwrap_or(0);
    &path[colon.max(slash).min(path.len())..]
}

fn time_aliases<'s>(cx: &Cx<'_, 's>) -> Vec<&'s str> {
    let Some(root) = cx.root() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        if node.kind() == "import_declaration" {
            if let Some(raw) = first_named_child_matching(node, &["string"]).map(|s| text(cx, s)) {
                let path = strip_quotes(raw);
                if path == "core:time" || path.starts_with("core:time/") {
                    let alias = child_by_field(node, "alias")
                        .map(|a| text(cx, a))
                        .unwrap_or_else(|| last_segment(path));
                    out.push(alias);
                }
            }
            continue;
        }
        stack.extend(named_children(node));
    }
    out
}

fn binds_alias(decl: Node<'_>, cx: &Cx<'_, '_>, alias: &str) -> bool {
    let mut cursor = decl.walk();
    decl.children(&mut cursor)
        .take_while(|child| !matches!(child.kind(), ":" | ":=" | "::" | "in"))
        .any(|child| child.kind() == "identifier" && text(cx, child) == alias)
}

pub(super) fn shadowed(cx: &Cx<'_, '_>, alias: &str) -> bool {
    for level in cx.levels.iter().rev() {
        let Some((&scope, previous)) = level.split_last() else {
            continue;
        };
        if scope.kind() == "procedure" {
            break;
        }
        if scope.kind() == "for_statement"
            && has_operator(scope, cx, "in")
            && binds_alias(scope, cx, alias)
        {
            return true;
        }
        if previous.iter().any(|&node| match node.kind() {
            "parameters" => any_named_child(node, |param| binds_alias(param, cx, alias)),
            "assignment_statement" => has_operator(node, cx, ":=") && binds_alias(node, cx, alias),
            "var_declaration" | "variable_declaration" | "const_declaration" | "named_type" => {
                binds_alias(node, cx, alias)
            }
            _ => false,
        }) {
            return true;
        }
    }
    false
}

fn zero_literal(raw: &str) -> bool {
    let value = raw.trim_start_matches(['+', '-']);
    let digits = match value.as_bytes() {
        [b'0', b'x' | b'h' | b'o' | b'b', ..] => &value[2..],
        _ => value.split(['e', 'E']).next().unwrap_or(value),
    };
    digits.contains('0')
        && digits
            .bytes()
            .all(|byte| matches!(byte, b'0' | b'_' | b'.'))
}

fn zero_duration(duration: Node<'_>, cx: &Cx<'_, '_>) -> bool {
    let mut factors = Vec::new();
    let mut current = Some(duration);
    while let Some(node) = current.or_else(|| factors.pop()) {
        current = match node.kind() {
            "number" | "float" if zero_literal(text(cx, node)) => return true,
            "parenthesized_expression" => find_named_child(node, executable),
            "unary_expression" if has_operator(node, cx, "+") || has_operator(node, cx, "-") => {
                child_by_field(node, "argument")
            }
            "binary_expression" if has_operator(node, cx, "*") => {
                factors.extend(child_by_field(node, "right"));
                child_by_field(node, "left")
            }
            _ => None,
        };
    }
    false
}

pub(crate) fn blocking_sleep(n: Node<'_>, cx: &Cx<'_, '_>) -> Option<Pos> {
    if n.kind() != "call_expression" {
        return None;
    }
    let func = child_by_field(n, "function").or_else(|| first_named_child(n))?;
    let (receiver, method) = qualified_callee(cx, n, func).rsplit_once('.')?;
    if method.trim_start() != "sleep" {
        return None;
    }
    let alias = receiver.trim_end();
    let modules = cx.file_names(FileSetKind::SleepModules, || time_aliases(cx));
    if !modules.contains(&alias) || shadowed(cx, alias) {
        return None;
    }
    let mut cursor = n.walk();
    let duration = n
        .named_children(&mut cursor)
        .filter(|child| child.id() != func.id() && executable(*child))
        .last()?;
    if zero_duration(duration, cx) {
        return None;
    }
    let site = if func.kind() == "identifier" {
        cx.parent()?
    } else {
        n
    };
    Some(pos_of(site))
}
