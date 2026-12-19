use std::collections::HashSet;

use sloplint_core::facts::{FieldCopy, Handler};
use tree_sitter::Node;

use super::shapes::{COMMENT_KINDS, direct_expr};
use crate::hooks::{
    Cx, any_named_child, child_by_field, find_named_child, first_named_child_matching,
    has_child_kind, narrow, only_named_child_matching, pos_of, text,
};

fn simple_name<'s>(cx: &Cx<'_, 's>, expr: Node<'_>) -> Option<&'s str> {
    let node = direct_expr(expr)?;
    if node.kind() != "name_segment" || node.child_count() != 1 {
        return None;
    }
    Some(text(cx, node))
}

fn member<'t, 's>(cx: &Cx<'_, 's>, expr: Node<'t>) -> Option<(Node<'t>, &'s str)> {
    let node = direct_expr(expr)?;
    if node.kind() != "suffix_expression" {
        return None;
    }
    let mut cursor = node.walk();
    let mut parts = node.children(&mut cursor).filter(|n| !n.is_extra());
    let base = parts.next()?;
    if parts.next()?.kind() != "." {
        return None;
    }
    let field = parts.next()?;
    (field.kind() == "identifier" && parts.next().is_none()).then(|| (base, text(cx, field)))
}

fn declared_type<'s>(cx: &Cx<'_, 's>, decl: Node<'_>) -> Option<&'s str> {
    let ty = first_named_child_matching(decl, &["named_type"])?;
    let path = first_named_child_matching(ty, &["qualified_name"])?;
    (path.child_count() == 1).then(|| text(cx, path))
}

fn call_result<'s>(cx: &Cx<'_, 's>, scope: Node<'_>, stmt: Node<'_>) -> Option<&'s str> {
    if !has_child_kind(stmt, ":=") {
        return None;
    }
    let rhs = only_named_child_matching(stmt, |n| n.kind() == "rhs")?;
    let call = direct_expr(first_named_child_matching(rhs, &["equiv_expression"])?)?;
    if !matches!(call.kind(), "suffix_expression" | "call_expression")
        || !has_child_kind(call, "(")
        || has_child_kind(call, ".")
    {
        return None;
    }
    let name = simple_name(cx, first_named_child_matching(call, &["equiv_expression"])?)?;
    if local_binding(cx, name).is_some() {
        return None;
    }
    let decl = only_named_child_matching(scope, |n| {
        matches!(n.kind(), "method_decl" | "function_decl")
            && child_by_field(n, "name").is_some_and(|id| text(cx, id) == name)
    })?;
    if decl.kind() == "function_decl" {
        return declared_type(cx, decl);
    }
    let mut cursor = decl.walk();
    let outputs = decl
        .named_children(&mut cursor)
        .filter(|n| n.kind() == "formals")
        .nth(1)?;
    let result = only_named_child_matching(outputs, |n| n.kind() == "formal")?;
    declared_type(cx, result)
}

fn local_binding<'t>(cx: &Cx<'t, '_>, name: &str) -> Option<Node<'t>> {
    let binds = |n| child_by_field(n, "name").is_some_and(|id| text(cx, id) == name);
    for level in cx.levels.iter().rev().skip(1) {
        let (&node, prior) = level.split_last()?;
        match node.kind() {
            "method_decl" | "function_decl" | "iterator_decl" | "constructor_decl" => {
                let formals = first_named_child_matching(node, &["formals"])?;
                return find_named_child(formals, binds);
            }
            "lambda_expression"
            | "case_stmt_clause"
            | "case_expr_clause"
            | "fn_case_expr_clause"
            | "fn_let_expression"
            | "let_expression"
            | "let_or_fail_expression"
            | "forall_statement"
            | "quantifier_expression"
            | "for_statement" => return None,
            _ => {}
        }
        for &stmt in prior
            .iter()
            .rev()
            .filter(|n| n.kind() == "var_decl_statement")
        {
            if has_child_kind(stmt, "case_pattern") {
                return None;
            }
            let local = find_named_child(stmt, |n| n.kind() == "local_var_decl" && binds(n));
            if local.is_some() {
                return local;
            }
        }
    }
    None
}

fn value_type<'s>(cx: &Cx<'_, 's>, scope: Node<'_>, name: &str) -> Option<&'s str> {
    let binding = local_binding(cx, name)?;
    if binding.kind() == "local_var_decl" && !has_child_kind(binding, ":") {
        return call_result(cx, scope, binding.parent()?);
    }
    declared_type(cx, binding)
}

fn local_scope<'t>(cx: &Cx<'t, '_>) -> Option<Node<'t>> {
    let scope = cx
        .ancestors()
        .find(|n| matches!(n.kind(), "module_body" | "source_file" | "class_member"))?;
    (scope.kind() != "class_member").then_some(scope)
}

fn constructor<'t>(
    cx: &Cx<'_, '_>,
    scope: Node<'t>,
    (owner, name): (Option<&str>, &str),
) -> Option<(Node<'t>, Node<'t>)> {
    let mut found = None;
    let mut cursor = scope.walk();
    for decl in scope.named_children(&mut cursor) {
        if owner.is_none()
            && matches!(decl.kind(), "function_decl" | "method_decl")
            && child_by_field(decl, "name").is_some_and(|id| text(cx, id) == name)
        {
            return None;
        }
        if decl.kind() != "datatype_decl" {
            continue;
        }
        let datatype = text(cx, child_by_field(decl, "name")?);
        if owner.is_some_and(|ty| ty != datatype) {
            continue;
        }
        let Some(ctor) = find_named_child(decl, |n| {
            n.kind() == "datatype_ctor"
                && child_by_field(n, "name").is_some_and(|id| text(cx, id) == name)
        }) else {
            continue;
        };
        if found.replace((decl, ctor)).is_some() {
            return None;
        }
    }
    found
}

pub(super) fn field_copy<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> Option<FieldCopy<'s>> {
    if !matches!(n.kind(), "suffix_expression" | "call_expression")
        || !has_child_kind(n, "actual_binding")
    {
        return None;
    }
    let mut fields = HashSet::new();
    let mut source = None;
    let mut cursor = n.walk();
    for binding in n
        .named_children(&mut cursor)
        .filter(|c| c.kind() == "actual_binding")
    {
        let name = text(cx, first_named_child_matching(binding, &["identifier"])?);
        let value = first_named_child_matching(binding, &["equiv_expression"])?;
        let (base, field) = member(cx, value)?;
        let root = simple_name(cx, base)?;
        if field != name || source.is_some_and(|s| s != root) || !fields.insert(name) {
            return None;
        }
        source = Some(root);
    }
    let source = source?;
    let scope = local_scope(cx)?;
    let callee = first_named_child_matching(n, &["equiv_expression"])?;
    let (owner, name) = if let Some(name) = simple_name(cx, callee) {
        (None, name)
    } else {
        let (base, name) = member(cx, callee)?;
        (Some(simple_name(cx, base)?), name)
    };
    if local_binding(cx, owner.unwrap_or(name)).is_some() {
        return None;
    }
    let (target, ctor) = constructor(cx, scope, (owner, name))?;
    let count = narrow(fields.len());
    let mut cursor = ctor.walk();
    for formal in ctor
        .named_children(&mut cursor)
        .filter(|c| c.kind() == "datatype_formal")
    {
        if !fields.remove(text(cx, child_by_field(formal, "name")?)) {
            return None;
        }
    }
    let source_type = value_type(cx, scope, source)?;
    if !fields.is_empty()
        || source_type == text(cx, child_by_field(target, "name")?)
        || any_named_child(scope, |n| {
            n.kind() == "synonym_type_decl"
                && child_by_field(n, "name").is_some_and(|id| text(cx, id) == source_type)
        })
    {
        return None;
    }
    Some(FieldCopy {
        pos: pos_of(n),
        fields: count,
        source: Some(source),
    })
}

fn failure_query<'s>(cx: &Cx<'_, 's>, function: Node<'_>) -> Option<&'s str> {
    let body = first_named_child_matching(function, &["function_body"])?;
    let expr = first_named_child_matching(body, &["equiv_expression"])?;
    let query = simple_name(cx, expr).or_else(|| {
        let (base, name) = member(cx, expr)?;
        (direct_expr(base)?.kind() == "this_expression").then_some(name)
    })?;
    query.strip_suffix('?')
}

fn failure_protocol(cx: &Cx<'_, '_>, datatype: Node<'_>, variant: &str) -> bool {
    let mut query = false;
    let mut propagate = false;
    let mut cursor = datatype.walk();
    for item in datatype
        .named_children(&mut cursor)
        .filter(|n| n.kind() == "class_member")
    {
        let Some(function) = first_named_child_matching(item, &["function_decl"]) else {
            continue;
        };
        let formals = first_named_child_matching(function, &["formals"]);
        if has_child_kind(item, "decl_modifier")
            || formals.is_none_or(|f| has_child_kind(f, "formal"))
        {
            continue;
        }
        match child_by_field(function, "name").map(|id| text(cx, id)) {
            Some("IsFailure") if has_child_kind(function, "predicate") => {
                query = failure_query(cx, function) == Some(variant);
            }
            Some("PropagateFailure") => {
                propagate = declared_type(cx, function)
                    == child_by_field(datatype, "name").map(|id| text(cx, id));
            }
            _ => {}
        }
    }
    query && propagate
}

pub(super) fn failure_arm<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> Option<Handler<'s>> {
    if n.kind() != "case_stmt_clause" {
        return None;
    }
    let mut cursor = n.walk();
    let mut code = n
        .named_children(&mut cursor)
        .filter(|c| !c.is_extra() && c.kind() != "attribute");
    let pattern = code.next()?;
    if !matches!(pattern.kind(), "constructor_pattern" | "id_pattern")
        || code.any(|stmt| {
            stmt.kind() != "block_statement"
                || any_named_child(stmt, |c| !COMMENT_KINDS.contains(&c.kind()))
        })
    {
        return None;
    }
    let variant = text(cx, first_named_child_matching(pattern, &["identifier"])?);
    let scope = local_scope(cx)?;
    let scrutinee = first_named_child_matching(cx.parent()?, &["equiv_expression"])?;
    let ty = value_type(cx, scope, simple_name(cx, scrutinee)?)?;
    let (datatype, _) = constructor(cx, scope, (Some(ty), variant))?;
    if !failure_protocol(cx, datatype, variant) {
        return None;
    }
    Some(Handler {
        pos: pos_of(n),
        stmts: Vec::new(),
        has_else: false,
        try_imports_only: false,
        in_cleanup: false,
    })
}
