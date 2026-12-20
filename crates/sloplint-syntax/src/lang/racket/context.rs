//! Executable-position analysis for Racket lists.
//!
//! One grammar kind carries definitions, applications, binding clauses,
//! patterns and quoted data. A list is executable only when every
//! enclosing form evaluates the operand that holds it; binding names,
//! formals, patterns, typed annotations and quoted templates are syntax.

use tree_sitter::Node;

use crate::hooks::{Cx, text};
use crate::spec::Role;

use super::head::{Head, lookup_head};
use super::{code_child, code_children, head_child, head_name, is_comment, lambda_init, scope};

/// Which family a pending escape belongs to: `unquote` escapes only
/// `quasiquote`; `unsyntax` escapes only `quasisyntax`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Escape {
    Quote,
    Syntax,
}

/// Whether this node sits inside datum, walking innermost to outermost.
///
/// A quasi form scans its whole template for escapes of its own family —
/// literal forms of the other family and `quote`/`syntax`/`box`/`graph`
/// wrappers are transparent to that scan — so a `quasiquote` consumes
/// the nearest enclosing `unquote` even through an `unsyntax` list or a
/// `quote`. The node's innermost escape decides its fate: when that
/// escape pairs with a quasi the node's fate becomes the quasi's own
/// context; when an outer escape pairs first the innermost one is trapped
/// inside the escape's body and can never pair, so literals enclosing it
/// decide. A `hash` key is datum; the value after a dotted-pair
/// separator is template content, transparent like a vector; a hash
/// with no matching quasi pairing stays datum.
pub(crate) fn in_non_code(cx: &Cx<'_, '_>) -> bool {
    // Pending escapes, innermost at index 0. A quasi form pairs with the
    // topmost pending escape of its own family; a literal form is
    // transparent while it sits inside a pending escape's body — a quasi
    // still scans through it — and only decides datum at the end of the
    // walk or when the pending escapes become unpairable.
    let mut escapes: Vec<Escape> = Vec::new();
    // Smallest escape-count seen at a literal ancestor. A literal makes the
    // innermost escape datum only when it sits inside the pairing escape's
    // body — i.e. when it enclosed at most `pos` escapes where `pos` is the
    // pairing escape's index. A literal that also wraps the pairing escape
    // lives in the quasi's template and cannot hide the escape's body.
    let mut literal_min_enclosed = usize::MAX;
    for ancestor in cx.ancestors() {
        let head = match ancestor.kind() {
            "sexp_comment" => return true,
            "hash" => {
                if escapes.is_empty() || !hash_value_position(cx, ancestor) {
                    return true;
                }
                literal_min_enclosed = literal_min_enclosed.min(escapes.len());
                continue;
            }
            // A vector literal is data like a quotation: its contents are
            // datum unless an unquote escape pairs them with an enclosing
            // quasiquote, in which case the vector stays transparent.
            "vector" | "structure" | "quote" | "syntax" | "box" | "graph" => {
                if escapes.is_empty() {
                    return true;
                }
                literal_min_enclosed = literal_min_enclosed.min(escapes.len());
                continue;
            }
            "quasiquote" => match escapes.iter().rposition(|e| *e == Escape::Quote) {
                Some(0) => {
                    escapes.clear();
                    literal_min_enclosed = usize::MAX;
                    continue;
                }
                Some(pos) => return literal_min_enclosed <= pos,
                None => return true,
            },
            "quasisyntax" => match escapes.iter().rposition(|e| *e == Escape::Syntax) {
                Some(0) => {
                    escapes.clear();
                    literal_min_enclosed = usize::MAX;
                    continue;
                }
                Some(pos) => return literal_min_enclosed <= pos,
                None => return true,
            },
            "unquote" | "unquote_splicing" => {
                escapes.push(Escape::Quote);
                continue;
            }
            "unsyntax" | "unsyntax_splicing" => {
                escapes.push(Escape::Syntax);
                continue;
            }
            "list" => match head_child(ancestor) {
                Some(head) if head.kind() == "symbol" => text(cx, head),
                _ => continue,
            },
            _ => continue,
        };
        match head {
            "quote" | "quote-syntax" | "syntax" => {
                if escapes.is_empty() {
                    return true;
                }
                literal_min_enclosed = literal_min_enclosed.min(escapes.len());
            }
            "quasiquote" => match escapes.iter().rposition(|e| *e == Escape::Quote) {
                Some(0) => {
                    escapes.clear();
                    literal_min_enclosed = usize::MAX;
                }
                Some(pos) => return literal_min_enclosed <= pos,
                None => return true,
            },
            "quasisyntax" => match escapes.iter().rposition(|e| *e == Escape::Syntax) {
                Some(0) => {
                    escapes.clear();
                    literal_min_enclosed = usize::MAX;
                }
                Some(pos) => return literal_min_enclosed <= pos,
                None => return true,
            },
            "unquote" | "unquote-splicing" => escapes.push(Escape::Quote),
            "unsyntax" | "unsyntax-splicing" => escapes.push(Escape::Syntax),
            _ => {}
        }
    }
    // The innermost escape decides the node's fate. If it never paired,
    // the node is datum only when a literal wraps the escape — otherwise
    // `unquote`/`unsyntax` are ordinary callees whose argument is code.
    !escapes.is_empty() && literal_min_enclosed != usize::MAX
}

pub(super) fn hash_entry_value(entry: Node<'_>) -> Option<Node<'_>> {
    if entry.kind() != "list" {
        return None;
    }
    let parts = code_children(entry);
    let [_, dot, value] = parts.as_slice() else {
        return None;
    };
    if dot.kind() != "dot" {
        return None;
    }
    Some(*value)
}

/// Whether the innermost node sits in a `hash` entry's value part:
/// the value of a `(key . value)` entry.
fn hash_value_position(cx: &Cx<'_, '_>, hash: Node<'_>) -> bool {
    let Some(target) = cx.levels.last().and_then(|level| level.last()).copied() else {
        return false;
    };
    let Some(entries) = code_child(hash, 0).filter(|node| node.kind() == "list") else {
        return false;
    };
    let contains_target = |node: Node<'_>| {
        node.start_byte() <= target.start_byte() && target.end_byte() <= node.end_byte()
    };
    let mut cursor = entries.walk();
    let Some(entry) = entries
        .named_children(&mut cursor)
        .filter(|child| !is_comment(child.kind()))
        .find(|entry| entry.kind() == "list" && contains_target(*entry))
    else {
        return false;
    };
    let Some(value) = hash_entry_value(entry) else {
        return false;
    };
    contains_target(value)
}

/// How an enclosing form treats the operand holding a node.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    Expr,
    Syntax,
    Signature,
    Formals,
    Formal,
    Bindings,
    Binding,
    Clause,
    CaseClause,
    MatchArm,
    LambdaClause,
    Arms,
    Handlers,
    Handler,
    Field,
}

/// Code-child index of the innermost node of a walker level, capped:
/// every positional rule below distinguishes only the first few slots.
fn slot(level: &[Node<'_>]) -> usize {
    level[..level.len().saturating_sub(1)]
        .iter()
        .filter(|node| node.is_named() && !is_comment(node.kind()))
        .take(4)
        .count()
}

/// The code sibling right before the innermost node of a walker level.
fn previous<'t>(level: &[Node<'t>]) -> Option<Node<'t>> {
    level
        .iter()
        .rev()
        .skip(1)
        .find(|node| node.is_named() && !is_comment(node.kind()))
        .copied()
}

fn operand(cx: &Cx<'_, '_>, owner: Node<'_>, slot: usize) -> Place {
    use Place::*;
    let Some(name) = head_name(cx, owner) else {
        return Expr;
    };
    if slot == 0 {
        return Expr;
    }
    let concept = lookup_head(name);
    match (name, slot) {
        (_, 1) if concept == Some(Head::Define) => Signature,
        ("lambda" | "λ", 1) => Formals,
        ("define-syntax" | "define-for-syntax", 1) => Signature,
        ("match*", 1) => Clause,
        ("case-lambda", _) => LambdaClause,
        ("define-values" | "set!-values" | "match-define", 1) => Syntax,
        ("let" | "match-let", 2)
            if code_child(owner, 1).is_some_and(|label| label.kind() == "symbol") =>
        {
            Bindings
        }
        ("let-syntax" | "letrec-syntax", 1) => Syntax,
        ("match-let" | "match-let*", 1) => Bindings,
        (_, 1) if matches!(concept, Some(Head::Let | Head::Loop)) => Bindings,
        ("for/fold" | "for*/fold" | "for/foldr" | "for*/foldr" | "for/lists" | "for*/lists", 2) => {
            Bindings
        }
        ("parameterize" | "parameterize*", 1) => Arms,
        ("with-handlers" | "with-handlers*", 1) => Handlers,
        ("cond", _) => Clause,
        ("case", 2..) | ("syntax-case", 3..) | ("syntax-parse", 2..) => CaseClause,
        ("syntax-case", 2) => Syntax,
        ("match" | "match*", 2..) | ("match-lambda" | "match-lambda*", _) => MatchArm,
        ("new", 2..) | ("init" | "init-field" | "field" | "super-new", _) => Field,
        ("do", 2) => Clause,
        ("class*", 2) | ("ann" | "cast", 2) | ("inst", 2..) => Syntax,
        (
            "require"
            | "provide"
            | "struct"
            | "define-struct"
            | "interface"
            | "interface*"
            | "inherit"
            | "inherit-field"
            | "define-syntax-rule"
            | "syntax-rules"
            | "define-match-expander"
            | ":"
            | "define-type"
            | "require/typed",
            _,
        ) => Syntax,
        _ => Expr,
    }
}

fn step(outer: Place, slot: usize, keyword_before: bool) -> Option<Place> {
    use Place::*;
    Some(match (outer, slot) {
        (Expr, _) => return None,
        (Syntax, _) => Syntax,
        (Signature, 0) => Signature,
        (Signature | Formals, _) => Formal,
        (Bindings, _) if keyword_before => Expr,
        (Bindings, _) => Binding,
        (Formal | Binding | CaseClause | MatchArm | Field, 0) => Syntax,
        (LambdaClause, 0) => Formals,
        (Arms, _) => Clause,
        (Handlers, _) => Handler,
        _ => Expr,
    })
}

/// Place of the innermost node of `levels`: each level either evaluates
/// the child that leads inward or binds, patterns, types or quotes it.
fn place_in(cx: &Cx<'_, '_>, levels: &[Vec<Node<'_>>]) -> Place {
    let typed = scope::typed(cx);
    let mut place = Place::Expr;
    for pair in levels.windows(2) {
        let (Some(&owner), inner) = (pair[0].last(), pair[1].as_slice()) else {
            continue;
        };
        if owner.kind() != "list" {
            place = Place::Expr;
            continue;
        }
        let before = previous(inner);
        if typed && before.is_some_and(|node| node.kind() == "symbol" && text(cx, node) == ":") {
            return Place::Syntax;
        }
        let at = slot(inner);
        let keyword_before = before.is_some_and(|node| node.kind() == "keyword");
        place = step(place, at, keyword_before).unwrap_or_else(|| operand(cx, owner, at));
        if place == Place::Syntax {
            return place;
        }
    }
    place
}

fn place(cx: &Cx<'_, '_>) -> Place {
    place_in(cx, cx.levels)
}

pub(crate) fn comment_in_non_code(cx: &Cx<'_, '_>) -> bool {
    in_non_code(cx)
        || matches!(
            place(cx),
            Place::Syntax | Place::Signature | Place::Formals | Place::Formal
        )
}

pub(super) fn role(cx: &Cx<'_, '_>, n: Node<'_>) -> Role {
    if in_non_code(cx) {
        return Role::None;
    }
    match place(cx) {
        Place::Expr => expression_role(cx, n),
        Place::Binding => Role::Decl,
        Place::MatchArm => Role::MatchArm,
        Place::Handler => Role::Catch,
        _ => Role::None,
    }
}

fn expression_role(cx: &Cx<'_, '_>, n: Node<'_>) -> Role {
    let Some(head) = head_child(n) else {
        return Role::None;
    };
    match head.kind() {
        "symbol" => {}
        "list" => return Role::Call,
        _ => return Role::None,
    }
    let name = text(cx, head);
    match lookup_head(name) {
        Some(Head::Define) => {
            let kids = code_children(n);
            match kids.get(1).map(Node::kind) {
                Some("list") if kids.len() > 2 => Role::Function,
                Some("symbol") if lambda_init(cx, &kids).is_some() => Role::Function,
                Some("symbol") if kids.len() > 2 => Role::Decl,
                _ => Role::None,
            }
        }
        Some(Head::Lambda) => Role::Function,
        Some(Head::Let)
            if name == "let" && code_child(n, 1).is_some_and(|label| label.kind() == "symbol") =>
        {
            Role::Function
        }
        Some(Head::Branch) if name == "if" && alternative_if(cx) => Role::ElseIf,
        Some(Head::Branch) => Role::If,
        Some(Head::Match) => Role::Match,
        Some(Head::Loop) => Role::Loop,
        Some(Head::Import) if name == "require" => Role::Import,
        Some(Head::Module) => Role::Module,
        Some(Head::Write) => Role::Write,
        Some(Head::Values) => Role::Decl,
        Some(Head::New) | None => Role::Call,
        Some(Head::Form) if name == "interface" => Role::TypeDef,
        Some(Head::Form) if name == "class*" => Role::Impl,
        Some(Head::Let | Head::Error | Head::Type | Head::Import | Head::Datum | Head::Form) => {
            Role::None
        }
    }
}

/// An `if` in the alternative slot of an enclosing `if` continues
/// its chain the way `else if` does.
fn alternative_if(cx: &Cx<'_, '_>) -> bool {
    cx.parent()
        .is_some_and(|owner| head_name(cx, owner) == Some("if"))
        && cx.levels.last().is_some_and(|level| slot(level) == 3)
}

fn innermost_place_is(cx: &Cx<'_, '_>, wanted: Place) -> bool {
    !in_non_code(cx) && place(cx) == wanted
}

pub(super) fn is_binding(cx: &Cx<'_, '_>) -> bool {
    innermost_place_is(cx, Place::Binding)
}

pub(super) fn is_handler(cx: &Cx<'_, '_>) -> bool {
    innermost_place_is(cx, Place::Handler)
}

/// First body form of a sequencing form, after its name, formals,
/// bindings and typed result annotation.
pub(super) fn body_start(cx: &Cx<'_, '_>, owner: Node<'_>) -> Option<usize> {
    let name = head_name(cx, owner)?;
    let kids = code_children(owner);
    let start = match lookup_head(name) {
        Some(Head::Define) if kids.get(1)?.kind() == "list" => {
            if name == "define/contract" {
                3
            } else {
                2
            }
        }
        Some(Head::Lambda) => 2,
        Some(Head::Let) if name == "let" && kids.get(1)?.kind() == "symbol" => 3,
        Some(Head::Let) => 2,
        Some(Head::Branch) if matches!(name, "when" | "unless") => 2,
        _ => match name {
            "begin" => 1,
            "let/ec" | "let/cc" | "parameterize" | "parameterize*" => 2,
            _ => return None,
        },
    };
    let annotated = scope::typed(cx)
        && kids
            .get(start)
            .is_some_and(|node| node.kind() == "symbol" && text(cx, *node) == ":");
    Some(if annotated { start + 2 } else { start })
}

pub(crate) fn comment_body_start(cx: &Cx<'_, '_>, owner: Node<'_>) -> Option<usize> {
    let first = body_start(cx, owner)?;
    Some(code_child(owner, first - 1)?.end_byte())
}

/// The innermost node is a body form whose value the sequence discards.
pub(super) fn discarded(cx: &Cx<'_, '_>) -> bool {
    let (Some(owner), Some(level)) = (cx.parent(), cx.levels.last()) else {
        return false;
    };
    let index = level
        .iter()
        .filter(|node| node.is_named() && !is_comment(node.kind()))
        .count()
        .saturating_sub(1);
    body_start(cx, owner).is_some_and(|start| index >= start)
        && index + 1 < code_children(owner).len()
}

/// The innermost application is the initializer of a variable binding.
pub(super) fn initializes_binding(cx: &Cx<'_, '_>) -> bool {
    let Some(owner) = cx.parent() else {
        return false;
    };
    let last = code_children(owner).last().copied();
    let Some(level) = cx.levels.last() else {
        return false;
    };
    let node_is_last = level.last().copied() == last;
    if !node_is_last {
        return false;
    }
    match head_name(cx, owner).and_then(lookup_head) {
        Some(Head::Define) => code_child(owner, 1).is_some_and(|name| name.kind() == "symbol"),
        Some(Head::Values) => true,
        _ => {
            !in_non_code(cx)
                && place_in(cx, &cx.levels[..cx.levels.len().saturating_sub(1)]) == Place::Binding
        }
    }
}
