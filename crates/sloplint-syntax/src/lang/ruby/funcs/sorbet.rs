use std::collections::HashMap;

use sloplint_core::facts::{Param, PrimitiveKind};
use tree_sitter::Node;

use super::field_text;
use crate::hooks::{
    Cx, DeclPieces, child_by_field, only_named_child_matching, pos_of, slice, text,
};

pub(super) fn annotate<'s>(
    cx: &Cx<'_, 's>,
    method: Node<'_>,
    formals: Node<'_>,
    params: &mut [Param<'s>],
) {
    let Some(args) = signature(cx, method) else {
        return;
    };
    let mut types = HashMap::with_capacity(params.len());
    let mut arguments = args.walk();
    let mut pairs = args
        .named_children(&mut arguments)
        .filter(|n| n.kind() != "comment");
    let mut cursor = formals.walk();
    for formal in formals
        .named_children(&mut cursor)
        .filter(|n| n.kind() != "comment")
    {
        let Some(pair) = pairs.next() else {
            return;
        };
        let Some((name, ty)) = matched_type(cx, formal, pair) else {
            return;
        };
        if types.insert(name, ty).is_some() {
            return;
        }
    }
    if pairs.next().is_some() {
        return;
    }
    for param in params {
        let Some(&ty) = types.get(param.name) else {
            continue;
        };
        let kind = match ty {
            "String" | "::String" => PrimitiveKind::Str,
            "Integer" | "::Integer" => PrimitiveKind::Int,
            "Float" | "::Float" => PrimitiveKind::Float,
            "T::Boolean" | "::T::Boolean" => PrimitiveKind::Bool,
            _ => continue,
        };
        if !shadowed(cx, ty) {
            param.ty = Some(ty);
            param.primitive_kind = kind;
        }
    }
}

pub(in crate::lang::ruby) fn missing_annotations<'s>(
    cx: &Cx<'_, 's>,
    method: Node<'_>,
    params: &[Param<'s>],
) -> Vec<&'s str> {
    if !typed_strict_or_strong(cx)
        || adjacent_sig(cx)
        || field_text(cx, method, "object").is_some_and(|name| name != "self")
        || !in_sig_scope(cx, method.start_byte())
    {
        return Vec::new();
    }
    let mut missing: Vec<&'s str> = params.iter().map(|param| param.name).collect();
    missing.push("return");
    missing
}

fn typed_strict_or_strong(cx: &Cx<'_, '_>) -> bool {
    cx.src
        .lines()
        .map(str::trim)
        .take_while(|line| line.is_empty() || line.starts_with('#'))
        .find_map(|line| {
            let value = line
                .strip_prefix('#')?
                .trim_start()
                .strip_prefix("typed:")?;
            Some(matches!(value.trim(), "strict" | "strong"))
        })
        .unwrap_or(false)
}

fn adjacent_sig(cx: &Cx<'_, '_>) -> bool {
    let Some(level) = cx.levels.last() else {
        return false;
    };
    let Some((_, earlier)) = level.split_last() else {
        return false;
    };
    let Some(previous) = earlier
        .iter()
        .rev()
        .copied()
        .find(|node| node.is_named() && node.kind() != "comment")
    else {
        return false;
    };
    if field_text(cx, previous, "method") != Some("sig")
        || child_by_field(previous, "receiver").is_some_and(|receiver| text(cx, receiver) != "self")
    {
        return false;
    }
    let Some(body) =
        child_by_field(previous, "block").and_then(|block| child_by_field(block, "body"))
    else {
        return false;
    };
    let Some(result) = only_named_child_matching(body, |child| child.kind() != "comment") else {
        return false;
    };
    matches!(field_text(cx, result, "method"), Some("returns" | "void"))
        || text(cx, result) == "void"
}

fn in_sig_scope(cx: &Cx<'_, '_>, before: usize) -> bool {
    let mut ancestors = cx.ancestors();
    let Some(body) = ancestors.next() else {
        return false;
    };
    if body.kind() != "body_statement" {
        return false;
    }
    let Some(parent) = ancestors.next() else {
        return false;
    };
    if !matches!(parent.kind(), "class" | "module") {
        return false;
    }
    extends_sig(cx, body, before) && !shadowed(cx, "T") && !shadowed(cx, "T::Sig")
}

fn extends_sig(cx: &Cx<'_, '_>, body: Node<'_>, before: usize) -> bool {
    cx.members.decl_pieces(
        body,
        || bindings(cx, body),
        |decl| {
            !decl.skipped
                && decl.names.iter().any(|&(start, len, _)| {
                    start < before && slice(cx.src, start, start + len) == "extend"
                })
        },
    )
}

fn matched_type<'s>(
    cx: &Cx<'_, 's>,
    formal: Node<'_>,
    pair: Node<'_>,
) -> Option<(&'s str, &'s str)> {
    let name = match formal.kind() {
        "identifier" => text(cx, formal),
        "keyword_parameter"
        | "optional_parameter"
        | "splat_parameter"
        | "hash_splat_parameter"
        | "block_parameter" => field_text(cx, formal, "name")?,
        _ => return None,
    };
    let key = child_by_field(pair, "key")?;
    if pair.kind() != "pair" || key.kind() != "hash_key_symbol" || text(cx, key) != name {
        return None;
    }
    Some((name, field_text(cx, pair, "value")?))
}

fn signature<'t>(cx: &Cx<'t, '_>, method: Node<'_>) -> Option<Node<'t>> {
    let (_, earlier) = cx.levels.last()?.split_last()?;
    let mut previous = earlier
        .iter()
        .rev()
        .copied()
        .filter(|n| n.is_named() && n.kind() != "comment");
    let sig = previous.next()?;
    if !bare_call(cx, sig, "sig")
        || child_by_field(sig, "arguments").is_some()
        || previous.next().is_some_and(|n| bare_call(cx, n, "sig"))
        || field_text(cx, method, "object").is_some_and(|name| name != "self")
    {
        return None;
    }
    let block = child_by_field(sig, "block")?;
    if child_by_field(block, "parameters").is_some() {
        return None;
    }
    let body = child_by_field(block, "body")?;
    let result = only_named_child_matching(body, |node| node.kind() != "comment")?;
    if result.kind() != "call"
        || field_text(cx, result, "operator") != Some(".")
        || child_by_field(result, "block").is_some()
    {
        return None;
    }
    match (
        field_text(cx, result, "method")?,
        child_by_field(result, "arguments"),
    ) {
        ("void", None) => {}
        ("returns", Some(args)) => {
            only_named_child_matching(args, |node| node.kind() != "comment")?;
        }
        _ => return None,
    }
    let params = child_by_field(result, "receiver")?;
    if !bare_call(cx, params, "params") || child_by_field(params, "block").is_some() {
        return None;
    }
    if !in_sig_scope(cx, sig.start_byte()) {
        return None;
    }
    child_by_field(params, "arguments")
}

fn bare_call(cx: &Cx<'_, '_>, node: Node<'_>, name: &str) -> bool {
    node.kind() == "call"
        && child_by_field(node, "receiver").is_none()
        && field_text(cx, node, "method") == Some(name)
}

fn shadowed(cx: &Cx<'_, '_>, ty: &str) -> bool {
    let name = ty.strip_prefix("::").unwrap_or(ty);
    cx.ancestors()
        .filter(|n| matches!(n.kind(), "program" | "body_statement"))
        .any(|scope| {
            if ty.starts_with("::") && scope.kind() != "program" {
                return false;
            }
            cx.members.decl_pieces(
                scope,
                || bindings(cx, scope),
                |decl| {
                    decl.names.iter().any(|&(start, len, _)| {
                        let local = slice(cx.src, start, start + len);
                        local.strip_prefix("::").unwrap_or(local) == name
                    })
                },
            )
        })
}

fn bindings(cx: &Cx<'_, '_>, scope: Node<'_>) -> DeclPieces {
    let mut decl = DeclPieces {
        skipped: false,
        names: Vec::new(),
    };
    let mut cursor = scope.walk();
    for node in scope.named_children(&mut cursor) {
        let binding = match node.kind() {
            "call" if bare_call(cx, node, "extend") && child_by_field(node, "block").is_none() => {
                let Some(args) = child_by_field(node, "arguments") else {
                    continue;
                };
                let Some(arg) = only_named_child_matching(args, |n| n.kind() != "comment") else {
                    continue;
                };
                if !matches!(text(cx, arg), "T::Sig" | "::T::Sig") {
                    continue;
                }
                child_by_field(node, "method")
            }
            "class" | "module" | "alias" => child_by_field(node, "name"),
            "assignment" | "operator_assignment" => child_by_field(node, "left"),
            "singleton_method" if field_text(cx, node, "object") == Some("self") => {
                child_by_field(node, "name")
            }
            "singleton_class" if field_text(cx, node, "value") == Some("self") => {
                if let Some(body) = child_by_field(node, "body") {
                    let mut methods = body.walk();
                    decl.skipped |= body.named_children(&mut methods).any(|method| {
                        matches!(method.kind(), "method" | "alias")
                            && matches!(field_text(cx, method, "name"), Some("sig" | "extend"))
                    });
                }
                continue;
            }
            _ => continue,
        };
        let Some(binding) = binding else { continue };
        match text(cx, binding) {
            "sig" | "extend" if node.kind() != "call" => decl.skipped = true,
            name if matches!(
                name.strip_prefix("::").unwrap_or(name),
                "extend" | "T" | "T::Sig" | "T::Boolean" | "String" | "Integer" | "Float"
            ) =>
            {
                decl.names.push((
                    binding.start_byte(),
                    binding.end_byte() - binding.start_byte(),
                    pos_of(binding),
                ));
            }
            _ => {}
        }
    }
    decl
}
