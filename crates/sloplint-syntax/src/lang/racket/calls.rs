//! Racket applications: call heads and argument shapes, rackunit
//! checks, wall-clock sleeps, runtime-named lookups, environment reads,
//! binding writes and class field copies.

use sloplint_core::facts::{
    AmbientKind, Arg, ArgShape, AssertShape, Assertion, CallKind, FieldCopy, FunctionReference, Pos,
};
use sloplint_core::text::longest_static_chunk;
use tree_sitter::Node;

use crate::hooks::{CallHead, Cx, narrow, pos_of, strip_quotes, text};

use super::head::{Head, lookup_head};
use super::{
    code_child, code_children, context, head_child, head_name, is_module_level, module_level_list,
    scope, signature_list,
};

pub(super) fn call_head<'s>(n: Node<'_>, cx: &Cx<'_, 's>) -> Option<CallHead<'s>> {
    let kids = code_children(n);
    let (head, operands) = kids.split_first()?;
    let callee = text(cx, *head);
    let simple = head.kind() == "symbol";
    let format_at = if simple {
        format_operand(callee, operands.len())
    } else {
        None
    };
    Some(CallHead {
        callee,
        kind: CallKind::Plain,
        callee_root: simple.then_some(callee),
        is_simple_path: simple,
        initializes_binding: context::initializes_binding(cx),
        args: args_of(cx, operands, format_at),
    })
}

/// Value uses one declaration evaluates: a binding clause's initializer,
/// `(define alias target)` and `(define-values (alias) target)`. Quoted
/// datum is not a use; only an escape of the matching template family
/// (`unquote` for `quasiquote`, `unsyntax` for `quasisyntax`) at the
/// matching depth is, and a hash key never is.
pub(crate) fn decl_references<'s>(n: Node<'_>, cx: &Cx<'_, 's>) -> Vec<FunctionReference<'s>> {
    let mut references = Vec::new();
    if n.kind() != "list" {
        return references;
    }
    let init = if context::is_binding(cx) {
        code_child(n, 1)
    } else {
        match head_name(cx, n).and_then(lookup_head) {
            Some(Head::Define) if code_child(n, 1).is_some_and(|name| name.kind() == "symbol") => {
                code_children(n).last().copied()
            }
            Some(Head::Values) => code_child(n, 2),
            _ => None,
        }
    };
    let Some(init) = init else {
        return references;
    };
    let mut symbols = Vec::new();
    collect_value_symbols(cx, init, &mut symbols);
    references.extend(
        symbols
            .into_iter()
            .map(|(symbol, declaration)| FunctionReference {
                name: text(cx, symbol),
                pos: pos_of(symbol),
                declaration,
            }),
    );
    references
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TemplateFamily {
    Quote,
    Syntax,
}

fn quasi_family(cx: &Cx<'_, '_>, node: Node<'_>) -> Option<TemplateFamily> {
    match node.kind() {
        "quasiquote" => Some(TemplateFamily::Quote),
        "quasisyntax" => Some(TemplateFamily::Syntax),
        _ => match head_name(cx, node) {
            Some("quasiquote") => Some(TemplateFamily::Quote),
            Some("quasisyntax") => Some(TemplateFamily::Syntax),
            _ => None,
        },
    }
}

fn unquote_family(cx: &Cx<'_, '_>, node: Node<'_>) -> Option<TemplateFamily> {
    match node.kind() {
        "unquote" | "unquote_splicing" => Some(TemplateFamily::Quote),
        "unsyntax" | "unsyntax_splicing" => Some(TemplateFamily::Syntax),
        _ => match head_name(cx, node) {
            Some("unquote" | "unquote-splicing") => Some(TemplateFamily::Quote),
            Some("unsyntax" | "unsyntax-splicing") => Some(TemplateFamily::Syntax),
            _ => None,
        },
    }
}

fn collect_value_symbols<'t>(
    cx: &Cx<'t, '_>,
    init: Node<'t>,
    out: &mut Vec<(Node<'t>, Option<Pos>)>,
) {
    collect_value(cx, init, &[], out);
}

fn collect_value<'t>(
    cx: &Cx<'t, '_>,
    node: Node<'t>,
    scopes: &[Node<'t>],
    out: &mut Vec<(Node<'t>, Option<Pos>)>,
) {
    if node.kind() == "symbol" {
        let name = text(cx, node);
        out.push((node, value_declaration(cx, name, node, scopes)));
    } else if let Some(family) = quasi_family(cx, node) {
        TemplateWalk {
            cx,
            family,
            scopes,
            out,
        }
        .unquoted(node, 1);
    } else if let Some(body) = let_body(cx, node) {
        let mut inner_scopes = scopes.to_vec();
        inner_scopes.push(node);
        collect_value(cx, body, &inner_scopes, out);
    }
}

fn let_body<'t>(cx: &Cx<'t, '_>, node: Node<'t>) -> Option<Node<'t>> {
    if node.kind() != "list"
        || !matches!(head_name(cx, node).and_then(lookup_head), Some(Head::Let))
    {
        return None;
    }
    let start = context::body_start(cx, node)?;
    let kids = code_children(node);
    if kids.len() <= start {
        return None;
    }
    kids.last().copied()
}

fn value_declaration(
    cx: &Cx<'_, '_>,
    name: &str,
    symbol: Node<'_>,
    scopes: &[Node<'_>],
) -> Option<Pos> {
    for owner in scopes.iter().rev() {
        if let_binds(cx, *owner, name) {
            return Some(defined_pos(cx, *owner, name).unwrap_or_else(|| pos_of(symbol)));
        }
    }
    local_declaration(cx, name, symbol)
}

fn let_binds(cx: &Cx<'_, '_>, owner: Node<'_>, name: &str) -> bool {
    if defined_pos(cx, owner, name).is_some() {
        return true;
    }
    let Some(head) = head_name(cx, owner) else {
        return false;
    };
    let label = code_child(owner, 1).filter(|node| node.kind() == "symbol");
    if head == "let" && label.is_some_and(|label| text(cx, label) == name) {
        return true;
    }
    let clauses_at = if head == "let" && label.is_some() {
        2
    } else {
        1
    };
    let Some(clauses) = code_child(owner, clauses_at).filter(|node| node.kind() == "list") else {
        return false;
    };
    let values = head.ends_with("-values");
    for clause in code_children(clauses) {
        let Some(first) = code_child(clause, 0) else {
            continue;
        };
        let binds = if values {
            first.kind() == "list"
                && code_children(first)
                    .iter()
                    .any(|binder| binder.kind() == "symbol" && text(cx, *binder) == name)
        } else {
            first.kind() == "symbol" && text(cx, first) == name
        };
        if binds {
            return true;
        }
    }
    false
}

struct TemplateWalk<'t, 's, 'a> {
    cx: &'a Cx<'t, 's>,
    family: TemplateFamily,
    scopes: &'a [Node<'t>],
    out: &'a mut Vec<(Node<'t>, Option<Pos>)>,
}

impl<'t, 's, 'a> TemplateWalk<'t, 's, 'a> {
    fn unquoted(&mut self, template: Node<'t>, depth: u32) {
        for child in code_children(template) {
            self.template_child(child, depth);
        }
    }

    fn template_child(&mut self, child: Node<'t>, depth: u32) {
        if child.kind() == "hash" {
            self.hash_template(child, depth);
            return;
        }
        if let Some(escape) = unquote_family(self.cx, child) {
            match (escape == self.family, depth) {
                (true, 1) => {
                    if let Some(operand) = escape_operand(child) {
                        collect_value(self.cx, operand, self.scopes, self.out);
                    }
                }
                (true, _) => self.unquoted(child, depth.saturating_sub(1)),
                (false, _) => self.unquoted(child, depth),
            }
            return;
        }
        if let Some(quasi) = quasi_family(self.cx, child) {
            let inner = if quasi == self.family {
                depth + 1
            } else {
                depth
            };
            self.unquoted(child, inner);
            return;
        }
        self.unquoted(child, depth);
    }

    fn hash_template(&mut self, hash: Node<'t>, depth: u32) {
        let Some(entries) = code_child(hash, 0).filter(|node| node.kind() == "list") else {
            return;
        };
        for entry in code_children(entries) {
            if let Some(value) = context::hash_entry_value(entry) {
                self.template_child(value, depth);
            }
        }
    }
}

fn escape_operand<'t>(child: Node<'t>) -> Option<Node<'t>> {
    match child.kind() {
        "unquote" | "unquote_splicing" | "unsyntax" | "unsyntax_splicing" => head_child(child),
        _ => code_child(child, 1),
    }
}

/// Operand index of a format string whose `~a`-style directives are
/// value holes. A single-operand `log-*` form logs its string verbatim.
fn format_operand(callee: &str, operands: usize) -> Option<usize> {
    match callee {
        "printf" | "eprintf" | "format" => Some(0),
        "fprintf" => Some(1),
        "log-fatal" | "log-error" | "log-warning" | "log-info" | "log-debug" if operands > 1 => {
            Some(0)
        }
        _ => None,
    }
}

fn args_of<'s>(cx: &Cx<'_, 's>, operands: &[Node<'_>], format_at: Option<usize>) -> Vec<Arg<'s>> {
    let mut args = Vec::with_capacity(operands.len());
    let mut named = false;
    for (index, &operand) in operands.iter().enumerate() {
        if operand.kind() == "keyword" {
            named = true;
            continue;
        }
        let shape = if named && operand.kind() == "symbol" {
            ArgShape::NamedIdent(text(cx, operand))
        } else {
            shape_of(cx, operand, format_at == Some(index))
        };
        named = false;
        args.push(Arg {
            shape,
            start_line: pos_of(operand).line,
            end_line: narrow(operand.end_position().row) + 1,
        });
    }
    args
}

fn quoted_collection(n: Node<'_>) -> bool {
    code_children(n)
        .last()
        .is_some_and(|datum| matches!(datum.kind(), "list" | "vector" | "hash" | "structure"))
}

fn shape_of<'s>(cx: &Cx<'_, 's>, n: Node<'_>, format: bool) -> ArgShape<'s> {
    match n.kind() {
        "string" => ArgShape::Str {
            longest_static: static_run(strip_quotes(text(cx, n)), format),
        },
        "symbol" => ArgShape::Ident(text(cx, n)),
        "vector" | "hash" | "structure" => ArgShape::Collection,
        "quote" | "quasiquote" if quoted_collection(n) => ArgShape::Collection,
        "list" => match head_name(cx, n) {
            Some("quote" | "quasiquote") if quoted_collection(n) => ArgShape::Collection,
            Some("lambda" | "λ" | "case-lambda") => ArgShape::CodeBody,
            Some("string-append") => concat_shape(cx, n),
            _ => ArgShape::Other,
        },
        _ => ArgShape::Other,
    }
}

fn concat_shape<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> ArgShape<'s> {
    let literals: Vec<u32> = code_children(n)
        .into_iter()
        .filter(|part| part.kind() == "string")
        .map(|part| static_run(strip_quotes(text(cx, part)), false))
        .collect();
    match literals.iter().max() {
        Some(&longest_static) => ArgShape::Concat { longest_static },
        None => ArgShape::Other,
    }
}

/// Longest searchable run of a string body. In a format string each
/// value directive (`~a`, `~s`, `~v`, `~e`, `~c`, `~b`, `~o`, `~x`,
/// `~.`) is a hole; `~n`, `~%` and `~~` print fixed text.
fn static_run(body: &str, format: bool) -> u32 {
    if !format {
        return longest_static_chunk(&[body]);
    }
    let bytes = body.as_bytes();
    let mut segments = Vec::new();
    let (mut start, mut at) = (0, 0);
    while at < bytes.len() {
        match bytes[at] {
            b'\\' => at += 2,
            b'~' if bytes.get(at + 1).is_some_and(|next| {
                matches!(
                    next.to_ascii_lowercase(),
                    b'a' | b's' | b'v' | b'e' | b'c' | b'b' | b'o' | b'x' | b'.'
                )
            }) =>
            {
                segments.push(&body[start..at]);
                at += 2;
                start = at;
            }
            _ => at += 1,
        }
    }
    segments.push(body.get(start..).unwrap_or(""));
    longest_static_chunk(&segments)
}

/// `(sleep secs)` from `racket/base`. No operand and literal
/// nonpositive seconds never block: zero yields and negatives raise.
pub(super) fn blocking_sleep(n: Node<'_>, cx: &Cx<'_, '_>) -> Option<Pos> {
    if head_name(cx, n)? != "sleep" || !scope::library(cx, "sleep") {
        return None;
    }
    match code_children(n).as_slice() {
        [_, secs] if !nonpositive_literal(cx, *secs) => Some(pos_of(n)),
        _ => None,
    }
}

fn nonpositive_literal(cx: &Cx<'_, '_>, n: Node<'_>) -> bool {
    n.kind() == "number" && text(cx, n).parse::<f64>().is_ok_and(|secs| secs <= 0.0)
}

/// rackunit checks with their required operand count; one extra
/// operand is the failure message every listed check accepts.
pub(super) fn assertion(n: Node<'_>, cx: &Cx<'_, '_>) -> Option<Assertion> {
    let name = head_name(cx, n)?;
    let (arity, comparison) = match name {
        "check-true" | "check-false" | "check-not-false" | "check-not-exn" => (1, false),
        "check-equal?" | "check-not-equal?" | "check-eq?" | "check-not-eq?" | "check-eqv?"
        | "check-not-eqv?" => (2, true),
        "check-pred" | "check-exn" => (2, false),
        "check-=" | "check-within" | "check" => (3, false),
        _ => return None,
    };
    if !scope::rackunit(cx) || scope::bound(cx, name) {
        return None;
    }
    let kids = code_children(n);
    let operands = kids.get(1..)?;
    if operands.len() < arity || operands.len() > arity + 1 {
        return None;
    }
    let bare = matches!(name, "check-true" | "check-false" | "check-not-false")
        && operands[0].kind() == "symbol";
    let shape = if comparison {
        AssertShape::TopEqNe
    } else if bare {
        AssertShape::BareName
    } else {
        AssertShape::Other
    };
    Some(Assertion {
        pos: pos_of(n),
        has_message: operands.len() > arity,
        comparison,
        shape,
        in_typecheck: false,
        value_is_bool_literal: false,
    })
}

/// A binding resolved from a runtime value: `dynamic-require` of a
/// computed export, `eval` of a computed form, and
/// `namespace-variable-value` of a computed symbol.
pub(super) fn dynamic(n: Node<'_>, cx: &Cx<'_, '_>) -> Option<&'static str> {
    let name = head_name(cx, n)?;
    let (what, index) = match name {
        "dynamic-require" => ("dynamic-require with computed name", 2),
        "eval" => ("eval", 1),
        "namespace-variable-value" => ("namespace-variable-value with computed name", 1),
        _ => return None,
    };
    if !scope::library(cx, name) {
        return None;
    }
    let operand = code_child(n, index)?;
    (!literal_name(cx, operand)).then_some(what)
}

fn literal_name(cx: &Cx<'_, '_>, n: Node<'_>) -> bool {
    match n.kind() {
        "quote" | "boolean" | "string" | "number" | "keyword" => true,
        "list" => matches!(head_name(cx, n), Some("quote" | "void")),
        _ => false,
    }
}

pub(super) fn ambient<'s>(
    n: Node<'_>,
    cx: &Cx<'_, 's>,
    in_function: bool,
    out: &mut Vec<(AmbientKind, &'s str, Pos)>,
) {
    let Some(name) = head_name(cx, n) else {
        return;
    };
    match lookup_head(name) {
        Some(Head::Define | Head::Values) if !in_function && is_module_level(cx) => {
            let mut names = Vec::new();
            decl_names(n, cx, &mut names);
            out.extend(
                names
                    .into_iter()
                    .map(|(bound, pos)| (AmbientKind::GlobalMutable, bound, pos)),
            );
        }
        Some(Head::Write) if in_function => {
            let mut roots = Vec::new();
            write_roots(n, cx, &mut roots);
            out.extend(
                roots
                    .into_iter()
                    .filter(|(bound, _)| !locally_bound(cx, bound))
                    .map(|(bound, pos)| (AmbientKind::GlobalWrite, bound, pos)),
            );
        }
        None if matches!(name, "getenv" | "environment-variables-ref")
            && scope::library(cx, name) =>
        {
            out.push((AmbientKind::EnvRead, name, pos_of(n)));
        }
        _ => {}
    }
}

fn local_scope<'t>(cx: &Cx<'t, '_>, name: &str) -> Option<Node<'t>> {
    let scopes: Vec<Node<'t>> = cx
        .ancestors()
        .filter(|node| node.kind() == "list")
        .collect();
    let module_level = scopes
        .iter()
        .rev()
        .take_while(|scope| module_level_list(cx, **scope))
        .count();
    scopes[..scopes.len() - module_level]
        .iter()
        .copied()
        .find(|scope| scope::binds_in(cx, *scope, name))
}

/// Whether a lexical scope between the node and the module body binds
/// `name`; module-level splicing forms share the module scope.
fn locally_bound(cx: &Cx<'_, '_>, name: &str) -> bool {
    local_scope(cx, name).is_some()
}

fn local_declaration(cx: &Cx<'_, '_>, name: &str, symbol: Node<'_>) -> Option<Pos> {
    let scope = local_scope(cx, name)?;
    Some(defined_pos(cx, scope, name).unwrap_or_else(|| pos_of(symbol)))
}

fn defined_pos(cx: &Cx<'_, '_>, scope: Node<'_>, name: &str) -> Option<Pos> {
    let mut cursor = scope.walk();
    scope
        .named_children(&mut cursor)
        .filter(|child| child.kind() == "list")
        .find_map(|child| {
            let binds = match head_name(cx, child).and_then(lookup_head) {
                Some(Head::Define) => defines_name(cx, child, name),
                Some(Head::Values) => values_bind_name(cx, child, name),
                _ => false,
            };
            binds.then(|| pos_of(child))
        })
}

fn defines_name(cx: &Cx<'_, '_>, form: Node<'_>, name: &str) -> bool {
    let Some(second) = code_child(form, 1) else {
        return false;
    };
    if second.kind() == "list" {
        return signature_list(second)
            .and_then(head_child)
            .is_some_and(|defined| defined.kind() == "symbol" && text(cx, defined) == name);
    }
    second.kind() == "symbol" && text(cx, second) == name
}

fn values_bind_name(cx: &Cx<'_, '_>, form: Node<'_>, name: &str) -> bool {
    code_child(form, 1)
        .filter(|binders| binders.kind() == "list")
        .is_some_and(|binders| {
            code_children(binders)
                .iter()
                .any(|binder| binder.kind() == "symbol" && text(cx, *binder) == name)
        })
}

fn push_symbol<'s>(cx: &Cx<'_, 's>, node: Option<Node<'_>>, out: &mut Vec<(&'s str, Pos)>) {
    if let Some(node) = node.filter(|node| node.kind() == "symbol") {
        out.push((text(cx, node), pos_of(node)));
    }
}

fn push_symbols<'s>(cx: &Cx<'_, 's>, node: Option<Node<'_>>, out: &mut Vec<(&'s str, Pos)>) {
    if let Some(list) = node.filter(|node| node.kind() == "list") {
        for child in code_children(list) {
            push_symbol(cx, Some(child), out);
        }
    }
}

/// Names a variable definition or binding clause introduces. A clause
/// binds a values list only under the `-values` forms; elsewhere a
/// list in the name slot is a pattern, not a name list.
pub(super) fn decl_names<'s>(n: Node<'_>, cx: &Cx<'_, 's>, out: &mut Vec<(&'s str, Pos)>) {
    if context::is_binding(cx) {
        let first = code_child(n, 0);
        let values = cx
            .ancestors()
            .nth(1)
            .and_then(|owner| head_name(cx, owner))
            .is_some_and(|owner| {
                owner.ends_with("-values") || lookup_head(owner) == Some(Head::Loop)
            });
        if values && first.is_some_and(|binder| binder.kind() == "list") {
            push_symbols(cx, first, out);
        } else {
            push_symbol(cx, first, out);
        }
        return;
    }
    match head_name(cx, n).and_then(lookup_head) {
        Some(Head::Define) => push_symbol(cx, code_child(n, 1), out),
        Some(Head::Values) => push_symbols(cx, code_child(n, 1), out),
        _ => {}
    }
}

pub(super) fn write_roots<'s>(n: Node<'_>, cx: &Cx<'_, 's>, out: &mut Vec<(&'s str, Pos)>) {
    match head_name(cx, n) {
        Some("set!") => push_symbol(cx, code_child(n, 1), out),
        Some("set!-values") => push_symbols(cx, code_child(n, 1), out),
        _ => {}
    }
}

/// `(new class% [field (get-field field source)] ...)` with every named
/// initialization argument copied from the same field of one object.
pub(super) fn struct_lit<'s>(n: Node<'_>, cx: &Cx<'_, 's>) -> Option<FieldCopy<'s>> {
    if head_name(cx, n)? != "new" || !scope::class_new(cx) || scope::bound(cx, "get-field") {
        return None;
    }
    let kids = code_children(n);
    let fields = kids.get(2..).filter(|fields| !fields.is_empty())?;
    let mut source = None;
    for field in fields {
        let pair = code_children(*field);
        let [name, value] = pair.as_slice() else {
            return None;
        };
        let access = code_children(*value);
        let [getter, accessed, from] = access.as_slice() else {
            return None;
        };
        let copied = field.kind() == "list"
            && name.kind() == "symbol"
            && value.kind() == "list"
            && getter.kind() == "symbol"
            && text(cx, *getter) == "get-field"
            && accessed.kind() == "symbol"
            && text(cx, *accessed) == text(cx, *name)
            && from.kind() == "symbol";
        let from = text(cx, *from);
        if !copied || source.is_some_and(|seen| seen != from) {
            return None;
        }
        source = Some(from);
    }
    Some(FieldCopy {
        pos: pos_of(n),
        fields: narrow(fields.len()),
        source,
    })
}
