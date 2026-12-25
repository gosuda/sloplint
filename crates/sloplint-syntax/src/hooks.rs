mod source_text;

use sloplint_core::facts::{
    AmbientKind, Arg, Assertion, Barrel, CallKind, ClosureScope, FieldCopy, Handler, ImplRef,
    Import, Param, Pos, TypeDef, Visibility, WildcardArm,
};
use sloplint_core::role::{CodeRole, RoleRegion};
use sloplint_core::suppress::CommentText;
use tree_sitter::Node;

pub(crate) use crate::cx::{
    ChainRoots, Cx, DeclPieces, FileNameSets, FileSetKind, Link, MemberStates,
};
pub(crate) use crate::emit::{attributed_region, region_of};
pub(crate) use crate::header_comments::{is_directive_segment, preceding_comments};
use crate::shadow::MatchStep;
pub(crate) use crate::shapes::{binary_concat, binary_operands, string_arg_shape};
pub(crate) use source_text::{last_segment, slice, strip_quotes, text, trimmed};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ShadowKind {
    None,
    Decls,
    DeclsAndBinds,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Container {
    Impl { interface_bound: bool },
    Trait { public: bool },
    Class { exported: bool, implements: bool },
    TestModule,
}

pub(crate) struct FunctionHead<'s> {
    pub name: &'s str,
    pub name_pos: Pos,
    pub visibility: Visibility,
    pub signature_forced: bool,
    pub entry_point: bool,
    pub in_test: bool,
    pub is_overload: bool,
    pub is_deprecated: bool,
    pub is_decorated: bool,
    pub is_trait_item: bool,
    pub region: Option<RoleRegion>,
    pub params: Vec<Param<'s>>,
    pub shadow_params: Vec<&'s str>,
    pub receiver: Option<&'s str>,
    pub return_type: Option<&'s str>,
    pub missing_annotations: Vec<&'s str>,
    pub doc: Vec<&'s str>,
    pub doc_pos: Option<Pos>,
    pub sole_call: Option<usize>,
}

pub(crate) struct CallHead<'s> {
    pub callee: &'s str,
    pub kind: CallKind,
    pub callee_root: Option<&'s str>,
    pub is_simple_path: bool,
    pub initializes_binding: bool,
    pub args: Vec<Arg<'s>>,
}

pub(crate) enum Callable<'s> {
    Named(sloplint_core::facts::FunctionReference<'s>),
    Indirect,
}

pub(crate) struct TypeHead<'s> {
    pub def: Option<TypeDef<'s>>,
    pub impls: Vec<ImplRef<'s>>,
    pub container: Option<Container>,
}

pub(crate) trait LangHooks: Sync {
    fn callable<'s>(&self, _n: Node<'_>, _cx: &Cx<'_, 's>) -> Option<Callable<'s>> {
        None
    }
    /// Function identity facts built once after the walk from the named references
    /// `callable` classified.
    fn function_symbols<'s>(
        &self,
        _root: Node<'_>,
        _cx: &Cx<'_, 's>,
        _functions: &[sloplint_core::facts::Function<'s>],
        _references: Vec<sloplint_core::facts::FunctionReference<'s>>,
    ) -> sloplint_core::facts::FunctionSymbols<'s> {
        sloplint_core::facts::FunctionSymbols::Lexical
    }
    fn function_role(&self, _n: Node<'_>, _cx: &Cx<'_, '_>) -> crate::spec::Role {
        crate::spec::Role::Function
    }

    fn function<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>) -> Option<FunctionHead<'s>>;

    /// `_parent` is the walker-tracked parent, not `n.parent()`.
    fn closure_as_function<'s>(
        &self,
        _n: Node<'_>,
        _parent: Option<Node<'_>>,
        _cx: &Cx<'_, 's>,
    ) -> Option<FunctionHead<'s>> {
        None
    }

    fn untyped_throws(&self, _n: Node<'_>, _cx: &Cx<'_, '_>) -> bool {
        false
    }

    fn is_else_if(&self, _n: Node<'_>, parent: Option<Node<'_>>) -> bool {
        parent.is_some_and(|p| p.kind() == "else_clause")
    }

    fn redundant_else(&self, _n: Node<'_>, _cx: &Cx<'_, '_>) -> Option<Pos> {
        None
    }

    fn blocking_sleep(&self, n: Node<'_>, cx: &Cx<'_, '_>) -> Option<Pos> {
        let _ = (n, cx);
        None
    }

    fn is_ternary_alternate(&self, _n: Node<'_>, _parent: Option<Node<'_>>) -> bool {
        false
    }

    fn control_call(&self, n: Node<'_>, cx: &Cx<'_, '_>) -> bool {
        let _ = (n, cx);
        false
    }

    fn decl_names<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>, out: &mut Vec<(&'s str, Pos)>) {
        let _ = (n, cx, out);
    }

    fn write_roots<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>, out: &mut Vec<(&'s str, Pos)>) {
        let _ = (n, cx, out);
    }

    fn call<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>) -> Option<CallHead<'s>>;

    fn imports<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>, out: &mut Vec<Import<'s>>) {
        let _ = (n, cx, out);
    }

    fn typedef<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>) -> Option<TypeHead<'s>> {
        let _ = (n, cx);
        None
    }

    fn container(&self, n: Node<'_>, cx: &Cx<'_, '_>) -> Option<Container> {
        let _ = (n, cx);
        None
    }

    fn call_marker(&self, n: Node<'_>, cx: &Cx<'_, '_>) -> Option<CodeRole> {
        let _ = (n, cx);
        None
    }

    fn module_region(&self, n: Node<'_>, cx: &Cx<'_, '_>) -> Option<CodeRole> {
        let _ = (n, cx);
        None
    }

    fn module_leading<'t>(&self, n: Node<'t>, cx: &Cx<'_, '_>) -> Option<Node<'t>> {
        let _ = (n, cx);
        None
    }

    fn match_arm(&self, n: Node<'_>, cx: &Cx<'_, '_>) -> Option<WildcardArm> {
        let _ = (n, cx);
        None
    }

    fn handler<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>) -> Option<Handler<'s>> {
        let _ = (n, cx);
        None
    }

    fn struct_lit<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>) -> Option<FieldCopy<'s>> {
        let _ = (n, cx);
        None
    }

    fn ambient<'s>(
        &self,
        n: Node<'_>,
        cx: &Cx<'_, 's>,
        in_function: bool,
        out: &mut Vec<(AmbientKind, &'s str, Pos)>,
    ) {
        let _ = (n, cx, in_function, out);
    }

    /// What the walker treats as shadowing an in-function `GlobalWrite`.
    /// Only block-scoped declarations opt in; dynamic languages stay off.
    fn shadow_filter(&self) -> ShadowKind {
        ShadowKind::None
    }

    fn shadow_decl_kind(&self, kind: &str) -> bool {
        let _ = kind;
        false
    }

    fn shadow_names<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>, out: &mut Vec<&'s str>) {
        let _ = (n, cx, out);
    }

    /// Regions where the `shadow_names` of a `shadow_decl_kind` node are in
    /// scope, for header binders that cover only part of their node.
    fn shadow_scopes<'s>(
        &self,
        _: Node<'_>,
        _: Option<Node<'_>>,
        _: Vec<&'s str>,
        _: &mut Vec<ClosureScope<'s>>,
    ) {
    }

    fn ambient_bind(&self) -> bool {
        false
    }

    fn decl_visible_in_initializer(&self) -> bool {
        true
    }

    fn decl_piece(&self, kind: &str) -> bool {
        let _ = kind;
        false
    }

    fn decl_scope_parent(&self, depth: usize, node: Node<'_>, cx: &Cx<'_, '_>) -> usize {
        let _ = (node, cx);
        depth.saturating_sub(1)
    }

    fn block_scoped_binds(&self) -> bool {
        false
    }

    /// True when a declaration ends with the block that holds it.
    fn block_scoped_decls(&self) -> bool {
        self.block_scoped_binds()
    }

    /// True for a loop, `with`, or handler node kind whose targets are variables of the
    /// enclosing function. The walker then binds `decl_names` of that node on entry:
    /// each name is declared when the function has no binding for it, else written once.
    fn binds_flow_targets(&self, kind: &str) -> bool {
        let _ = kind;
        false
    }

    fn match_step(&self, node: Node<'_>, cx: &Cx<'_, '_>) -> Option<MatchStep> {
        let _ = (node, cx);
        None
    }

    fn forked_scope_kind(&self, kind: &str) -> bool {
        let _ = kind;
        false
    }

    /// True when a node's subtree carries no lintable code and the
    /// walker should not descend into it — e.g. specification clauses
    /// whose expressions constrain proofs rather than runtime behavior.
    /// The node itself is still entered and exited; only its children
    /// are skipped.
    fn skip_subtree(&self, _node: Node<'_>, _cx: &Cx<'_, '_>) -> bool {
        false
    }

    fn dynamic(&self, _n: Node<'_>, _cx: &Cx<'_, '_>) -> Option<&'static str> {
        None
    }

    fn assertion(&self, _n: Node<'_>, _cx: &Cx<'_, '_>) -> Option<Assertion> {
        None
    }

    fn exported_names<'s>(&self, _root: Node<'_>, _cx: &Cx<'_, 's>, _out: &mut Vec<&'s str>) {}

    fn type_module(
        &self,
        _root: Node<'_>,
        _cx: &Cx<'_, '_>,
    ) -> Option<sloplint_core::facts::TypeModule> {
        None
    }

    fn barrel(&self, _root: Node<'_>, _cx: &Cx<'_, '_>) -> Option<Barrel> {
        None
    }

    /// Directive-bearing texts of a comment node with their line ranges.
    /// The default scans the whole node. A language whose comment node
    /// embeds parsed code (TLA+ `(* ... *)` holding a PlusCal algorithm)
    /// returns only the segments outside the embedded code, so a directive
    /// inside the code does not mark the whole comment; the code's own
    /// comment nodes still register theirs.
    fn comment_texts<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>) -> Vec<CommentText<'s>> {
        let start = n.start_position();
        let end = n.end_position();
        vec![CommentText {
            start_line: narrow(start.row) + 1,
            end_line: if end.column == 0 && end.row > start.row {
                narrow(end.row)
            } else {
                narrow(end.row) + 1
            },
            text: text(cx, n),
            enclosing: None,
        }]
    }
}

pub(crate) fn any_preceding(
    n: Node<'_>,
    target: &str,
    skip: &[&str],
    mut hit: impl FnMut(Node<'_>) -> bool,
) -> bool {
    let mut cur = n.prev_sibling();
    while let Some(sib) = cur {
        if sib.kind() == target {
            if hit(sib) {
                return true;
            }
        } else if !skip.contains(&sib.kind()) {
            break;
        }
        cur = sib.prev_sibling();
    }
    false
}
pub(crate) fn earliest_preceding<'a>(n: Node<'a>, target: &str, skip: &[&str]) -> Option<Node<'a>> {
    let mut cur = n.prev_sibling();
    let mut found = None;
    while let Some(sib) = cur {
        if sib.kind() == target {
            found = Some(sib);
        } else if !skip.contains(&sib.kind()) {
            break;
        }
        cur = sib.prev_sibling();
    }
    found
}
/// Files are capped at `max_file_bytes` (2 MiB), so a real position never exceeds `u32::MAX`.
pub(crate) fn narrow(value: usize) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

pub(crate) fn pos_of(n: Node<'_>) -> Pos {
    Pos {
        line: narrow(n.start_position().row) + 1,
        byte: narrow(n.start_byte()),
    }
}

pub(crate) fn named_children(n: Node<'_>) -> Vec<Node<'_>> {
    let mut cursor = n.walk();
    n.named_children(&mut cursor).collect()
}

pub(crate) fn code_children(n: Node<'_>) -> Vec<Node<'_>> {
    named_children(n)
        .into_iter()
        .filter(|child| child.kind() != "comment")
        .collect()
}

pub(crate) fn first_named_child<'a>(n: Node<'a>) -> Option<Node<'a>> {
    let mut cursor = n.walk();
    if !cursor.goto_first_child() {
        return None;
    }
    loop {
        let child = cursor.node();
        if child.is_named() {
            return Some(child);
        }
        if !cursor.goto_next_sibling() {
            return None;
        }
    }
}

pub(crate) fn last_named_child<'a>(n: Node<'a>) -> Option<Node<'a>> {
    let mut cursor = n.walk();
    if !cursor.goto_last_child() {
        return None;
    }
    loop {
        let child = cursor.node();
        if child.is_named() {
            return Some(child);
        }
        if !cursor.goto_previous_sibling() {
            return None;
        }
    }
}

pub(crate) fn find_named_child<'a>(
    n: Node<'a>,
    mut pred: impl FnMut(Node<'a>) -> bool,
) -> Option<Node<'a>> {
    let mut cursor = n.walk();
    if !cursor.goto_first_child() {
        return None;
    }
    loop {
        let child = cursor.node();
        if child.is_named() && pred(child) {
            return Some(child);
        }
        if !cursor.goto_next_sibling() {
            return None;
        }
    }
}

pub(crate) fn rfind_named_child<'a>(
    n: Node<'a>,
    mut pred: impl FnMut(Node<'a>) -> bool,
) -> Option<Node<'a>> {
    let mut cursor = n.walk();
    if !cursor.goto_last_child() {
        return None;
    }
    loop {
        let child = cursor.node();
        if child.is_named() && pred(child) {
            return Some(child);
        }
        if !cursor.goto_previous_sibling() {
            return None;
        }
    }
}

pub(crate) fn any_named_child(n: Node<'_>, mut pred: impl FnMut(Node<'_>) -> bool) -> bool {
    let mut cursor = n.walk();
    if !cursor.goto_first_child() {
        return false;
    }
    loop {
        let child = cursor.node();
        if child.is_named() && pred(child) {
            return true;
        }
        if !cursor.goto_next_sibling() {
            return false;
        }
    }
}

pub(crate) fn first_named_child_matching<'a>(n: Node<'a>, kinds: &[&str]) -> Option<Node<'a>> {
    find_named_child(n, |child| kinds.contains(&child.kind()))
}

pub(crate) fn count_named_child(n: Node<'_>, mut pred: impl FnMut(Node<'_>) -> bool) -> usize {
    let mut cursor = n.walk();
    if !cursor.goto_first_child() {
        return 0;
    }
    let mut count = 0;
    loop {
        let child = cursor.node();
        if child.is_named() && pred(child) {
            count += 1;
        }
        if !cursor.goto_next_sibling() {
            return count;
        }
    }
}

pub(crate) fn find_map_named_child<'a, T>(
    n: Node<'a>,
    mut f: impl FnMut(Node<'a>) -> Option<T>,
) -> Option<T> {
    let mut cursor = n.walk();
    if !cursor.goto_first_child() {
        return None;
    }
    loop {
        let child = cursor.node();
        if child.is_named()
            && let Some(value) = f(child)
        {
            return Some(value);
        }
        if !cursor.goto_next_sibling() {
            return None;
        }
    }
}

pub(crate) fn only_named_child_matching<'a>(
    n: Node<'a>,
    mut pred: impl FnMut(Node<'a>) -> bool,
) -> Option<Node<'a>> {
    let mut cursor = n.walk();
    if !cursor.goto_first_child() {
        return None;
    }
    let mut found = None;
    loop {
        let child = cursor.node();
        if child.is_named() && pred(child) {
            if found.is_some() {
                return None;
            }
            found = Some(child);
        }
        if !cursor.goto_next_sibling() {
            return found;
        }
    }
}

pub(crate) fn child_by_field<'a>(n: Node<'a>, field: &str) -> Option<Node<'a>> {
    n.child_by_field_name(field)
}

pub(crate) fn first_of_kind<'a>(n: Node<'a>, kinds: &[&str]) -> Option<Node<'a>> {
    let mut cursor = n.walk();
    n.children(&mut cursor)
        .find(|child| kinds.contains(&child.kind()))
}

pub(crate) fn has_child_kind(n: Node<'_>, kind: &str) -> bool {
    let mut cursor = n.walk();
    n.children(&mut cursor).any(|child| child.kind() == kind)
}

pub(crate) fn ident_root<'s>(
    cx: &Cx<'_, 's>,
    n: Node<'_>,
    object_fields: &[&str],
) -> Option<(&'s str, Pos)> {
    let mut current = n;
    loop {
        if current.named_child_count() == 0 {
            return Some((text(cx, current), pos_of(current)));
        }
        let next = object_fields
            .iter()
            .find_map(|field| current.child_by_field_name(field))?;
        current = next;
    }
}

pub(crate) fn spine_has_call(n: Node<'_>, object_field: &str, transparent: &[&str]) -> bool {
    let mut current = n;
    loop {
        match current.kind() {
            "call_expression" | "new_expression" => return true,
            "member_expression" | "subscript_expression" | "selector_expression" => {
                let Some(next) = child_by_field(current, object_field) else {
                    return false;
                };
                current = next;
            }
            kind if transparent.contains(&kind) => {
                let Some(next) = current.named_child(0) else {
                    return false;
                };
                current = next;
            }
            _ => return false,
        }
    }
}

pub(crate) fn sole_call_id(
    body: Node<'_>,
    block_stmt: impl FnOnce(Node<'_>) -> Option<Node<'_>>,
    stmt_call: impl FnOnce(Node<'_>) -> Option<usize>,
) -> Option<usize> {
    if body.kind() == "call_expression" {
        return Some(body.id());
    }
    if body.kind() != "statement_block" {
        return None;
    }
    stmt_call(block_stmt(body)?)
}
