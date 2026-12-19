use sloplint_core::facts::{AmbientKind, Assertion, FieldCopy, Handler, Import, Pos, WildcardArm};
use tree_sitter::Node;

use crate::hooks::{
    CallHead, Cx, FunctionHead, LangHooks, ShadowKind, TypeHead, rfind_named_child, text,
};
use crate::spec::Role;
use sloplint_core::role::CodeRole;

mod barrel;
mod boundary;
mod calls;
mod flow;
mod funcs;
mod imports;
mod items;
mod patterns;
mod sleeps;
mod type_scope;
mod writes;

pub(crate) static TABLE: crate::lang::Table = &[
    ("function_definition", Role::Function),
    ("lambda_expression", Role::Closure),
    ("if_expression", Role::If),
    ("match_expression", Role::Match),
    ("while_expression", Role::Loop),
    ("do_while_expression", Role::Loop),
    ("for_expression", Role::Loop),
    ("catch_clause", Role::Catch),
    ("call_expression", Role::Call),
    ("split_call_condition", Role::Call),
    ("instance_expression", Role::NewCall),
    ("var_definition", Role::Decl),
    ("val_definition", Role::Decl),
    ("assignment_expression", Role::Write),
    ("infix_expression", Role::Write),
    ("import_declaration", Role::Import),
    ("export_declaration", Role::Export),
    ("class_definition", Role::TypeDef),
    ("object_definition", Role::TypeDef),
    ("trait_definition", Role::TypeDef),
    ("enum_definition", Role::TypeDef),
    ("template_body", Role::Module),
    ("comment", Role::Comment),
    ("block_comment", Role::Comment),
    ("case_clause", Role::MatchArm),
    ("field_expression", Role::Member),
    ("return_expression", Role::Return),
];

pub(crate) static HOOKS: ScalaHooks = ScalaHooks;

pub(crate) struct ScalaHooks;

impl LangHooks for ScalaHooks {
    fn shadow_filter(&self) -> ShadowKind {
        ShadowKind::DeclsAndBinds
    }

    fn function<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>) -> Option<FunctionHead<'s>> {
        funcs::function_head(cx, n)
    }

    fn untyped_throws(&self, n: Node<'_>, cx: &Cx<'_, '_>) -> bool {
        boundary::untyped_throws(n, cx)
    }

    fn redundant_else(&self, n: Node<'_>, cx: &Cx<'_, '_>) -> Option<Pos> {
        flow::redundant_else(n, cx)
    }

    fn blocking_sleep(&self, n: Node<'_>, cx: &Cx<'_, '_>) -> Option<Pos> {
        sleeps::blocking_sleep(n, cx)
    }

    fn is_else_if(&self, n: Node<'_>, parent: Option<Node<'_>>) -> bool {
        if n.kind() != "if_expression" {
            return false;
        }
        let Some(p) = parent else {
            return false;
        };
        if p.kind() != "if_expression" {
            return false;
        }
        p.child_by_field_name("alternative")
            .is_some_and(|a| a.id() == n.id())
    }

    fn decl_names<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>, out: &mut Vec<(&'s str, Pos)>) {
        items::decl_names(cx, n, out);
    }

    fn write_roots<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>, out: &mut Vec<(&'s str, Pos)>) {
        writes::write_roots(cx, n, out);
    }

    fn call<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>) -> Option<CallHead<'s>> {
        calls::call_head(cx, n)
    }

    fn module_region(&self, n: Node<'_>, cx: &Cx<'_, '_>) -> Option<CodeRole> {
        funcs::module_region(n, cx)
    }

    fn imports<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>, out: &mut Vec<Import<'s>>) {
        imports::push_imports(cx, n, out);
    }

    fn type_module(
        &self,
        root: Node<'_>,
        cx: &Cx<'_, '_>,
    ) -> Option<sloplint_core::facts::TypeModule> {
        barrel::type_module(cx, root)
    }

    fn typedef<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>) -> Option<TypeHead<'s>> {
        items::typedef_head(cx, n)
    }

    fn match_arm(&self, n: Node<'_>, cx: &Cx<'_, '_>) -> Option<WildcardArm> {
        items::match_arm(cx, n)
    }

    fn handler<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>) -> Option<Handler<'s>> {
        items::handler_head(cx, n)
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
        items::ambient_head(cx, n, in_function, out);
    }

    fn dynamic(&self, n: Node<'_>, cx: &Cx<'_, '_>) -> Option<&'static str> {
        calls::dynamic_head(cx, n)
    }

    fn assertion(&self, n: Node<'_>, cx: &Cx<'_, '_>) -> Option<Assertion> {
        calls::assertion_head(cx, n)
    }

    fn block_scoped_decls(&self) -> bool {
        true
    }

    fn decl_scope_parent(&self, depth: usize, node: Node<'_>, cx: &Cx<'_, '_>) -> usize {
        let _ = cx;
        if items::shadow_decl_kind(node.kind()) {
            depth
        } else {
            depth.saturating_sub(1)
        }
    }

    fn shadow_decl_kind(&self, kind: &str) -> bool {
        items::shadow_decl_kind(kind)
    }

    fn shadow_names<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>, out: &mut Vec<&'s str>) {
        patterns::shadow_names(cx, n, out);
    }
}

pub(crate) fn block_tails_value(cx: &Cx<'_, '_>, body: Node<'_>) -> bool {
    if !has_body_equals(body) {
        return false;
    }
    let Some(last) = rfind_named_child(body, |c| !matches!(c.kind(), "comment" | "block_comment"))
    else {
        return false;
    };
    if last.kind() == "infix_expression" {
        return infix_is_value(cx, last);
    }
    VALUE_TAIL_KINDS.contains(&last.kind())
}

const VALUE_TAIL_KINDS: &[&str] = &[
    "boolean_literal",
    "character_literal",
    "field_expression",
    "floating_point_literal",
    "identifier",
    "instance_expression",
    "integer_literal",
    "interpolated_string_expression",
    "lambda_expression",
    "method_value",
    "null_literal",
    "postfix_expression",
    "prefix_expression",
    "string",
    "tuple_expression",
];

fn has_body_equals(body: Node<'_>) -> bool {
    let Some(def) = body.parent() else {
        return false;
    };
    let mut cursor = def.walk();
    if !cursor.goto_first_child() {
        return false;
    }
    loop {
        let child = cursor.node();
        if !child.is_named() && child.kind() == "=" {
            return true;
        }
        if !cursor.goto_next_sibling() {
            return false;
        }
    }
}

fn infix_is_value<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> bool {
    let Some(op) = n.child_by_field_name("operator") else {
        return false;
    };
    if op.kind() != "operator_identifier" {
        return false;
    }
    let op = text(cx, op);
    !op.ends_with('=') || matches!(op, "==" | "!=" | "<=" | ">=")
}
