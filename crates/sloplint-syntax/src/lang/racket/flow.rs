//! Racket control facts: `with-handlers` arms, `match` wildcard arms,
//! `cond` alternatives after escape-continuation exits, and inline
//! `test` submodules.

use sloplint_core::facts::{CallKind, Handler, Pos, ScrutineeKind, Stmt, WildcardArm};
use sloplint_core::role::CodeRole;
use tree_sitter::Node;

use crate::hooks::{Cx, narrow, pos_of, text};

use super::head::{Head, lookup_head};
use super::{code_child, code_children, context, head_child, head_name, params_of_nodes, scope};

/// A `[predicate handler]` arm passes exactly one positional argument.
pub(super) fn handler<'s>(n: Node<'_>, cx: &Cx<'_, 's>) -> Option<Handler<'s>> {
    if !context::is_handler(cx) {
        return None;
    }
    let arm = code_children(n);
    let [_, procedure] = arm.as_slice() else {
        return None;
    };
    Some(Handler {
        pos: pos_of(n),
        stmts: handler_stmts(cx, *procedure)?,
        has_else: false,
        try_imports_only: false,
        in_cleanup: false,
    })
}

fn handler_stmts<'s>(cx: &Cx<'_, 's>, procedure: Node<'_>) -> Option<Vec<Stmt<'s>>> {
    match procedure.kind() {
        "symbol" => match text(cx, procedure) {
            "void" if scope::library(cx, "void") => Some(Vec::new()),
            "raise" if scope::library(cx, "raise") => Some(vec![Stmt::Rethrow]),
            _ => None,
        },
        "list" => {
            let name = head_name(cx, procedure)?;
            if lookup_head(name) != Some(Head::Lambda) || !scope::library(cx, name) {
                return None;
            }
            let kids = code_children(procedure);
            let [_, formals, body @ ..] = kids.as_slice() else {
                return None;
            };
            lambda_stmts(cx, *formals, body)
        }
        _ => None,
    }
}

fn lambda_stmts<'s>(
    cx: &Cx<'_, 's>,
    formals: Node<'_>,
    body: &[Node<'_>],
) -> Option<Vec<Stmt<'s>>> {
    if body.is_empty() || !matches!(formals.kind(), "symbol" | "list") {
        return None;
    }
    let mut stmts = Vec::new();
    let mut parameter = None;
    if formals.kind() == "list" {
        let nodes = code_children(formals);
        let params = params_of_nodes(cx, &nodes);
        let caught = params.iter().position(|param| !param.keyword_only)?;
        let slots = nodes
            .into_iter()
            .filter(|node| matches!(node.kind(), "symbol" | "list"));
        for (index, (param, slot)) in params.iter().zip(slots).enumerate() {
            if param.is_variadic {
                continue;
            }
            if index == caught {
                parameter = Some(param.name);
                continue;
            }
            if !param.has_default {
                return None;
            }
            let default = code_child(slot, if param.ty.is_some() { 3 } else { 1 })?;
            if default.kind() == "list" {
                stmts.extend(stmt(cx, default, parameter));
            }
        }
    }
    stmts.extend(body.iter().filter_map(|form| stmt(cx, *form, parameter)));
    Some(stmts)
}

fn stmt<'s>(cx: &Cx<'_, 's>, form: Node<'_>, parameter: Option<&str>) -> Option<Stmt<'s>> {
    let Some(head) =
        head_child(form).filter(|head| form.kind() == "list" && head.kind() == "symbol")
    else {
        return Some(Stmt::Other);
    };
    let name = text(cx, head);
    let operands = code_children(form).len() - 1;
    match name {
        "void" if operands == 0 && scope::library(cx, "void") => None,
        "raise"
            if scope::library(cx, "raise")
                && code_child(form, 1).is_some_and(|raised| {
                    raised.kind() == "symbol" && Some(text(cx, raised)) == parameter
                }) =>
        {
            Some(Stmt::Rethrow)
        }
        _ if lookup_head(name).is_none() => Some(Stmt::Call {
            callee: name,
            kind: CallKind::Plain,
        }),
        _ => Some(Stmt::Other),
    }
}

/// `[_ body]` in a `racket/match` form whose other arms all destructure
/// structs declared in this file, so a new struct variant falls into
/// the wildcard instead of a `match: no matching clause` error.
pub(super) fn match_arm(n: Node<'_>, cx: &Cx<'_, '_>) -> Option<WildcardArm> {
    let pattern = head_child(n)?;
    if pattern.kind() != "symbol" || text(cx, pattern) != "_" {
        return None;
    }
    let owner = cx.parent()?;
    if head_name(cx, owner) != Some("match") || !scope::match_forms(cx) {
        return None;
    }
    let structs = scope::struct_names(cx);
    let owner_kids = code_children(owner);
    let mut variants: Vec<&str> = Vec::new();
    let mut enum_like = true;
    for arm in owner_kids.iter().skip(2).filter(|arm| arm.id() != n.id()) {
        let Some(pattern) = head_child(*arm).filter(|_| arm.kind() == "list") else {
            enum_like = false;
            continue;
        };
        if pattern.kind() == "symbol" && text(cx, pattern) == "_" {
            continue;
        }
        let variant = (pattern.kind() == "list")
            .then(|| head_name(cx, pattern))
            .flatten()
            .filter(|variant| structs.contains(variant));
        match variant {
            Some(variant) if !variants.contains(&variant) => variants.push(variant),
            Some(_) => {}
            None => enum_like = false,
        }
    }
    let scrutinee = match owner_kids.get(1).map(Node::kind) {
        Some("symbol") => ScrutineeKind::Ident,
        _ => ScrutineeKind::Other,
    };
    Some(WildcardArm {
        pos: pos_of(n),
        enum_like: enum_like && !variants.is_empty(),
        scrutinee,
        variant_count: narrow(variants.len()),
        has_nullable_ctor: false,
    })
}

/// `[else ...]` of a `cond` whose value is discarded and whose every
/// other clause ends by invoking an escape continuation that a
/// lexically enclosing `let/ec` or `call/ec` lambda binds. Ordinary
/// procedure names never prove an exit.
pub(super) fn redundant_else(n: Node<'_>, cx: &Cx<'_, '_>) -> Option<Pos> {
    if head_name(cx, n)? != "cond" || !scope::library(cx, "cond") || !context::discarded(cx) {
        return None;
    }
    let kids = code_children(n);
    let (alternative, clauses) = kids.get(1..)?.split_last()?;
    let alternative_kids = code_children(*alternative);
    let else_clause = alternative.kind() == "list"
        && alternative_kids.len() > 1
        && alternative_kids[0].kind() == "symbol"
        && text(cx, alternative_kids[0]) == "else";
    if !else_clause || clauses.is_empty() || !clauses.iter().all(|clause| exits(cx, *clause)) {
        return None;
    }
    Some(pos_of(*alternative))
}

fn exits(cx: &Cx<'_, '_>, clause: Node<'_>) -> bool {
    let kids = code_children(clause);
    let (Some(last), true) = (kids.last(), clause.kind() == "list" && kids.len() > 1) else {
        return false;
    };
    let arrow = kids[1].kind() == "symbol" && text(cx, kids[1]) == "=>";
    let escape = head_child(*last).filter(|head| last.kind() == "list" && head.kind() == "symbol");
    !arrow && escape.is_some_and(|escape| escapes_to(cx, text(cx, escape)))
}

/// Walks the lexical scopes around the `cond` innermost first: the name
/// must reach its escape-continuation binder before any other binder.
fn escapes_to(cx: &Cx<'_, '_>, name: &str) -> bool {
    let ancestors: Vec<Node<'_>> = cx.ancestors().collect();
    for (index, scope_node) in ancestors.iter().enumerate() {
        let Some(head) = head_name(cx, *scope_node) else {
            continue;
        };
        let binds = |slot: usize| {
            code_child(*scope_node, slot).is_some_and(|node| binds_name(cx, node, name))
        };
        match head {
            "let/ec" if code_child(*scope_node, 1).is_some_and(|label| text(cx, label) == name) => {
                return scope::library(cx, "let/ec");
            }
            "lambda" | "λ" if binds(1) => {
                let caller = ancestors
                    .get(index + 1)
                    .and_then(|caller| head_name(cx, *caller));
                return matches!(caller, Some("call/ec" | "call-with-escape-continuation"))
                    && caller.is_some_and(|caller| scope::library(cx, caller));
            }
            _ if lookup_head(head) == Some(Head::Define) && binds(1) => return false,
            _ if lookup_head(head) == Some(Head::Let) && (binds(1) || binds(2)) => return false,
            _ => {}
        }
    }
    false
}

/// Whether a formals list, signature, label or binding list binds `name`.
fn binds_name(cx: &Cx<'_, '_>, node: Node<'_>, name: &str) -> bool {
    match node.kind() {
        "symbol" => text(cx, node) == name,
        "list" => code_children(node)
            .into_iter()
            .any(|child| match child.kind() {
                "symbol" => text(cx, child) == name,
                "list" => head_child(child).is_some_and(|first| binds_name(cx, first, name)),
                _ => false,
            }),
        _ => false,
    }
}

/// `(module+ test ...)`, `(module test ...)` and `(module* test ...)`
/// hold rackunit tests run by `raco test`.
pub(super) fn module_region(n: Node<'_>, cx: &Cx<'_, '_>) -> Option<CodeRole> {
    let name = head_name(cx, n)?;
    let test = matches!(name, "module" | "module+" | "module*")
        && code_child(n, 1).is_some_and(|id| id.kind() == "symbol" && text(cx, id) == "test");
    test.then_some(CodeRole::Test)
}
