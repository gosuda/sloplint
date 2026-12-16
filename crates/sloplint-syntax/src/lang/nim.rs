use sloplint_core::facts::{
    AmbientKind, Assertion, Barrel, FieldCopy, Handler, Import, Pos, WildcardArm,
};
use sloplint_core::role::CodeRole;
use tree_sitter::Node;

use crate::hooks::{
    CallHead, Cx, FunctionHead, LangHooks, ShadowKind, TypeHead, child_by_field, first_of_kind,
    has_child_kind, named_children, text,
};
use crate::spec::Role;

mod calls;
mod flow;
mod funcs;
pub(crate) mod imports;
mod items;
mod sleeps;

pub(crate) static TABLE: crate::lang::Table = &[
    ("proc_declaration", Role::Function),
    ("func_declaration", Role::Function),
    ("method_declaration", Role::Function),
    ("iterator_declaration", Role::Function),
    ("converter_declaration", Role::Function),
    ("template_declaration", Role::Function),
    ("macro_declaration", Role::Function),
    ("proc_expression", Role::Closure),
    ("func_expression", Role::Closure),
    ("iterator_expression", Role::Closure),
    ("do_block", Role::Closure),
    ("if", Role::If),
    ("when", Role::If),
    ("elif_branch", Role::ElseIf),
    ("case", Role::Match),
    ("else_branch", Role::MatchArm),
    ("while", Role::Loop),
    ("for", Role::Loop),
    ("except_branch", Role::Catch),
    ("call", Role::Call),
    ("generalized_string", Role::Call),
    ("dot_generic_call", Role::Call),
    ("var_section", Role::Decl),
    ("assignment", Role::Write),
    ("infix_expression", Role::Write),
    ("import_statement", Role::Import),
    ("import_from_statement", Role::Import),
    ("include_statement", Role::Import),
    ("export_statement", Role::Export),
    ("type_declaration", Role::TypeDef),
    ("comment", Role::Comment),
    ("documentation_comment", Role::Comment),
    ("block_comment", Role::Comment),
    ("block_documentation_comment", Role::Comment),
    ("return_statement", Role::Return),
    ("yield_statement", Role::Yield),
];

const COMMENT_KINDS: &[&str] = &[
    "comment",
    "documentation_comment",
    "block_comment",
    "block_documentation_comment",
];

const FUNCTION_KINDS: &[&str] = &[
    "proc_declaration",
    "func_declaration",
    "method_declaration",
    "iterator_declaration",
    "converter_declaration",
    "template_declaration",
    "macro_declaration",
    "proc_expression",
    "func_expression",
    "iterator_expression",
    "do_block",
];

const STRING_KINDS: &[&str] = &[
    "interpreted_string_literal",
    "raw_string_literal",
    "long_string_literal",
];

fn name_text<'s>(cx: &Cx<'_, 's>, name: Node<'_>) -> &'s str {
    let inner = if name.kind() == "exported_symbol" {
        name.named_child(0).unwrap_or(name)
    } else {
        name
    };
    text(cx, inner).trim_matches('`')
}

fn operator_text<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> Option<&'s str> {
    n.child_by_field_name("operator")
        .map(|operator| text(cx, operator))
}

fn declared_names<'t>(list: Node<'t>, out: &mut Vec<Node<'t>>) {
    for child in named_children(list) {
        match child.kind() {
            "symbol_declaration" => out.extend(
                child
                    .child_by_field_name("name")
                    .filter(|name| name.kind() != "blank_identifier"),
            ),
            "tuple_deconstruct_declaration" => declared_names(child, out),
            _ => {}
        }
    }
}

fn module_level<'t>(n: Node<'t>, kinds: &[&str], out: &mut Vec<Node<'t>>) {
    let mut pending = vec![n];
    while let Some(node) = pending.pop() {
        if kinds.contains(&node.kind()) {
            out.push(node);
        } else if !FUNCTION_KINDS.contains(&node.kind()) && node.kind() != "type_section" {
            let mut cursor = node.walk();
            pending.extend(node.named_children(&mut cursor));
        }
    }
}

pub(crate) struct NimHooks;

pub(crate) static HOOKS: NimHooks = NimHooks;

impl LangHooks for NimHooks {
    fn function<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>) -> Option<FunctionHead<'s>> {
        funcs::function_head(cx, n)
    }

    fn closure_as_function<'s>(
        &self,
        n: Node<'_>,
        _parent: Option<Node<'_>>,
        cx: &Cx<'_, 's>,
    ) -> Option<FunctionHead<'s>> {
        Some(funcs::closure_head(cx, n))
    }

    fn untyped_throws(&self, n: Node<'_>, cx: &Cx<'_, '_>) -> bool {
        funcs::untyped_throws(cx, n)
    }

    fn shadow_filter(&self) -> ShadowKind {
        ShadowKind::Decls
    }

    fn shadow_decl_kind(&self, kind: &str) -> bool {
        matches!(kind, "let_section" | "statement_list")
    }

    fn shadow_names<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>, out: &mut Vec<&'s str>) {
        let mut names = Vec::new();
        if n.kind() == "let_section" {
            items::section_names(n, &mut names);
        } else if let Some(parent) = cx.parent().filter(|parent| parent.kind() == "for")
            && let Some(targets) = child_by_field(parent, "left")
        {
            declared_names(targets, &mut names);
        }
        out.extend(names.into_iter().map(|name| name_text(cx, name)));
    }

    fn block_scoped_binds(&self) -> bool {
        true
    }

    fn decl_names<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>, out: &mut Vec<(&'s str, Pos)>) {
        items::decl_names(cx, n, out);
    }

    fn write_roots<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>, out: &mut Vec<(&'s str, Pos)>) {
        out.extend(items::write_root(cx, n));
    }

    fn call_marker(&self, n: Node<'_>, cx: &Cx<'_, '_>) -> Option<CodeRole> {
        if n.kind() != "call" {
            return None;
        }
        let mut function = child_by_field(n, "function")?;
        if function.kind() == "generalized_string" {
            function = child_by_field(function, "function")?;
        }
        if text(cx, function) != "runnableExamples" {
            return None;
        }
        let args = first_of_kind(n, &["argument_list"])?;
        has_child_kind(args, "statement_list").then_some(CodeRole::Example)
    }

    fn call<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>) -> Option<CallHead<'s>> {
        calls::call_head(cx, n)
    }

    fn imports<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>, out: &mut Vec<Import<'s>>) {
        imports::imports(cx, n, out);
    }

    fn barrel(&self, root: Node<'_>, cx: &Cx<'_, '_>) -> Option<Barrel> {
        imports::barrel(cx, root)
    }

    fn typedef<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>) -> Option<TypeHead<'s>> {
        items::typedef(cx, n)
    }

    fn match_arm(&self, n: Node<'_>, cx: &Cx<'_, '_>) -> Option<WildcardArm> {
        items::wildcard_arm(cx, n)
    }

    fn handler<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>) -> Option<Handler<'s>> {
        items::handler(cx, n)
    }

    fn struct_lit<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>) -> Option<FieldCopy<'s>> {
        calls::field_copy(cx, n)
    }

    fn ambient<'s>(
        &self,
        n: Node<'_>,
        cx: &Cx<'_, 's>,
        in_function: bool,
        out: &mut Vec<(AmbientKind, &'s str, Pos)>,
    ) {
        items::ambient(cx, n, in_function, out);
    }

    fn dynamic(&self, n: Node<'_>, cx: &Cx<'_, '_>) -> Option<&'static str> {
        calls::dynamic_symbol(cx, n)
    }

    fn assertion(&self, n: Node<'_>, cx: &Cx<'_, '_>) -> Option<Assertion> {
        calls::assertion(cx, n)
    }

    fn redundant_else(&self, n: Node<'_>, cx: &Cx<'_, '_>) -> Option<Pos> {
        flow::redundant_else(n, cx)
    }

    fn blocking_sleep(&self, n: Node<'_>, cx: &Cx<'_, '_>) -> Option<Pos> {
        sleeps::blocking_sleep(n, cx)
    }
}
