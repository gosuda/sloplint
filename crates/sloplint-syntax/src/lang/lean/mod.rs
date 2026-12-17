//! Lean 4 adapter: definitions as functions, `fun` as the closure.
//!
//! The vendored `Julian/tree-sitter-lean` grammar names nodes after Lean's
//! own `SyntaxNodeKind`s, so definition commands (`def`, `theorem` which
//! also covers `lemma`, `abbrev`, `opaque`, `axiom`, `instance`, `example`,
//! `constant`, `where_aux_def` helpers) lower directly to functions with
//! parameters taken from the `binders` children. `fun` is the only
//! closure form. `match` and tactic `induction` are matches with
//! `match_alt` arms; `if_then_else` is the branch. Application is generic
//! (`app`, including nested chains and tactic-head applications the
//! grammar leaves as plain terms), which is the call. `for x in xs do`
//! maps via the dedicated `for_loop` node; `while` inside `do` blocks
//! still parses as generic `app` chains.
//! A hidden `class` is an abstraction; `instance` declarations, `@[instance]`
//! definitions, `deriving`, and subclass `extends` are its implementations.

use sloplint_core::facts::{
    AmbientKind, Assertion, FieldCopy, Import, Pos, Visibility, WildcardArm,
};
use tree_sitter::Node;

use crate::hooks::{CallHead, Cx, FunctionHead, LangHooks, TypeHead, child_by_field};
use crate::spec::Role;

mod ambient;
mod barrel;
mod calls;
mod classes;
mod flow;
mod funcs;
mod items;
pub(crate) mod normalize;
mod references;
mod scope;
pub(crate) mod variables;

pub(crate) static TABLE: crate::lang::Table = &[
    ("def", Role::Function),
    ("theorem", Role::Function),
    ("abbrev", Role::Function),
    ("opaque", Role::Function),
    ("axiom", Role::Function),
    ("instance", Role::Function),
    ("example", Role::Function),
    ("constant", Role::Function),
    ("where_aux_def", Role::Function),
    ("fun", Role::Closure),
    ("if_then_else", Role::If),
    ("match", Role::Match),
    ("induction", Role::Match),
    ("for_loop", Role::Loop),
    ("app", Role::Call),
    ("let", Role::Decl),
    ("initialize", Role::Decl),
    ("have", Role::Decl),
    ("block_assign", Role::Write),
    ("import", Role::Import),
    ("open", Role::Import),
    ("export", Role::Import),
    ("inductive", Role::TypeDef),
    ("structure", Role::TypeDef),
    ("declaration", Role::Impl),
    ("deriving_cmd", Role::Impl),
    ("line_comment", Role::Comment),
    ("block_comment", Role::Comment),
    ("doc_comment", Role::Comment),
    ("module_doc_comment", Role::Comment),
    ("match_alt", Role::MatchArm),
    ("struct_lit", Role::StructLit),
    ("do_try", Role::Catch),
    ("hash_cmd", Role::Assert),
];

pub(crate) struct LeanHooks;

pub(crate) static HOOKS: LeanHooks = LeanHooks;

pub(crate) const COMMENT_KINDS: &[&str] = &[
    "line_comment",
    "block_comment",
    "doc_comment",
    "module_doc_comment",
];

pub(crate) const FUNCTION_KINDS: &[&str] = &[
    "def",
    "theorem",
    "abbrev",
    "opaque",
    "axiom",
    "instance",
    "example",
    "constant",
    "where_aux_def",
];

/// Compiler-shipped roots; anything else names an external package.
pub(crate) const LEAN_STDLIB: &[&str] = &["Init", "Lean", "Std", "Lake"];

/// The `declaration` wrapper holding definition commands also holds the
/// `decl_modifiers` (`private`) and `attributes` (`@[simp]`) siblings.
pub(crate) fn declaration_of<'a>(n: Node<'_>, cx: &'a Cx<'_, '_>) -> Option<Node<'a>> {
    let parent = cx.parent_of(n)?;
    (parent.kind() == "declaration").then_some(parent)
}

/// Term fields Lean wraps with their keyword (`field('type', seq(':', term))`,
/// `field('body', seq(':=', term))`): the raw field node is the keyword token,
/// so take the first named child carrying the field instead.
pub(crate) fn field_term<'a>(n: Node<'a>, field: &str) -> Option<Node<'a>> {
    let mut cursor = n.walk();
    n.children_by_field_name(field, &mut cursor)
        .find(|child| child.is_named())
}

pub(crate) fn lean_visibility<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> Visibility {
    funcs::lean_visibility(cx, n)
}

impl LangHooks for LeanHooks {
    fn function<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>) -> Option<FunctionHead<'s>> {
        FUNCTION_KINDS
            .contains(&n.kind())
            .then(|| funcs::function_head(cx, n))
    }

    fn closure_as_function<'s>(
        &self,
        n: Node<'_>,
        _parent: Option<Node<'_>>,
        cx: &Cx<'_, 's>,
    ) -> Option<FunctionHead<'s>> {
        funcs::closure_head(cx, n)
    }

    fn function_symbols<'s>(
        &self,
        root: Node<'_>,
        cx: &Cx<'_, 's>,
        functions: &[sloplint_core::facts::Function<'s>],
        _references: Vec<sloplint_core::facts::FunctionReference<'s>>,
    ) -> sloplint_core::facts::FunctionSymbols<'s> {
        references::function_symbols(cx, root, functions)
    }

    fn is_else_if(&self, n: Node<'_>, parent: Option<Node<'_>>) -> bool {
        parent.is_some_and(|parent| {
            parent.kind() == "if_then_else"
                && child_by_field(parent, "else").is_some_and(|alt| alt.id() == n.id())
        })
    }

    fn redundant_else(&self, n: Node<'_>, cx: &Cx<'_, '_>) -> Option<Pos> {
        flow::redundant_else(cx, n)
    }

    fn decl_names<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>, out: &mut Vec<(&'s str, Pos)>) {
        items::decl_names_head(cx, n, out);
    }

    fn write_roots<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>, out: &mut Vec<(&'s str, Pos)>) {
        items::write_roots_head(cx, n, out);
    }

    fn call<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>) -> Option<CallHead<'s>> {
        calls::call_head(cx, n)
    }

    fn imports<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>, out: &mut Vec<Import<'s>>) {
        items::imports_head(cx, n, out);
    }

    fn typedef<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>) -> Option<TypeHead<'s>> {
        match n.kind() {
            "declaration" | "deriving_cmd" => classes::impls_head(cx, n),
            _ => items::typedef_head(cx, n),
        }
    }

    fn handler<'s>(
        &self,
        n: Node<'_>,
        cx: &Cx<'_, 's>,
    ) -> Option<sloplint_core::facts::Handler<'s>> {
        items::handler(cx, n)
    }
    fn assertion(&self, n: Node<'_>, cx: &Cx<'_, '_>) -> Option<Assertion> {
        items::assertion(cx, n)
    }
    fn blocking_sleep(&self, n: Node<'_>, cx: &Cx<'_, '_>) -> Option<Pos> {
        calls::sleep(cx, n)
    }

    fn match_arm(&self, n: Node<'_>, cx: &Cx<'_, '_>) -> Option<WildcardArm> {
        items::match_arm_head(n, cx)
    }

    fn struct_lit<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>) -> Option<FieldCopy<'s>> {
        items::struct_lit(cx, n)
    }

    fn ambient<'s>(
        &self,
        n: Node<'_>,
        cx: &Cx<'_, 's>,
        in_function: bool,
        out: &mut Vec<(AmbientKind, &'s str, Pos)>,
    ) {
        ambient::ambient(cx, n, in_function, out);
    }

    fn dynamic(&self, n: Node<'_>, cx: &Cx<'_, '_>) -> Option<&'static str> {
        calls::dynamic(cx, n)
    }

    fn type_module(
        &self,
        root: Node<'_>,
        cx: &Cx<'_, '_>,
    ) -> Option<sloplint_core::facts::TypeModule> {
        barrel::type_module(cx, root)
    }
}

#[cfg(test)]
mod tests {
    use crate::spec::{Role, spec};

    #[test]
    fn lean_only_kinds_keep_their_roles() {
        let spec = spec(sloplint_core::lang::Lang::Lean);
        let source = "-- identity\ndef id (x : Nat) : Nat := x\ndef useIt : Nat := id 0\n#guard id 0 == 0\ndef t : IO Unit := do\n  try pure () catch _ => pure ()\n";
        let mut parser = tree_sitter::Parser::new();
        parser
            .set_language(&spec.language)
            .expect("lean language loads");
        let tree = parser.parse(source, None).expect("tree");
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
                    for (want_kind, want_role) in [
                        ("def", Role::Function),
                        ("explicit_binder", Role::None),
                        ("identifier", Role::None),
                        ("app", Role::Call),
                        ("do_try", Role::Catch),
                        ("hash_cmd", Role::Assert),
                        ("line_comment", Role::Comment),
                    ] {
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
}
