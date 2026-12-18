//! File-wide Racket binding facts: the module language, required
//! collections, file-local struct types, and every name the file binds.
//!
//! A library identity such as `sleep` or `check-true` is trusted only
//! under a Racket module language that provides it and only when the
//! file never binds the same name itself; one competing binding anywhere
//! vetoes the identity for the whole file.

use tree_sitter::Node;

use crate::hooks::{Cx, FileSetKind, text};

use super::head::{Head, lookup_head};
use super::{code_child, code_children, head_child, head_name};

const DATUM_KINDS: &[&str] = &[
    "quote",
    "quasiquote",
    "syntax",
    "quasisyntax",
    "vector",
    "hash",
    "box",
    "structure",
    "graph",
];

const FULL_LANGS: &[&str] = &[
    "racket",
    "typed/racket",
    "typed/racket/shallow",
    "typed/racket/optional",
    "typed/racket/deep",
];

const BASE_LANGS: &[&str] = &[
    "racket/base",
    "typed/racket/base",
    "typed/racket/base/shallow",
    "typed/racket/base/optional",
    "typed/racket/base/deep",
];

fn lang_name<'s>(cx: &Cx<'_, 's>) -> Option<&'s str> {
    let first = head_child(cx.root()?)?;
    if first.kind() != "extension" {
        return None;
    }
    let mut cursor = first.walk();
    let name = first
        .named_children(&mut cursor)
        .find(|child| child.kind() == "lang_name")?;
    Some(text(cx, name))
}

pub(super) fn typed(cx: &Cx<'_, '_>) -> bool {
    lang_name(cx).is_some_and(|lang| lang == "typed/racket" || lang.starts_with("typed/racket/"))
}

fn full_racket(cx: &Cx<'_, '_>) -> bool {
    lang_name(cx).is_some_and(|lang| FULL_LANGS.contains(&lang))
}

fn racket_lang(cx: &Cx<'_, '_>) -> bool {
    lang_name(cx).is_some_and(|lang| FULL_LANGS.contains(&lang) || BASE_LANGS.contains(&lang))
}

/// A `racket/base` binding the file can only mean by that name.
pub(super) fn library(cx: &Cx<'_, '_>, name: &str) -> bool {
    racket_lang(cx) && !bound(cx, name)
}

pub(super) fn bound(cx: &Cx<'_, '_>, name: &str) -> bool {
    cx.file_names(FileSetKind::Scope, || {
        collect(cx, |cx, list, name, out| binders(cx, list, name, out))
    })
    .binary_search(&name)
    .is_ok()
}

fn requires<'c, 's>(cx: &'c Cx<'_, 's>) -> &'c [&'s str] {
    cx.file_names(FileSetKind::Module, || {
        collect(cx, |cx, list, name, out| {
            if name == "require" {
                required_symbols(cx, list, out);
            }
        })
    })
}

pub(super) fn required_name(cx: &Cx<'_, '_>, name: &str) -> bool {
    requires(cx).contains(&name)
}

pub(super) fn class_library(cx: &Cx<'_, '_>) -> bool {
    full_racket(cx) || requires(cx).contains(&"racket/class")
}

pub(super) fn rackunit(cx: &Cx<'_, '_>) -> bool {
    requires(cx).iter().any(|module| {
        matches!(*module, "rackunit" | "typed/rackunit") || module.starts_with("rackunit/")
    })
}

pub(super) fn class_new(cx: &Cx<'_, '_>) -> bool {
    (full_racket(cx) || requires(cx).contains(&"racket/class")) && !bound(cx, "new")
}

pub(super) fn match_forms(cx: &Cx<'_, '_>) -> bool {
    (full_racket(cx) || requires(cx).contains(&"racket/match")) && !bound(cx, "match")
}

pub(super) fn struct_names<'c, 's>(cx: &'c Cx<'_, 's>) -> &'c [&'s str] {
    cx.file_names(FileSetKind::Type, || {
        collect(cx, |cx, list, name, out| {
            if lookup_head(name) == Some(Head::Type) {
                push_type_name(cx, list, out);
            }
        })
    })
}

/// Visits every code list outside quoted data, sorted and deduplicated.
fn collect<'s>(
    cx: &Cx<'_, 's>,
    mut visit: impl FnMut(&Cx<'_, 's>, Node<'_>, &'s str, &mut Vec<&'s str>),
) -> Vec<&'s str> {
    let mut out = Vec::new();
    let Some(root) = cx.root() else {
        return out;
    };
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        if DATUM_KINDS.contains(&node.kind()) {
            continue;
        }
        if node.kind() == "list" {
            match head_name(cx, node) {
                Some(name) if lookup_head(name) == Some(Head::Datum) => continue,
                Some(name) => visit(cx, node, name, &mut out),
                None => {}
            }
        }
        stack.extend(code_children(node));
    }
    out.sort_unstable();
    out.dedup();
    out
}

fn push_symbol<'s>(cx: &Cx<'_, 's>, node: Option<Node<'_>>, out: &mut Vec<&'s str>) {
    if let Some(node) = node.filter(|node| node.kind() == "symbol") {
        out.push(text(cx, node));
    }
}

fn push_symbols<'s>(cx: &Cx<'_, 's>, node: Option<Node<'_>>, out: &mut Vec<&'s str>) {
    match node {
        Some(list) if list.kind() == "list" => {
            for child in code_children(list) {
                push_symbol(cx, Some(child), out);
            }
        }
        other => push_symbol(cx, other, out),
    }
}

fn push_type_name<'s>(cx: &Cx<'_, 's>, list: Node<'_>, out: &mut Vec<&'s str>) {
    match code_child(list, 1) {
        Some(named) if named.kind() == "list" => push_symbol(cx, head_child(named), out),
        other => push_symbol(cx, other, out),
    }
}

/// Formal names of a lambda list or define signature tail: plain and
/// rest symbols plus the name of each `[name default]` clause.
fn push_formals<'s>(cx: &Cx<'_, 's>, formals: &[Node<'_>], out: &mut Vec<&'s str>) {
    for formal in formals {
        match formal.kind() {
            "symbol" => out.push(text(cx, *formal)),
            "list" => push_symbol(cx, head_child(*formal), out),
            _ => {}
        }
    }
}

/// Pushes the formals of every curried layer and returns the defined name.
fn signature_name<'s>(
    cx: &Cx<'_, 's>,
    signature: Node<'_>,
    out: &mut Vec<&'s str>,
) -> Option<&'s str> {
    let mut current = signature;
    loop {
        let kids = code_children(current);
        let (head, formals) = kids.split_first()?;
        push_formals(cx, formals, out);
        match head.kind() {
            "symbol" => return Some(text(cx, *head)),
            "list" => current = *head,
            _ => return None,
        }
    }
}

fn push_defined<'s>(cx: &Cx<'_, 's>, list: Node<'_>, head: Head, out: &mut Vec<&'s str>) {
    match (head, code_child(list, 1)) {
        (Head::Define, Some(signature)) if signature.kind() == "list" => {
            let mut current = head_child(signature);
            while let Some(layer) = current.filter(|node| node.kind() == "list") {
                current = head_child(layer);
            }
            push_symbol(cx, current, out);
        }
        (Head::Define, defined) => push_symbol(cx, defined, out),
        (Head::Values, defined) => push_symbols(cx, defined, out),
        _ => {}
    }
}

/// Whether `owner` binds `name` for the forms it encloses: its own
/// formals, labels or clauses, or an internal definition among its body
/// forms. A definition's own name belongs to the enclosing scope.
pub(super) fn binds_in(cx: &Cx<'_, '_>, owner: Node<'_>, name: &str) -> bool {
    let head = head_name(cx, owner);
    if let Some(kind @ ("match-let" | "match-let*" | "let" | "let*" | "let-values" | "let*-values")) =
        head
        && let Some(first) = code_child(owner, 1)
        && let Some(clauses) = match_clauses(owner, first)
        && let Some(site) = cx.levels.last().and_then(|level| level.last())
        && clauses.byte_range().contains(&site.start_byte())
    {
        if kind == "match-let" {
            return first.kind() == "symbol" && text(cx, first) == name;
        }
        if matches!(kind, "let" | "let-values") {
            return false;
        }
        let mut earlier = Vec::new();
        for clause in code_children(clauses) {
            if clause.end_byte() > site.start_byte() {
                break;
            }
            if kind == "match-let*" {
                push_pattern(cx, head_child(clause), &mut earlier);
            } else {
                push_symbols(cx, head_child(clause), &mut earlier);
            }
        }
        return earlier.contains(&name);
    }
    cx.literal_targets(
        owner.id(),
        || local_names(cx, owner, head),
        |names| {
            names
                .binary_search_by(|item| item.as_str().cmp(name))
                .is_ok()
        },
    )
}

fn local_names<'s>(cx: &Cx<'_, 's>, owner: Node<'_>, head: Option<&'s str>) -> Vec<String> {
    let mut names = Vec::new();
    if let Some(parent) = cx.parent_of(owner)
        && let Some(matcher) = head_name(cx, parent)
        && match matcher {
            "match" | "match*" => code_child(parent, 1) != Some(owner),
            "match-lambda" | "match-lambda*" => true,
            _ => false,
        }
    {
        push_arm_pattern(cx, owner, matcher, &mut names);
    } else {
        let Some(head) = head else {
            return Vec::new();
        };
        match lookup_head(head) {
            Some(Head::Define) => {
                if let Some(signature) = code_child(owner, 1).filter(|node| node.kind() == "list") {
                    signature_name(cx, signature, &mut names);
                }
            }
            Some(Head::Values | Head::Type) => {}
            _ if matches!(
                head,
                "match" | "match*" | "match-lambda" | "match-lambda*" | "match-define"
            ) => {}
            _ => binders(cx, owner, head, &mut names),
        }
    }
    let mut cursor = owner.walk();
    for child in owner
        .named_children(&mut cursor)
        .filter(|child| child.kind() == "list")
    {
        let Some(inner) = head_name(cx, child) else {
            continue;
        };
        if inner == "match-define" {
            push_pattern(cx, code_child(child, 1), &mut names);
        } else if let Some(concept @ (Head::Define | Head::Values)) = lookup_head(inner) {
            push_defined(cx, child, concept, &mut names);
        }
    }
    names.sort_unstable();
    names.dedup();
    names.into_iter().map(str::to_owned).collect()
}

fn match_clauses<'t>(owner: Node<'t>, first: Node<'t>) -> Option<Node<'t>> {
    match first.kind() {
        "symbol" => code_child(owner, 2),
        "list" => Some(first),
        _ => None,
    }
}

fn push_arm_pattern<'s>(cx: &Cx<'_, 's>, arm: Node<'_>, matcher: &str, out: &mut Vec<&'s str>) {
    let Some(pattern) = head_child(arm) else {
        return;
    };
    if matcher == "match*" {
        for item in code_children(pattern) {
            push_pattern(cx, Some(item), out);
        }
    } else {
        push_pattern(cx, Some(pattern), out);
    }
}

fn push_unquotes<'t>(cx: &Cx<'_, '_>, template: Node<'t>, patterns: &mut Vec<Node<'t>>) {
    let mut pending = code_children(template);
    while let Some(node) = pending.pop() {
        if matches!(node.kind(), "unquote" | "unquote_splicing") {
            patterns.extend(head_child(node));
        } else if matches!(head_name(cx, node), Some("unquote" | "unquote-splicing")) {
            patterns.extend(code_child(node, 1));
        } else {
            pending.extend(code_children(node));
        }
    }
}

/// Follow only binding positions, not constructors, expressions, or literal data.
fn push_pattern<'s>(cx: &Cx<'_, 's>, root: Option<Node<'_>>, out: &mut Vec<&'s str>) {
    let Some(root) = root else {
        return;
    };
    let mut pending = vec![root];
    while let Some(pattern) = pending.pop() {
        if pattern.kind() == "symbol" {
            let name = text(cx, pattern);
            let repetition = name
                .strip_prefix("..")
                .or_else(|| name.strip_prefix("__"))
                .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
            if !matches!(name, "_" | "..." | "___") && !repetition {
                out.push(name);
            }
            continue;
        }
        if pattern.kind() == "quasiquote" {
            push_unquotes(cx, pattern, &mut pending);
            continue;
        }
        let Some(head) = head_name(cx, pattern) else {
            continue;
        };
        let kids = code_children(pattern);
        let args = &kids[1..];
        match head {
            "var" => push_symbol(cx, args.first().copied(), out),
            "?" | "app" | "regexp" | "pregexp" => pending.extend(args.iter().skip(1)),
            "quasiquote" => push_unquotes(cx, pattern, &mut pending),
            "struct" => {
                if let Some(fields) = args.get(1) {
                    pending.extend(code_children(*fields));
                }
            }
            "struct*" => {
                if let Some(fields) = args.get(1) {
                    pending.extend(
                        code_children(*fields)
                            .into_iter()
                            .filter_map(|field| code_child(field, 1)),
                    );
                }
            }
            "hash" => pending.extend(args.iter().skip(1).step_by(2)),
            "hash*" => {
                let pairs = match args {
                    [pairs @ .., key, rest]
                        if key.kind() == "keyword" && text(cx, *key) == "#:rest" =>
                    {
                        pending.push(*rest);
                        pairs
                    }
                    _ => args,
                };
                pending.extend(pairs.iter().filter_map(|pair| code_child(*pair, 1)));
            }
            "hash-table" => pending.extend(args.iter().flat_map(|pair| code_children(*pair))),
            "list" | "list*" | "list-rest" | "list-no-order" | "mlist" | "cons" | "mcons"
            | "vector" | "box" | "and" | "or" => pending.extend_from_slice(args),
            "quote" | "not" | "==" => {}
            _ if struct_names(cx).contains(&head) => pending.extend_from_slice(args),
            _ => {}
        }
    }
}

fn push_clause_names<'s>(cx: &Cx<'_, 's>, clauses: Option<Node<'_>>, out: &mut Vec<&'s str>) {
    let Some(clauses) = clauses.filter(|node| node.kind() == "list") else {
        return;
    };
    for clause in code_children(clauses) {
        if clause.kind() == "list" {
            push_symbols(cx, head_child(clause), out);
        }
    }
}

fn binders<'s>(cx: &Cx<'_, 's>, list: Node<'_>, name: &'s str, out: &mut Vec<&'s str>) {
    let kids = code_children(list);
    match lookup_head(name) {
        Some(Head::Define) => {
            if let Some(signature) = kids.get(1).filter(|node| node.kind() == "list")
                && let Some(defined) = signature_name(cx, *signature, out)
            {
                out.push(defined);
            } else {
                push_symbol(cx, kids.get(1).copied(), out);
            }
        }
        Some(Head::Values) => push_symbols(cx, kids.get(1).copied(), out),
        Some(Head::Lambda) => match kids.get(1) {
            Some(formals) if formals.kind() == "list" => {
                push_formals(cx, &code_children(*formals), out);
            }
            other => push_symbol(cx, other.copied(), out),
        },
        Some(Head::Let) => {
            let named = kids.get(1).is_some_and(|label| label.kind() == "symbol");
            if named {
                push_symbol(cx, kids.get(1).copied(), out);
            }
            push_clause_names(cx, kids.get(if named { 2 } else { 1 }).copied(), out);
        }
        Some(Head::Loop) => {
            push_clause_names(cx, kids.get(1).copied(), out);
            push_clause_names(cx, kids.get(2).copied(), out);
        }
        Some(Head::Type) => push_type_name(cx, list, out),
        _ => match name {
            "let-syntax" | "letrec-syntax" => push_clause_names(cx, kids.get(1).copied(), out),
            "match-let" | "match-let*" => {
                let Some(&first) = kids.get(1) else {
                    return;
                };
                push_symbol(cx, Some(first), out);
                if let Some(clauses) = match_clauses(list, first) {
                    for clause in code_children(clauses) {
                        push_pattern(cx, head_child(clause), out);
                    }
                }
            }
            "match-define" => push_pattern(cx, kids.get(1).copied(), out),
            "match" | "match*" | "match-lambda" | "match-lambda*" => {
                let first = if matches!(name, "match" | "match*") {
                    2
                } else {
                    1
                };
                for arm in kids.iter().skip(first) {
                    push_arm_pattern(cx, *arm, name, out);
                }
            }
            "define-syntax" | "define-syntax-rule" | "define-for-syntax" => {
                push_type_name(cx, list, out);
            }
            "case-lambda" => {
                for clause in kids.iter().skip(1) {
                    if let Some(formals) = head_child(*clause) {
                        push_symbols(cx, Some(formals), out);
                    }
                }
            }
            "only-in" | "rename-in" => {
                for spec in kids.iter().skip(2) {
                    match spec.kind() {
                        "list" => push_symbol(cx, code_child(*spec, 1), out),
                        _ => push_symbol(cx, Some(*spec), out),
                    }
                }
            }
            _ => {}
        },
    }
}

fn required_symbols<'s>(cx: &Cx<'_, 's>, list: Node<'_>, out: &mut Vec<&'s str>) {
    let mut stack = code_children(list);
    stack.remove(0);
    while let Some(spec) = stack.pop() {
        match spec.kind() {
            "symbol" => out.push(text(cx, spec)),
            "list" => stack.extend(code_children(spec)),
            _ => {}
        }
    }
}
