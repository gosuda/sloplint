use sloplint_core::facts::Pos;
use tree_sitter::Node;

use super::{lookup_value, operator_text, single_argument_value};
use crate::hooks::{
    Cx, DeclPieces, FileSetKind, any_named_child, child_by_field, count_named_child, first_of_kind,
    pos_of, slice, strip_quotes, trimmed,
};

/// `else` after a branch that always exits only adds nesting: R braces
/// introduce no scope, so dedenting the branch moves no declaration.
pub(crate) fn redundant_else(n: Node<'_>, cx: &Cx<'_, '_>) -> Option<Pos> {
    if n.kind() != "if_statement" {
        return None;
    }
    if !cx
        .parent()
        .is_some_and(|parent| matches!(parent.kind(), "braced_expression" | "program"))
    {
        return None;
    }
    let alternative = child_by_field(n, "alternative")?;
    if alternative.kind() == "if_statement"
        || (alternative.kind() == "braced_expression"
            && !any_named_child(alternative, |child| child.kind() != "comment"))
    {
        return None;
    }
    let consequence = child_by_field(n, "consequence")?;
    let has_direct_exit = if consequence.kind() == "braced_expression" {
        any_named_child(consequence, |statement| is_exit(cx, statement))
    } else {
        is_exit(cx, consequence)
    };
    has_direct_exit.then(|| pos_of(alternative))
}

const EXIT_NAMES: [&str; 2] = ["return", "stop"];

fn is_exit(cx: &Cx<'_, '_>, n: Node<'_>) -> bool {
    if n.kind() != "call" {
        return false;
    }
    let Some(function) = child_by_field(n, "function") else {
        return false;
    };
    let Some(name) = base_name(cx, function).filter(|name| EXIT_NAMES.contains(name)) else {
        return false;
    };
    function.kind() == "namespace_operator" || !exit_masked(cx, function, name)
}

#[derive(Clone, Copy)]
struct LocalMasks {
    local: usize,
    new_env: usize,
}

impl LocalMasks {
    fn bind(&mut self, name: &str, start: usize) {
        match name {
            "local" => self.local = self.local.min(start),
            "new.env" => self.new_env = self.new_env.min(start),
            _ => {}
        }
    }
}

fn exit_masked(cx: &Cx<'_, '_>, function: Node<'_>, name: &str) -> bool {
    let current_frame = cx
        .ancestors()
        .find(|scope| matches!(scope.kind(), "function_definition" | "program"));
    let mut mask_before = cx.src.len();
    let mut masks = LocalMasks {
        local: cx.src.len(),
        new_env: cx.src.len(),
    };
    for &scope in cx.levels.iter().filter_map(|level| level.last()) {
        let root = match scope.kind() {
            "program" => scope,
            "function_definition" => {
                for start in [&mut masks.local, &mut masks.new_env] {
                    if *start < cx.src.len() {
                        *start = 0;
                    }
                }
                scope
            }
            "call" => {
                let Some((expr, _)) = private_local_args(cx, scope, masks) else {
                    continue;
                };
                if !expr.byte_range().contains(&function.start_byte()) {
                    continue;
                }
                expr
            }
            _ => continue,
        };
        if Some(scope) == current_frame {
            mask_before = function.start_byte();
        }
        let inherited = masks;
        let masked = cx.members.decl_pieces(
            scope,
            || exit_bindings(cx, root, inherited),
            |bindings| {
                bindings.names.iter().any(|&(start, len, _)| {
                    let bound = strip_quotes(slice(cx.src, start, start + len));
                    masks.bind(bound, start);
                    start < mask_before && bound == name
                })
            },
        );
        if masked {
            return true;
        }
    }
    false
}

fn private_local_args<'t>(
    cx: &Cx<'_, '_>,
    call: Node<'t>,
    masks: LocalMasks,
) -> Option<(Node<'t>, Option<Node<'t>>)> {
    let unmasked = |node: Node<'_>, name: &str, start: usize| {
        child_by_field(node, "function").is_some_and(|function| {
            base_name(cx, function) == Some(name)
                && (function.kind() == "namespace_operator" || start >= node.start_byte())
        })
    };
    if !unmasked(call, "local", masks.local) {
        return None;
    }
    let args = child_by_field(call, "arguments")?;
    let mut cursor = args.walk();
    let mut arguments = args
        .named_children(&mut cursor)
        .filter(|arg| arg.kind() == "argument");
    let name = |arg| child_by_field(arg, "name").map(|tag| strip_quotes(trimmed(cx, tag)));
    let first = arguments.next()?;
    let Some(second) = arguments.next() else {
        return (first_of_kind(args, &["comma", ","]).is_none()
            && matches!(name(first), None | Some("expr"))
            && child_by_field(first, "value").is_some())
        .then_some((first, None));
    };
    if arguments.next().is_some() {
        return None;
    }
    let (expr, envir) = match (name(first), name(second)) {
        (None | Some("expr"), None | Some("envir")) => (first, second),
        (Some("envir"), None | Some("expr")) | (None, Some("expr")) => (second, first),
        _ => return None,
    };
    child_by_field(expr, "value")?;
    let env = child_by_field(envir, "value")?;
    (env.kind() == "call" && unmasked(env, "new.env", masks.new_env)).then_some((expr, Some(env)))
}

fn can_write_outer_env(cx: &Cx<'_, '_>, node: Node<'_>) -> bool {
    match node.kind() {
        "binary_operator" => matches!(operator_text(cx, node), "<<-" | "->>"),
        "call" => child_by_field(node, "arguments")
            .is_some_and(|args| count_named_child(args, |arg| arg.kind() == "argument") > 2),
        _ => false,
    }
}

fn mask_binding<'t, 's>(cx: &Cx<'_, 's>, node: Node<'t>) -> Option<(Node<'t>, &'s str)> {
    let target = binding_target(cx, node)?;
    let name = strip_quotes(trimmed(cx, target));
    ((EXIT_NAMES.contains(&name) || matches!(name, "local" | "new.env"))
        && !assigns_literal(cx, node))
    .then_some((target, name))
}

fn exit_bindings(cx: &Cx<'_, '_>, scope: Node<'_>, mut masks: LocalMasks) -> DeclPieces {
    let mut names = Vec::new();
    let scanning_local = scope.kind() == "argument";
    let mut stack = vec![(scope, false)];
    while let Some((node, in_nested_local)) = stack.pop() {
        if node.kind() == "function_definition" && node != scope {
            continue;
        }
        if !in_nested_local
            && node.kind() == "call"
            && let Some((expr, envir)) = private_local_args(cx, node, masks)
        {
            if !scanning_local {
                stack.push((expr, true));
            }
            if let Some(env) = envir {
                stack.push((env, false));
            }
            continue;
        }
        if let Some((target, name)) = mask_binding(cx, node)
            && (!in_nested_local || can_write_outer_env(cx, node))
        {
            masks.bind(name, target.start_byte());
            names.push((
                target.start_byte(),
                target.byte_range().len(),
                pos_of(target),
            ));
        }
        if node.named_child_count() != 0 {
            let start = stack.len();
            stack.extend(
                node.named_children(&mut node.walk())
                    .map(|child| (child, in_nested_local)),
            );
            stack[start..].reverse();
        }
    }
    DeclPieces {
        skipped: false,
        names,
    }
}

fn assigns_literal(cx: &Cx<'_, '_>, node: Node<'_>) -> bool {
    if node.kind() != "binary_operator" {
        return false;
    }
    let value = match operator_text(cx, node) {
        "->" | "->>" => child_by_field(node, "lhs"),
        _ => child_by_field(node, "rhs"),
    };
    value.is_some_and(|v| {
        matches!(
            v.kind(),
            "integer"
                | "float"
                | "string"
                | "true"
                | "false"
                | "null"
                | "na"
                | "nan"
                | "inf"
                | "complex"
        )
    })
}

pub(crate) fn blocking_sleep(n: Node<'_>, cx: &Cx<'_, '_>) -> Option<Pos> {
    if n.kind() != "call" {
        return None;
    }
    let function = child_by_field(n, "function")?;
    if base_name(cx, function)? != "Sys.sleep"
        || single_argument_value(n).is_some_and(|value| zero_delay(cx, value))
    {
        return None;
    }
    if function.kind() == "identifier"
        && cx
            .file_names(FileSetKind::SleepFunctions, || sleep_names(cx))
            .is_empty()
    {
        return None;
    }
    Some(pos_of(n))
}

fn base_name<'s>(cx: &Cx<'_, 's>, function: Node<'_>) -> Option<&'s str> {
    let name = match function.kind() {
        "identifier" => function,
        "namespace_operator"
            if strip_quotes(trimmed(cx, child_by_field(function, "lhs")?)) == "base" =>
        {
            child_by_field(function, "rhs")?
        }
        _ => return None,
    };
    Some(strip_quotes(trimmed(cx, name)))
}

fn sleep_names(cx: &Cx<'_, '_>) -> Vec<&'static str> {
    let Some(root) = cx.root() else {
        return Vec::new();
    };
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        if binding_target(cx, node)
            .is_some_and(|name| strip_quotes(trimmed(cx, name)) == "Sys.sleep")
        {
            return Vec::new();
        }
        if node.named_child_count() != 0 {
            stack.extend(node.named_children(&mut node.walk()));
        }
    }
    vec!["Sys.sleep"]
}

fn binding_target<'t>(cx: &Cx<'_, '_>, n: Node<'t>) -> Option<Node<'t>> {
    match n.kind() {
        "binary_operator" => match operator_text(cx, n) {
            "<-" | "<<-" | "=" => child_by_field(n, "lhs"),
            "->" | "->>" => child_by_field(n, "rhs"),
            _ => None,
        },
        "parameter" => child_by_field(n, "name"),
        "for_statement" => child_by_field(n, "variable"),
        "call" if base_name(cx, child_by_field(n, "function")?) == Some("assign") => {
            lookup_value(cx, n, "x").filter(|name| name.kind() == "string")
        }
        _ => None,
    }
}

fn zero_delay(cx: &Cx<'_, '_>, mut value: Node<'_>) -> bool {
    loop {
        let inner = match value.kind() {
            "parenthesized_expression" => child_by_field(value, "body"),
            "unary_operator" if matches!(operator_text(cx, value), "+" | "-") => {
                child_by_field(value, "rhs")
            }
            "integer" | "float" => break,
            _ => return false,
        };
        let Some(inner) = inner else {
            return false;
        };
        value = inner;
    }
    let literal = trimmed(cx, value).trim_end_matches('L');
    let (digits, exponent) = match literal
        .strip_prefix("0x")
        .or_else(|| literal.strip_prefix("0X"))
    {
        Some(hex) => (hex, ['p', 'P']),
        None => (literal, ['e', 'E']),
    };
    let mantissa = digits.split_once(exponent).map_or(digits, |(head, _)| head);
    mantissa.bytes().all(|byte| matches!(byte, b'0' | b'.'))
}
