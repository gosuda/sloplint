//! Go struct-literal field-copy extraction, same-type rebuild suppression, and origin resolution.

use sloplint_core::facts::{CopyOrigin, FieldCopy};
use tree_sitter::Node;

use super::go_var_specs;
use crate::hooks::{
    Cx, child_by_field, first_named_child, has_child_kind, named_children, pos_of, text,
};

#[derive(Clone, Copy)]
struct ResolvedBinding<'t> {
    origin: CopyOrigin,
    ty: Option<Node<'t>>,
}

pub(crate) fn go_struct_lit<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> Option<FieldCopy<'s>> {
    go_struct_lit_with_origin(cx, n).map(|(copy, _)| copy)
}

pub(crate) fn go_struct_lit_with_origin<'s>(
    cx: &Cx<'_, 's>,
    n: Node<'_>,
) -> Option<(FieldCopy<'s>, Option<CopyOrigin>)> {
    if n.kind() != "composite_literal" {
        return None;
    }
    let body = child_by_field(n, "body")?;
    let mut fields = 0u32;
    let mut source: Option<&'s str> = None;
    let mut poisoned = false;
    for el in named_children(body) {
        if el.kind() == "comment" {
            continue;
        }
        if el.kind() != "keyed_element" {
            poisoned = true;
            continue;
        }
        fields += 1;
        match (source, go_keyed(cx, el)) {
            (None, Some(s)) => source = Some(s),
            (Some(a), Some(b)) if a == b => {}
            _ => poisoned = true,
        }
    }
    if fields == 0 {
        return None;
    }
    let copy_source = if poisoned { None } else { source };
    let mut origin = None;
    if let Some(src_name) = copy_source
        && let Some(resolved) = resolve_source(cx, n, src_name)
    {
        if let (Some(bind_ty), Some(lit_ty)) = (resolved.ty, child_by_field(n, "type"))
            && same_declared_type(cx, bind_ty, lit_ty)
        {
            return None;
        }
        origin = Some(resolved.origin);
    }
    Some((
        FieldCopy {
            pos: pos_of(n),
            fields,
            source: copy_source,
        },
        origin,
    ))
}

fn go_keyed<'s>(cx: &Cx<'_, 's>, el: Node<'_>) -> Option<&'s str> {
    let key = unwrap_literal_element(child_by_field(el, "key")?);
    if key.kind() != "identifier" {
        return None;
    }
    let val = unwrap_literal_element(child_by_field(el, "value")?);
    if val.kind() != "selector_expression" {
        return None;
    }
    let obj = child_by_field(val, "operand")?;
    if obj.kind() != "identifier" {
        return None;
    }
    if child_by_field(val, "field").map_or("", |f| text(cx, f)) != text(cx, key) {
        return None;
    }
    Some(text(cx, obj))
}

fn unwrap_literal_element(n: Node<'_>) -> Node<'_> {
    if n.kind() == "literal_element" && n.named_child_count() == 1 {
        return n.named_child(0).unwrap_or(n);
    }
    n
}

fn resolve_source<'t>(cx: &Cx<'t, '_>, lit: Node<'_>, name: &str) -> Option<ResolvedBinding<'t>> {
    let at = lit.start_byte();
    let levels: Vec<(Node<'t>, &[Node<'t>])> = cx
        .levels
        .iter()
        .rev()
        .filter_map(|level| level.split_last().map(|(&last, rest)| (last, rest)))
        .collect();
    for (idx, &(current, earlier)) in levels.iter().enumerate() {
        let parent = levels.get(idx + 1).map(|&(node, _)| node);
        if is_stmt_container(parent)
            && let Some(found) = resolve_in_siblings(cx, earlier, &levels[idx + 1..], name, at)
        {
            return Some(found);
        }
        if let Some(found) = resolve_on_ancestor(cx, current, parent, name, at) {
            return Some(found);
        }
    }
    None
}

fn is_stmt_container(parent: Option<Node<'_>>) -> bool {
    parent.is_some_and(|p| {
        matches!(
            p.kind(),
            "statement_list"
                | "block"
                | "expression_case"
                | "type_case"
                | "default_case"
                | "communication_case"
        )
    })
}

fn resolve_in_siblings<'t>(
    cx: &Cx<'t, '_>,
    earlier: &[Node<'t>],
    ancestors: &[(Node<'t>, &[Node<'t>])],
    name: &str,
    at: usize,
) -> Option<ResolvedBinding<'t>> {
    for &sibling in earlier.iter().rev() {
        if sibling.end_byte() > at {
            continue;
        }
        if let Some(mut bound) = stmt_binding(cx, sibling, name, at) {
            if sibling.kind() == "short_var_declaration"
                && let Some(fn_bound) = top_body_signature_binding(cx, ancestors, name)
            {
                return Some(fn_bound);
            }
            if bound.ty.is_none() {
                bound.ty = earlier
                    .iter()
                    .rev()
                    .filter(|s| s.end_byte() < sibling.start_byte())
                    .find_map(|s| stmt_binding(cx, *s, name, at).and_then(|b| b.ty));
            }
            return Some(bound);
        }
    }
    None
}

fn top_body_signature_binding<'t>(
    cx: &Cx<'t, '_>,
    ancestors: &[(Node<'t>, &[Node<'t>])],
    name: &str,
) -> Option<ResolvedBinding<'t>> {
    let mut iter = ancestors.iter().map(|&(node, _)| node);
    let first = iter.next()?;
    let func = match first.kind() {
        "statement_list" => {
            let block = iter.next()?;
            if block.kind() != "block" {
                return None;
            }
            iter.next()?
        }
        "block" => iter.next()?,
        _ => return None,
    };
    function_signature_binding(cx, func, name)
}

fn resolve_on_ancestor<'t>(
    cx: &Cx<'t, '_>,
    current: Node<'t>,
    parent: Option<Node<'t>>,
    name: &str,
    at: usize,
) -> Option<ResolvedBinding<'t>> {
    match current.kind() {
        "if_statement" | "expression_switch_statement" | "for_clause" => {
            let init = child_by_field(current, "initializer")?;
            (init.end_byte() <= at)
                .then(|| stmt_binding(cx, init, name, at))
                .flatten()
        }
        "for_statement" => {
            for child in named_children(current) {
                if child.kind() == "for_clause"
                    && let Some(init) = child_by_field(child, "initializer")
                    && init.end_byte() <= at
                    && let Some(found) = stmt_binding(cx, init, name, at)
                {
                    return Some(found);
                }
                if child.kind() == "range_clause"
                    && child.end_byte() <= at
                    && has_child_kind(child, ":=")
                    && child_by_field(child, "left").is_some_and(|l| list_binds(cx, l, name))
                {
                    return Some(ResolvedBinding {
                        origin: CopyOrigin::NonReceiver,
                        ty: None,
                    });
                }
            }
            None
        }
        "type_case" | "default_case" => {
            let switch = parent.filter(|p| p.kind() == "type_switch_statement")?;
            if let Some(alias) = child_by_field(switch, "alias")
                && alias.end_byte() <= at
                && list_binds(cx, alias, name)
            {
                let ty = (current.kind() == "type_case")
                    .then(|| single_type_case_type(current))
                    .flatten();
                return Some(ResolvedBinding {
                    origin: CopyOrigin::NonReceiver,
                    ty,
                });
            }
            None
        }
        "type_switch_statement" => {
            let init = child_by_field(current, "initializer")?;
            (init.end_byte() <= at)
                .then(|| stmt_binding(cx, init, name, at))
                .flatten()
        }
        "communication_case" => {
            let comm = child_by_field(current, "communication")?;
            (comm.kind() == "receive_statement"
                && comm.end_byte() <= at
                && has_child_kind(comm, ":=")
                && child_by_field(comm, "left").is_some_and(|l| list_binds(cx, l, name)))
            .then_some(ResolvedBinding {
                origin: CopyOrigin::NonReceiver,
                ty: None,
            })
        }
        "func_literal" | "function_declaration" | "method_declaration" => {
            let body = child_by_field(current, "body");
            if body.is_none_or(|b| at < b.start_byte()) {
                return None;
            }
            function_signature_binding(cx, current, name)
        }
        "source_file" => {
            for child in named_children(current) {
                if child.kind() != "var_declaration" {
                    continue;
                }
                if let Some(found) = var_decl_binding(cx, child, name, at) {
                    return Some(found);
                }
            }
            None
        }
        _ => None,
    }
}

fn single_type_case_type(case_node: Node<'_>) -> Option<Node<'_>> {
    let mut types = Vec::new();
    for child in named_children(case_node) {
        if child.kind() == "statement_list" || child.kind() == "comment" {
            continue;
        }
        types.push(child);
    }
    (types.len() == 1).then(|| types[0])
}

fn function_signature_binding<'t>(
    cx: &Cx<'t, '_>,
    func: Node<'t>,
    name: &str,
) -> Option<ResolvedBinding<'t>> {
    if let Some(params) = child_by_field(func, "parameters")
        && let Some(ty) = param_list_type(cx, params, name)
    {
        return Some(ResolvedBinding {
            origin: CopyOrigin::NonReceiver,
            ty,
        });
    }
    if let Some(result) = child_by_field(func, "result")
        && result.kind() == "parameter_list"
        && let Some(ty) = param_list_type(cx, result, name)
    {
        return Some(ResolvedBinding {
            origin: CopyOrigin::NonReceiver,
            ty,
        });
    }
    if func.kind() == "method_declaration"
        && let Some(recv) = child_by_field(func, "receiver")
        && let Some(ty) = param_list_type(cx, recv, name)
    {
        return Some(ResolvedBinding {
            origin: CopyOrigin::Receiver,
            ty,
        });
    }
    None
}

fn param_list_type<'t>(cx: &Cx<'t, '_>, list: Node<'t>, name: &str) -> Option<Option<Node<'t>>> {
    for decl in named_children(list) {
        if !matches!(
            decl.kind(),
            "parameter_declaration" | "variadic_parameter_declaration"
        ) {
            continue;
        }
        let matches_name = named_children(decl)
            .into_iter()
            .any(|id| id.kind() == "identifier" && text(cx, id) == name);
        if matches_name {
            let ty = (decl.kind() == "parameter_declaration")
                .then(|| child_by_field(decl, "type"))
                .flatten();
            return Some(ty);
        }
    }
    None
}

fn stmt_binding<'t>(
    cx: &Cx<'t, '_>,
    stmt: Node<'t>,
    name: &str,
    at: usize,
) -> Option<ResolvedBinding<'t>> {
    match stmt.kind() {
        "short_var_declaration" => {
            let left = child_by_field(stmt, "left")?;
            let index = list_bind_index(cx, left, name)?;
            let ty = child_by_field(stmt, "right")
                .and_then(|right| rhs_expr_at(right, index, list_count(left)))
                .and_then(|expr| infer_expr_type(cx, expr));
            Some(ResolvedBinding {
                origin: CopyOrigin::NonReceiver,
                ty,
            })
        }
        "var_declaration" => var_decl_binding(cx, stmt, name, at),
        "receive_statement" if has_child_kind(stmt, ":=") => child_by_field(stmt, "left")
            .filter(|l| list_binds(cx, *l, name))
            .map(|_| ResolvedBinding {
                origin: CopyOrigin::NonReceiver,
                ty: None,
            }),
        "labeled_statement" => named_children(stmt)
            .into_iter()
            .find(|c| c.kind() != "label_name" && c.kind() != "comment")
            .and_then(|inner| stmt_binding(cx, inner, name, at)),
        _ => None,
    }
}

fn var_decl_binding<'t>(
    cx: &Cx<'t, '_>,
    decl: Node<'t>,
    name: &str,
    at: usize,
) -> Option<ResolvedBinding<'t>> {
    for spec in go_var_specs(decl) {
        if spec.start_byte() <= at && at < spec.end_byte() {
            continue;
        }
        let ids: Vec<Node<'t>> = named_children(spec)
            .into_iter()
            .filter(|c| c.kind() == "identifier")
            .collect();
        let Some(index) = ids.iter().position(|id| text(cx, *id) == name) else {
            continue;
        };
        let ty = child_by_field(spec, "type").or_else(|| {
            child_by_field(spec, "value")
                .and_then(|val| rhs_expr_at(val, index, ids.len()))
                .and_then(|expr| infer_expr_type(cx, expr))
        });
        return Some(ResolvedBinding {
            origin: CopyOrigin::NonReceiver,
            ty,
        });
    }
    None
}

fn list_binds(cx: &Cx<'_, '_>, list: Node<'_>, name: &str) -> bool {
    list_bind_index(cx, list, name).is_some()
}

fn list_count(list: Node<'_>) -> usize {
    if list.kind() == "expression_list" {
        list.named_child_count()
    } else {
        1
    }
}

fn list_bind_index(cx: &Cx<'_, '_>, list: Node<'_>, name: &str) -> Option<usize> {
    if list.kind() == "identifier" {
        return (text(cx, list) == name).then_some(0);
    }
    named_children(list)
        .into_iter()
        .position(|id| id.kind() == "identifier" && text(cx, id) == name)
}

fn rhs_expr_at(right: Node<'_>, index: usize, lhs_len: usize) -> Option<Node<'_>> {
    if right.kind() != "expression_list" {
        return (index == 0 && lhs_len == 1).then_some(right);
    }
    let exprs: Vec<Node<'_>> = named_children(right)
        .into_iter()
        .filter(|c| c.kind() != "comment")
        .collect();
    (exprs.len() == lhs_len)
        .then(|| exprs.get(index).copied())
        .flatten()
}

fn infer_expr_type<'t>(cx: &Cx<'t, '_>, expr: Node<'t>) -> Option<Node<'t>> {
    let mut cur = expr;
    while cur.kind() == "parenthesized_expression" {
        cur = first_named_child(cur)?;
    }
    match cur.kind() {
        "composite_literal" | "type_assertion_expression" => child_by_field(cur, "type"),
        "unary_expression"
            if child_by_field(cur, "operator").is_some_and(|op| text(cx, op) == "&") =>
        {
            infer_expr_type(cx, child_by_field(cur, "operand")?)
        }
        "call_expression"
            if child_by_field(cur, "function").is_some_and(|f| text(cx, f) == "new") =>
        {
            let args = child_by_field(cur, "arguments")?;
            named_children(args)
                .into_iter()
                .find(|c| c.kind() != "comment")
        }
        _ => None,
    }
}

fn unwrap_nominal_type(mut node: Node<'_>, allow_pointer: bool) -> Option<Node<'_>> {
    while node.kind() == "parenthesized_type" {
        node = first_named_child(node)?;
    }
    if allow_pointer && node.kind() == "pointer_type" {
        node = first_named_child(node)?;
        while node.kind() == "parenthesized_type" {
            node = first_named_child(node)?;
        }
    }
    matches!(
        node.kind(),
        "type_identifier" | "qualified_type" | "generic_type"
    )
    .then_some(node)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum TypeResolution {
    Package,
    PackageType(usize),
    Local(usize),
    TypeParameter(usize),
}

#[derive(Clone, Copy)]
struct TypeBinding<'t> {
    resolution: TypeResolution,
    spec: Option<Node<'t>>,
}

fn type_parameter_declaration<'t>(
    cx: &Cx<'t, '_>,
    name: &str,
    usage: Node<'t>,
) -> Option<Node<'t>> {
    let mut current = usage;
    while let Some(parent) = current.parent() {
        if parent.kind() == "function_declaration" {
            if let Some(parameters) = child_by_field(parent, "type_parameters") {
                for declaration in named_children(parameters) {
                    if declaration.kind() != "type_parameter_declaration" {
                        continue;
                    }
                    let mut cursor = declaration.walk();
                    for identifier in declaration.children_by_field_name("name", &mut cursor) {
                        if text(cx, identifier) == name {
                            return Some(identifier);
                        }
                    }
                }
            }
            return None;
        }
        current = parent;
    }
    None
}

fn package_type_declaration<'t>(cx: &Cx<'t, '_>, name: &str, usage: Node<'t>) -> Option<Node<'t>> {
    let mut root = usage;
    while let Some(parent) = root.parent() {
        root = parent;
    }
    if root.kind() != "source_file" {
        return None;
    }
    for declaration in named_children(root) {
        if declaration.kind() != "type_declaration" {
            continue;
        }
        for spec in named_children(declaration) {
            if matches!(spec.kind(), "type_spec" | "type_alias")
                && child_by_field(spec, "name").is_some_and(|id| text(cx, id) == name)
            {
                return Some(spec);
            }
        }
    }
    None
}

fn type_declaration_spec<'t>(
    cx: &Cx<'t, '_>,
    declaration: Node<'t>,
    name: &str,
) -> Option<Node<'t>> {
    named_children(declaration).into_iter().find(|spec| {
        matches!(spec.kind(), "type_spec" | "type_alias")
            && child_by_field(*spec, "name").is_some_and(|node| text(cx, node) == name)
    })
}

fn statement_type_declaration(statement: Node<'_>) -> Option<Node<'_>> {
    match statement.kind() {
        "type_declaration" => Some(statement),
        "labeled_statement" => named_children(statement)
            .into_iter()
            .find(|child| child.kind() != "label_name" && child.kind() != "comment")
            .and_then(statement_type_declaration),
        _ => None,
    }
}

fn local_type_declaration<'t>(cx: &Cx<'t, '_>, name: &str, usage: Node<'t>) -> Option<Node<'t>> {
    let mut child = usage;
    let mut ancestor = usage.parent();
    while let Some(scope) = ancestor {
        if scope.kind() == "statement_list" {
            for sibling in named_children(scope) {
                if sibling.id() == child.id() {
                    break;
                }
                if sibling.end_byte() <= usage.start_byte()
                    && let Some(declaration) = statement_type_declaration(sibling)
                    && let Some(spec) = type_declaration_spec(cx, declaration, name)
                {
                    return Some(spec);
                }
            }
        }
        if scope.kind() == "source_file" {
            return None;
        }
        child = scope;
        ancestor = scope.parent();
    }
    None
}

fn direct_type_binding<'t>(cx: &Cx<'t, '_>, name: &str, usage: Node<'t>) -> TypeBinding<'t> {
    if let Some(spec) = local_type_declaration(cx, name, usage) {
        return TypeBinding {
            resolution: TypeResolution::Local(spec.id()),
            spec: Some(spec),
        };
    }
    if let Some(declaration) = type_parameter_declaration(cx, name, usage) {
        return TypeBinding {
            resolution: TypeResolution::TypeParameter(declaration.id()),
            spec: None,
        };
    }
    if let Some(spec) = package_type_declaration(cx, name, usage) {
        return TypeBinding {
            resolution: TypeResolution::PackageType(spec.id()),
            spec: Some(spec),
        };
    }
    TypeBinding {
        resolution: TypeResolution::Package,
        spec: None,
    }
}

fn simple_alias_target(mut target: Node<'_>) -> Option<Node<'_>> {
    while target.kind() == "parenthesized_type" {
        target = first_named_child(target)?;
    }
    (target.kind() == "type_identifier").then_some(target)
}

fn type_resolution(cx: &Cx<'_, '_>, name: &str, usage: Node<'_>) -> TypeResolution {
    let mut binding = direct_type_binding(cx, name, usage);
    let mut seen = Vec::new();
    while let Some(spec) = binding.spec {
        if spec.kind() != "type_alias" || seen.contains(&spec.id()) {
            break;
        }
        seen.push(spec.id());
        let Some(target) = child_by_field(spec, "type").and_then(simple_alias_target) else {
            break;
        };
        binding = direct_type_binding(cx, text(cx, target), target);
    }
    binding.resolution
}

fn collect_type_resolutions(
    cx: &Cx<'_, '_>,
    node: Node<'_>,
    resolutions: &mut Vec<TypeResolution>,
) {
    if node.kind() == "qualified_type" {
        return;
    }
    if node.kind() == "type_identifier" {
        resolutions.push(type_resolution(cx, text(cx, node), node));
        return;
    }
    for child in named_children(node) {
        collect_type_resolutions(cx, child, resolutions);
    }
}

fn same_declared_type(cx: &Cx<'_, '_>, bind_ty: Node<'_>, lit_ty: Node<'_>) -> bool {
    let Some(lhs) = unwrap_nominal_type(bind_ty, true) else {
        return false;
    };
    let Some(rhs) = unwrap_nominal_type(lit_ty, false) else {
        return false;
    };
    if !text(cx, lhs)
        .chars()
        .filter(|ch| !ch.is_whitespace())
        .eq(text(cx, rhs).chars().filter(|ch| !ch.is_whitespace()))
    {
        return false;
    }
    let mut left = Vec::new();
    let mut right = Vec::new();
    collect_type_resolutions(cx, lhs, &mut left);
    collect_type_resolutions(cx, rhs, &mut right);
    left == right
}
