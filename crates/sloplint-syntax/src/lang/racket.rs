//! Racket adapter: s-expression lists classified by head symbol.
//!
//! The `tree-sitter-racket` grammar implements the default readtable
//! only, so almost every form is a generic `list` node: definitions,
//! branches, loops, binding clauses, patterns and calls share one node
//! kind. `context` selects each list's walker role from its head and
//! from the operand position every enclosing form evaluates or binds.
//! Relative-string `require` specs are file imports; bare collection
//! symbols and `(lib ...)` specs are installed libraries.
//!
//! The grammar defines fields on no node kind, so every lookup below
//! is positional over `named_children`, never `child_by_field`.
//! Comment nodes are named, so head and parameter scans skip the
//! comment kinds explicitly. Definition-shaped lists inside quoted or
//! commented-out datum are not code and report no function.

mod annotations;
mod calls;
pub(crate) use calls::decl_references;
mod context;
mod flow;
mod head;
mod imports;
mod scope;
mod types;

use std::collections::HashMap;

use sloplint_core::facts::{
    AmbientKind, Assertion, Barrel, FieldCopy, Function, FunctionBinding, FunctionReference,
    FunctionSymbols, Handler, Import, Param, Pos, PrimitiveKind, Visibility, WildcardArm,
};
use sloplint_core::role::CodeRole;
use tree_sitter::Node;

use crate::hooks::{
    CallHead, Cx, FunctionHead, LangHooks, TypeHead, named_children, pos_of, preceding_comments,
    text,
};
use crate::spec::Role;

pub(crate) use context::{comment_body_start, comment_in_non_code, in_non_code};
use head::{Head, lookup_head};
use imports::{provide_names, push_require_spec};

pub(crate) static TABLE: crate::lang::Table = &[
    ("list", Role::Function),
    ("comment", Role::Comment),
    ("block_comment", Role::Comment),
    ("sexp_comment", Role::Comment),
];

pub(crate) struct RacketHooks;

pub(crate) static HOOKS: RacketHooks = RacketHooks;

const COMMENT_KINDS: &[&str] = &["comment", "block_comment", "sexp_comment"];

fn is_comment(kind: &str) -> bool {
    COMMENT_KINDS.contains(&kind)
}

/// Named children with comments removed. Comments are named nodes in
/// this grammar, so head and parameter scans must skip them.
fn code_children(n: Node<'_>) -> Vec<Node<'_>> {
    named_children(n)
        .into_iter()
        .filter(|child| !is_comment(child.kind()))
        .collect()
}

/// First code child: the head position of a `list`. Iterates without
/// collecting so ancestor scans stay linear in each list's head.
fn head_child(n: Node<'_>) -> Option<Node<'_>> {
    let mut cursor = n.walk();
    n.named_children(&mut cursor)
        .find(|child| !is_comment(child.kind()))
}

fn code_child(n: Node<'_>, index: usize) -> Option<Node<'_>> {
    let mut cursor = n.walk();
    n.named_children(&mut cursor)
        .filter(|child| !is_comment(child.kind()))
        .nth(index)
}

/// The head symbol of a list form.
fn head_name<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> Option<&'s str> {
    let head = head_child(n).filter(|head| n.kind() == "list" && head.kind() == "symbol")?;
    Some(text(cx, head))
}

/// A `list` whose head splices its body definitions into the
/// enclosing scope: `begin` and the `splicing-*` family. `module`
/// forms are deliberately absent — a submodule's definitions are
/// not in the file's provide scope, and only the file module's
/// `(provide ...)` forms are collected.
fn module_level_list(cx: &Cx<'_, '_>, n: Node<'_>) -> bool {
    n.kind() == "list"
        && head_child(n).is_some_and(|head| {
            head.kind() == "symbol"
                && matches!(
                    text(cx, head),
                    "begin"
                        | "splicing-let"
                        | "splicing-let*"
                        | "splicing-letrec"
                        | "splicing-let-values"
                        | "splicing-let*-values"
                        | "splicing-letrec-values"
                        | "splicing-local"
                        | "splicing-parameterize"
                        | "splicing-syntax-parameterize"
                )
        })
}

/// Whether this `define` sits at file level: every ancestor below the
/// program splices its definitions into the enclosing scope. A define
/// inside any other form — including a submodule — is a local binding
/// and cannot be provided at file level, so it is never Exported.
fn is_module_level(cx: &Cx<'_, '_>) -> bool {
    cx.ancestors()
        .take_while(|ancestor| ancestor.kind() != "program")
        .all(|ancestor| module_level_list(cx, ancestor))
}

/// The lists of the file module body: program children plus, at any
/// depth, the forms each `module_level_list` splices into that body.
fn module_forms<'t>(cx: &Cx<'_, '_>, root: Node<'t>) -> Vec<Node<'t>> {
    let mut forms = Vec::new();
    let mut pending = vec![root];
    while let Some(parent) = pending.pop() {
        for form in code_children(parent) {
            if form.kind() != "list" {
                continue;
            }
            if module_level_list(cx, form) {
                pending.push(form);
            }
            forms.push(form);
        }
    }
    forms
}

/// The signature of a `define`'s second child: `(name args ...)` for a
/// plain signature, `(name args ...)` nested deeper for each curried
/// layer of `(define ((f x) y) ...)`. Returns the innermost list, whose
/// head is the bound name and whose tail is `f`'s parameter list.
fn signature_list(n: Node<'_>) -> Option<Node<'_>> {
    let mut cur = n;
    loop {
        let inner = code_children(cur);
        match inner.first() {
            Some(first) if first.kind() == "symbol" => return Some(cur),
            Some(first) if first.kind() == "list" => cur = *first,
            _ => return None,
        }
    }
}

/// The lambda form a `define`/`define/contract` initializes to, if
/// any: only the last code child counts. In `define/contract` the
/// contract sits before the init and may itself carry lambdas
/// (`#:freevar` predicates), so scanning every list child would bind
/// a contract lambda as the value.
fn lambda_init<'a>(cx: &Cx<'_, '_>, kids: &'a [Node<'a>]) -> Option<Node<'a>> {
    let last = kids.last()?;
    (last.kind() == "list"
        && head_child(*last).is_some_and(|head| {
            head.kind() == "symbol" && matches!(lookup_head(text(cx, head)), Some(Head::Lambda))
        }))
    .then_some(*last)
}

/// The defined name of a top-level `define` list, if it binds one
/// function: `(define (name args ...) ...)` or
/// `(define name (lambda ...))`.
fn define_name<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> Option<&'s str> {
    let kids = code_children(n);
    let second = *kids.get(1)?;
    if second.kind() == "list" {
        let sig = signature_list(second)?;
        let name = code_children(sig).into_iter().next()?;
        return (name.kind() == "symbol").then(|| text(cx, name));
    }
    if second.kind() != "symbol" {
        return None;
    }
    lambda_init(cx, &kids).map(|_| text(cx, second))
}

fn defined_names<'s>(cx: &Cx<'_, 's>, form: Node<'_>) -> Vec<&'s str> {
    match head_name(cx, form).and_then(lookup_head) {
        Some(Head::Define) => match code_child(form, 1) {
            Some(signature) if signature.kind() == "list" => signature_list(signature)
                .and_then(head_child)
                .filter(|name| name.kind() == "symbol")
                .map(|name| text(cx, name))
                .into_iter()
                .collect(),
            Some(name) if name.kind() == "symbol" => vec![text(cx, name)],
            _ => Vec::new(),
        },
        Some(Head::Values) => code_child(form, 1)
            .filter(|binders| binders.kind() == "list")
            .map(|binders| {
                code_children(binders)
                    .into_iter()
                    .filter(|binder| binder.kind() == "symbol")
                    .map(|binder| text(cx, binder))
                    .collect()
            })
            .unwrap_or_default(),
        _ => Vec::new(),
    }
}

fn is_bool_default(cx: &Cx<'_, '_>, n: Node<'_>) -> bool {
    matches!(text(cx, n), "#t" | "#f" | "#true" | "#false" | "#T" | "#F")
}

/// Parameters of a `(args ...)` list: symbols, `[name default]`
/// shapes, `#:keyword`-marked names, and names past the dot.
fn params_of<'s>(cx: &Cx<'_, 's>, params: Node<'_>) -> Vec<Param<'s>> {
    params_of_nodes(cx, &code_children(params))
}

fn params_of_nodes<'s>(cx: &Cx<'_, 's>, nodes: &[Node<'_>]) -> Vec<Param<'s>> {
    let mut out = Vec::new();
    let mut keyword_only = false;
    let mut variadic_next = false;
    let typed = scope::typed(cx);
    for child in nodes {
        let child = *child;
        match child.kind() {
            "symbol" => {
                out.push(Param {
                    name: text(cx, child),
                    ty: None,
                    primitive_kind: PrimitiveKind::Other,
                    has_default: false,
                    bool_default: false,
                    keyword_only,
                    is_variadic: variadic_next,
                });
                keyword_only = false;
                variadic_next = false;
            }
            "keyword" => {
                keyword_only = true;
                variadic_next = false;
            }
            "dot" => {
                variadic_next = true;
            }
            "list" => {
                let inner = code_children(child);
                let Some((name, rest)) = inner.split_first() else {
                    keyword_only = false;
                    variadic_next = false;
                    continue;
                };
                if name.kind() != "symbol" {
                    keyword_only = false;
                    variadic_next = false;
                    continue;
                }
                // Typed Racket `[name : Type]` and `[name : Type default]`
                // annotate the binder; only the slot after the type is a default.
                let (annotation, default) = if typed
                    && rest.len() >= 2
                    && rest[0].kind() == "symbol"
                    && text(cx, rest[0]) == ":"
                {
                    (Some(text(cx, rest[1])), rest.get(2))
                } else {
                    (None, rest.first())
                };
                out.push(Param {
                    name: text(cx, *name),
                    ty: annotation,
                    primitive_kind: annotation
                        .map_or(PrimitiveKind::Other, annotations::primitive_kind),
                    has_default: default.is_some(),
                    bool_default: default.is_some_and(|d| is_bool_default(cx, *d)),
                    keyword_only,
                    is_variadic: variadic_next,
                });
                keyword_only = false;
                variadic_next = false;
            }
            _ => {
                keyword_only = false;
                variadic_next = false;
            }
        }
    }
    out
}

fn blank_head<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> FunctionHead<'s> {
    let (doc, doc_pos) = preceding_comments(cx, n, &["comment", "block_comment"], &[]);
    FunctionHead {
        name: "",
        name_pos: pos_of(n),
        visibility: Visibility::Private,
        signature_forced: false,
        entry_point: false,
        in_test: false,
        is_overload: false,
        is_deprecated: false,
        is_decorated: false,
        is_trait_item: false,
        region: None,
        params: Vec::new(),
        shadow_params: Vec::new(),
        receiver: None,
        return_type: None,
        missing_annotations: Vec::new(),
        doc,
        doc_pos,
        sole_call: None,
    }
}

fn define_head<'s>(cx: &Cx<'_, 's>, n: Node<'_>, name: &'s str) -> FunctionHead<'s> {
    let mut head = blank_head(cx, n);
    head.name = name;
    head.name_pos = pos_of(n);
    head.visibility = visibility_of(cx, name);
    let kids = code_children(n);
    match kids.get(1).map(|node| node.kind()) {
        // `(define (name args ...) ...)`: parameters follow the name in
        // the innermost signature list (curried defines nest deeper).
        Some("list") => {
            if let Some(sig) = signature_list(kids[1]) {
                let inner = code_children(sig);
                head.params = params_of_nodes(cx, inner.get(1..).unwrap_or(&[]));
            }
            // A body that is exactly one procedure application forwards to it.
            head.sole_call = context::body_start(cx, n).and_then(|start| match kids.get(start..) {
                Some([form])
                    if head_name(cx, *form).is_some_and(|name| lookup_head(name).is_none()) =>
                {
                    Some(form.id())
                }
                _ => None,
            });
        }
        // `(define name (lambda (args ...) ...))`: parameters live in
        // the lambda form, which carries no name of its own.
        Some("symbol") => {
            if let Some(lambda) = lambda_init(cx, &kids)
                && let Some(params_node) = code_children(lambda).into_iter().nth(1)
            {
                head.params = params_of(cx, params_node);
            }
        }
        _ => {}
    }
    annotations::apply(cx, n, &kids, &mut head);
    head
}

fn visibility_of(cx: &Cx<'_, '_>, name: &str) -> Visibility {
    if name.is_empty() || !cx.is_exported(name) {
        Visibility::Private
    } else {
        Visibility::Exported
    }
}

impl LangHooks for RacketHooks {
    fn function_role(&self, n: Node<'_>, cx: &Cx<'_, '_>) -> Role {
        context::role(cx, n)
    }

    fn call<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>) -> Option<CallHead<'s>> {
        calls::call_head(n, cx)
    }

    fn function_symbols<'s>(
        &self,
        root: Node<'_>,
        cx: &Cx<'_, 's>,
        functions: &[Function<'s>],
        references: Vec<FunctionReference<'s>>,
    ) -> FunctionSymbols<'s> {
        if references.is_empty() {
            return FunctionSymbols::Lexical;
        }
        let mut module: HashMap<&'s str, Pos> = HashMap::new();
        for form in module_forms(cx, root) {
            for name in defined_names(cx, form) {
                module.entry(name).or_insert(pos_of(form));
            }
        }
        let mut bindings: HashMap<u32, FunctionBinding> = HashMap::new();
        for function in functions {
            if function.in_test || function.name.is_empty() {
                continue;
            }
            bindings.insert(
                function.pos.byte,
                FunctionBinding {
                    declaration: function.pos,
                    qualified: false,
                },
            );
        }
        let mut resolved = false;
        for reference in &references {
            let declaration = reference
                .declaration
                .or_else(|| module.get(reference.name).copied());
            if let Some(declaration) = declaration {
                resolved = true;
                bindings
                    .entry(reference.pos.byte)
                    .or_insert(FunctionBinding {
                        declaration,
                        qualified: false,
                    });
            }
        }
        if !resolved {
            return FunctionSymbols::Lexical;
        }
        FunctionSymbols::Scoped(bindings)
    }

    fn redundant_else(&self, n: Node<'_>, cx: &Cx<'_, '_>) -> Option<Pos> {
        flow::redundant_else(n, cx)
    }

    fn blocking_sleep(&self, n: Node<'_>, cx: &Cx<'_, '_>) -> Option<Pos> {
        calls::blocking_sleep(n, cx)
    }

    fn decl_names<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>, out: &mut Vec<(&'s str, Pos)>) {
        calls::decl_names(n, cx, out);
    }

    fn write_roots<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>, out: &mut Vec<(&'s str, Pos)>) {
        calls::write_roots(n, cx, out);
    }

    /// A binding clause scopes its name over the whole binding form, two
    /// levels up; an internal definition scopes over its enclosing body.
    fn decl_scope_parent(&self, depth: usize, _node: Node<'_>, cx: &Cx<'_, '_>) -> usize {
        depth.saturating_sub(if context::is_binding(cx) { 2 } else { 1 })
    }

    fn block_scoped_decls(&self) -> bool {
        true
    }

    fn module_region(&self, n: Node<'_>, cx: &Cx<'_, '_>) -> Option<CodeRole> {
        flow::module_region(n, cx)
    }

    fn match_arm(&self, n: Node<'_>, cx: &Cx<'_, '_>) -> Option<WildcardArm> {
        flow::match_arm(n, cx)
    }

    fn handler<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>) -> Option<Handler<'s>> {
        flow::handler(n, cx)
    }

    fn struct_lit<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>) -> Option<FieldCopy<'s>> {
        calls::struct_lit(n, cx)
    }

    fn ambient<'s>(
        &self,
        n: Node<'_>,
        cx: &Cx<'_, 's>,
        in_function: bool,
        out: &mut Vec<(AmbientKind, &'s str, Pos)>,
    ) {
        calls::ambient(n, cx, in_function, out);
    }

    fn dynamic(&self, n: Node<'_>, cx: &Cx<'_, '_>) -> Option<&'static str> {
        calls::dynamic(n, cx)
    }

    fn assertion(&self, n: Node<'_>, cx: &Cx<'_, '_>) -> Option<Assertion> {
        calls::assertion(n, cx)
    }

    fn typedef<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>) -> Option<TypeHead<'s>> {
        types::typedef(cx, n)
    }

    fn imports<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>, out: &mut Vec<Import<'s>>) {
        if n.kind() != "list" || in_non_code(cx) {
            return;
        }
        let mut kids = code_children(n).into_iter();
        let Some(head) = kids.next() else {
            return;
        };
        if head.kind() != "symbol" || text(cx, head) != "require" {
            return;
        }
        for spec in kids {
            push_require_spec(cx, spec, out);
        }
    }

    /// Re-export-only files forward through (provide (all-from-out ...)).
    fn barrel(&self, root: Node<'_>, cx: &Cx<'_, '_>) -> Option<Barrel> {
        imports::barrel(cx, root)
    }

    fn function<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>) -> Option<FunctionHead<'s>> {
        if n.kind() != "list" || in_non_code(cx) {
            return None;
        }
        let head = head_child(n)?;
        if head.kind() != "symbol" {
            return None;
        }
        match lookup_head(text(cx, head)) {
            Some(Head::Define) => {
                let name = define_name(cx, n)?;
                let mut head = define_head(cx, n, name);
                if !is_module_level(cx) {
                    head.visibility = Visibility::Private;
                }
                Some(head)
            }
            Some(Head::Lambda) => {
                let mut kids = code_children(n).into_iter();
                let params_node = kids.nth(1)?;
                let mut head = blank_head(cx, n);
                if params_node.kind() == "list" {
                    head.params = params_of(cx, params_node);
                    Some(head)
                } else if params_node.kind() == "symbol" {
                    head.params = vec![Param {
                        name: text(cx, params_node),
                        ty: None,
                        primitive_kind: PrimitiveKind::Other,
                        has_default: false,
                        bool_default: false,
                        keyword_only: false,
                        is_variadic: true,
                    }];
                    Some(head)
                } else {
                    None
                }
            }
            Some(Head::Let) => {
                // Named `let`: `(let loop ([i 0]) ...)` is a recursive
                // local function bound to the loop label.
                let mut kids = code_children(n).into_iter();
                let second = kids.nth(1)?;
                if second.kind() != "symbol" {
                    return None;
                }
                let third = kids.next()?;
                if third.kind() != "list" {
                    return None;
                }
                let mut head = blank_head(cx, n);
                head.name = text(cx, second);
                head.name_pos = pos_of(n);
                Some(head)
            }
            _ => None,
        }
    }

    fn exported_names<'s>(&self, root: Node<'_>, cx: &Cx<'_, 's>, out: &mut Vec<&'s str>) {
        if root.kind() != "program" {
            return;
        }
        let forms = module_forms(cx, root);
        for form in &forms {
            match head_name(cx, *form) {
                Some("provide") => provide_names(cx, &forms, &code_children(*form)[1..], out),
                Some("provide/contract") => provide_names(cx, &forms, &[*form], out),
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::spec::{Role, spec};

    #[test]
    fn racket_kinds_keep_their_roles() {
        let spec = spec(sloplint_core::lang::Lang::Racket);
        let mut parser = tree_sitter::Parser::new();
        parser
            .set_language(&spec.language)
            .expect("racket language loads");
        let tree = parser
            .parse("(define (f x) x)\n; note\n", None)
            .expect("tree");
        let mut cursor = tree.walk();
        let mut roles = Vec::new();
        loop {
            let node = cursor.node();
            if node.is_named() {
                roles.push((node.kind().to_string(), spec.role_for(node.kind_id())));
            }
            if cursor.goto_first_child() {
                continue;
            }
            while !cursor.goto_next_sibling() {
                if !cursor.goto_parent() {
                    for (want_kind, want_role) in
                        [("list", Role::Function), ("comment", Role::Comment)]
                    {
                        let got = roles
                            .iter()
                            .find(|(kind, _)| kind == want_kind)
                            .map(|(_, role)| *role);
                        assert_eq!(
                            got,
                            Some(want_role),
                            "{want_kind} must map to {want_role:?}, roles: {roles:?}"
                        );
                    }
                    return;
                }
            }
        }
    }

    #[test]
    fn head_table_names_the_definition_forms() {
        for (head, _) in [
            ("define", super::Head::Define),
            ("define/contract", super::Head::Define),
            ("lambda", super::Head::Lambda),
            ("λ", super::Head::Lambda),
            ("let", super::Head::Let),
            ("if", super::Head::Branch),
            ("match", super::Head::Match),
            ("for/list", super::Head::Loop),
            ("with-handlers", super::Head::Error),
            ("struct", super::Head::Type),
            ("require", super::Head::Import),
            ("module+", super::Head::Module),
        ] {
            assert!(super::lookup_head(head).is_some(), "{head} must classify");
        }
        assert!(
            super::lookup_head("my-helper").is_none(),
            "ordinary calls stay unclassified"
        );
    }
}
