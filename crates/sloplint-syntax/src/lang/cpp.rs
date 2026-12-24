use sloplint_core::facts::{
    AmbientKind, AssertShape, Assertion, CallKind, FieldCopy, Handler, Import, Pos, Visibility,
    WildcardArm,
};
use tree_sitter::Node;

use crate::hooks::{
    CallHead, Container, Cx, FunctionHead, LangHooks, ShadowKind, TypeHead, child_by_field,
    first_named_child_matching, named_children, narrow, pos_of, preceding_comments, region_of,
    text,
};
use crate::lang::c_family::{
    self, CPP_DECLARATORS, bin_op, init_value, pair_source, plain_assert, root_of, sole_call, word,
};
use crate::spec::Role;
use sloplint_core::role::CodeRole;

mod calls;
pub(crate) mod funcs;
mod guarded;
mod handlers;
mod imports;
mod macro_locals;
mod modules;
mod scope;
mod sleeps;
mod types;

use macro_locals::push_cpp_piece_name;

pub(crate) static TABLE: crate::lang::Table = &[
    ("function_definition", Role::Function),
    ("guarded_function", Role::Function),
    // `TEST(...)`/`TEST_F(...)` bodies parse as `macro_braced_declaration`;
    // routing them here keeps the test-region hook alive (the hook returns
    // None for non-test macro names, so other braced decls are unaffected).
    ("macro_braced_declaration", Role::Function),
    ("lambda_expression", Role::Closure),
    ("if_statement", Role::If),
    ("else_clause", Role::ElseClause),
    ("switch_statement", Role::Match),
    ("for_statement", Role::Loop),
    ("for_range_loop", Role::Loop),
    ("qt_foreach_statement", Role::Loop),
    ("qt_foreach_assignment", Role::Write),
    ("while_statement", Role::Loop),
    ("do_statement", Role::Loop),
    ("catch_clause", Role::Catch),
    ("conditional_expression", Role::Ternary),
    ("call_expression", Role::Call),
    ("new_expression", Role::NewCall),
    ("declaration", Role::Decl),
    ("field_declaration", Role::Decl),
    ("assignment_expression", Role::Write),
    ("update_expression", Role::Write),
    ("translation_unit", Role::Import),
    ("preproc_include", Role::Import),
    ("using_declaration", Role::Import),
    ("namespace_alias_definition", Role::Import),
    ("class_specifier", Role::TypeDef),
    ("struct_specifier", Role::TypeDef),
    ("union_specifier", Role::TypeDef),
    ("guarded_class", Role::TypeDef),
    ("enum_specifier", Role::TypeDef),
    ("type_definition", Role::TypeDef),
    ("alias_declaration", Role::TypeDef),
    ("comment", Role::Comment),
    ("case_statement", Role::MatchArm),
    ("initializer_list", Role::StructLit),
    ("field_expression", Role::Member),
    ("subscript_expression", Role::Subscript),
    ("preproc_def", Role::Global),
    ("preproc_function_def", Role::Global),
    ("static_assert_declaration", Role::Assert),
];
pub(crate) struct CppHooks;
pub(crate) static HOOKS: CppHooks = CppHooks;
impl LangHooks for CppHooks {
    fn redundant_else(&self, n: Node<'_>, cx: &Cx<'_, '_>) -> Option<Pos> {
        c_family::flow::redundant_else(n, cx)
    }

    fn blocking_sleep(&self, n: Node<'_>, cx: &Cx<'_, '_>) -> Option<Pos> {
        sleeps::blocking_sleep(n, cx)
    }

    fn function_symbols<'s>(
        &self,
        root: Node<'_>,
        cx: &Cx<'_, 's>,
        functions: &[sloplint_core::facts::Function<'s>],
        _references: Vec<sloplint_core::facts::FunctionReference<'s>>,
    ) -> sloplint_core::facts::FunctionSymbols<'s> {
        funcs::function_bindings(cx, root, functions)
    }

    fn type_module(
        &self,
        root: Node<'_>,
        cx: &Cx<'_, '_>,
    ) -> Option<sloplint_core::facts::TypeModule> {
        modules::type_module(cx, root)
    }

    fn shadow_filter(&self) -> ShadowKind {
        ShadowKind::DeclsAndBinds
    }

    fn function<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>) -> Option<FunctionHead<'s>> {
        if n.kind() == "macro_braced_declaration" {
            let name_node = child_by_field(n, "name")?;
            let name = text(cx, name_node);
            if !matches!(name, "TEST" | "TEST_F" | "TEST_P" | "TEST_CASE") {
                return None;
            }
            let (doc, doc_pos) = preceding_comments(cx, n, &["comment"], &[]);
            let body = named_children(n)
                .into_iter()
                .find(|child| child.kind() == "field_declaration_list");
            return Some(FunctionHead {
                shadow_params: Vec::new(),
                name,
                name_pos: pos_of(name_node),
                visibility: Visibility::Private,
                signature_forced: false,
                entry_point: false,
                in_test: true,
                is_overload: false,
                is_deprecated: false,
                is_decorated: false,
                is_trait_item: false,
                region: Some(region_of(cx.src, n, CodeRole::Test)),
                receiver: None,
                params: Vec::new(),
                return_type: None,
                missing_annotations: Vec::new(),
                doc,
                doc_pos,
                sole_call: body.and_then(sole_call),
            });
        }
        let (specifiers, outer, body) = if n.kind() == "guarded_function" {
            let (arm, decl) = guarded::signature(cx, n)?;
            let body = first_named_child_matching(n, &["compound_statement"])?;
            (arm, decl, body)
        } else {
            (
                n,
                child_by_field(n, "declarator")?,
                child_by_field(n, "body")?,
            )
        };
        let (name_node, Some(fd)) = funcs::declarator_parts(outer)? else {
            return None;
        };
        let header = cx
            .parent()
            .filter(|p| p.kind() == "template_declaration")
            .unwrap_or(n);
        let (doc, doc_pos) = preceding_comments(cx, header, &["comment"], &[]);
        let qualified = funcs::qualified_function(cx, fd);
        let name_node = qualified.as_ref().map_or(name_node, |found| found.name);
        let name = text(cx, name_node);
        let slot = qualified
            .as_ref()
            .and_then(|found| found.class)
            .and_then(|class| class.get(funcs::member_key(cx, name_node)))
            .and_then(|overloads| funcs::overload_member(cx, overloads, fd));
        let list = funcs::member_list(cx, n);
        let public = funcs::is_public(cx, specifiers, fd, list, slot);
        let test_macro = matches!(name, "TEST" | "TEST_F" | "TEST_P" | "TEST_CASE");
        let entry = name == "main"
            && name_node.kind() == "identifier"
            && qualified.is_none()
            && list.is_none()
            && !c_family::in_function(cx)
            && !word(cx, specifiers, &["storage_class_specifier"], &["static"]);
        Some(FunctionHead {
            shadow_params: Vec::new(),
            name,
            name_pos: pos_of(name_node),
            visibility: if public {
                Visibility::Exported
            } else {
                Visibility::Private
            },
            signature_forced: matches!(name_node.kind(), "operator_name" | "operator_cast_name")
                || funcs::is_bound(specifiers, fd)
                || slot.is_some_and(|found| found.forced),
            entry_point: entry,
            in_test: test_macro,
            is_overload: false,
            is_deprecated: false,
            is_decorated: false,
            is_trait_item: false,
            region: test_macro.then(|| region_of(cx.src, n, CodeRole::Test)),
            receiver: None,
            params: c_family::params(
                cx,
                fd,
                &CPP_DECLARATORS,
                &["parameter_declaration", "optional_parameter_declaration"],
            ),
            return_type: funcs::return_type(cx, specifiers, fd),
            missing_annotations: Vec::new(),
            doc,
            doc_pos,
            sole_call: sole_call(body),
        })
    }
    fn closure_as_function<'s>(
        &self,
        n: Node<'_>,
        _parent: Option<Node<'_>>,
        cx: &Cx<'_, 's>,
    ) -> Option<FunctionHead<'s>> {
        if n.kind() != "lambda_expression" {
            return None;
        }
        let body = child_by_field(n, "body");
        let mut params = Vec::new();
        if let Some(declarator) = child_by_field(n, "declarator") {
            params = c_family::params(
                cx,
                declarator,
                &CPP_DECLARATORS,
                &["parameter_declaration", "optional_parameter_declaration"],
            );
        }
        Some(FunctionHead {
            shadow_params: Vec::new(),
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
            params,
            receiver: None,
            return_type: None,
            missing_annotations: Vec::new(),
            doc: Vec::new(),
            doc_pos: None,
            sole_call: body.and_then(c_family::sole_call),
        })
    }
    fn decl_names<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>, out: &mut Vec<(&'s str, Pos)>) {
        if n.kind() == "identifier" || n.kind() == "field_identifier" {
            push_cpp_piece_name(n, cx, out);
        }
    }
    fn decl_visible_in_initializer(&self) -> bool {
        false
    }
    fn decl_piece(&self, kind: &str) -> bool {
        matches!(kind, "identifier" | "field_identifier")
    }
    fn block_scoped_decls(&self) -> bool {
        true
    }
    fn decl_scope_parent(&self, depth: usize, node: Node<'_>, _cx: &Cx<'_, '_>) -> usize {
        match node.kind() {
            "for_range_loop" | "qt_foreach_body" | "catch_clause" => depth,
            "declaration" => scope::statement_scope(depth, node),
            _ => depth.saturating_sub(1),
        }
    }
    fn shadow_decl_kind(&self, kind: &str) -> bool {
        matches!(kind, "for_range_loop" | "qt_foreach_body" | "catch_clause")
    }
    fn shadow_names<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>, out: &mut Vec<&'s str>) {
        match n.kind() {
            "for_range_loop" => scope::range_names(cx, n, out),
            "qt_foreach_body" => {
                if let Some(parent) = cx.parent_of(n) {
                    scope::range_names(cx, parent, out);
                }
            }
            "catch_clause" => {
                if let Some(name) = handlers::catch_binding(cx, n) {
                    out.push(name);
                }
            }
            _ => {}
        }
    }
    fn write_roots<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>, out: &mut Vec<(&'s str, Pos)>) {
        let target = match n.kind() {
            "assignment_expression" | "qt_foreach_assignment" => child_by_field(n, "left"),
            "update_expression" => child_by_field(n, "argument"),
            _ => None,
        };
        if let Some(root) = target.and_then(|t| root_of(cx, t)) {
            out.push(root);
        }
    }
    fn call<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>) -> Option<CallHead<'s>> {
        match n.kind() {
            "call_expression" => {
                let func = child_by_field(n, "function")?;
                let args_node = child_by_field(n, "arguments")?;
                Some(CallHead {
                    callee: calls::callee_text(cx, func),
                    kind: CallKind::Plain,
                    callee_root: calls::callee_root(cx, func),
                    is_simple_path: calls::is_simple_path(func),
                    initializes_binding: init_value(cx, n),
                    args: calls::call_args(cx, args_node),
                })
            }
            "new_expression" => {
                let ty = child_by_field(n, "type")?;
                let args = child_by_field(n, "arguments")
                    .map(|a| calls::call_args(cx, a))
                    .unwrap_or_default();
                Some(CallHead {
                    callee: text(cx, ty),
                    kind: CallKind::New,
                    callee_root: None,
                    is_simple_path: calls::is_simple_path(ty),
                    initializes_binding: init_value(cx, n),
                    args,
                })
            }
            _ => None,
        }
    }
    fn imports<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>, out: &mut Vec<Import<'s>>) {
        match n.kind() {
            "translation_unit" => modules::push_modules(cx, n, out),
            "preproc_include" => imports::push_include(cx, n, out),
            "using_declaration" => imports::push_using(cx, n, out),
            "namespace_alias_definition" => {
                let _ = imports::push_alias(cx, n, out);
            }
            _ => {}
        }
    }
    fn typedef<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>) -> Option<TypeHead<'s>> {
        match n.kind() {
            "class_specifier" | "struct_specifier" => types::class_typedef(cx, n),
            "guarded_class" => types::guarded_class_typedef(cx, n),
            "union_specifier" | "enum_specifier" => types::named_typedef(cx, n),
            "type_definition" => types::alias_typedef(cx, n),
            "alias_declaration" => types::named_typedef(cx, n),
            _ => None,
        }
    }
    fn container(&self, n: Node<'_>, cx: &Cx<'_, '_>) -> Option<Container> {
        let outer = match n.kind() {
            "function_definition" => child_by_field(n, "declarator")?,
            "guarded_function" => guarded::first_arm(n)?.1,
            _ => return None,
        };
        let (_, fd) = funcs::declarator_parts(outer)?;
        funcs::qualified_function(cx, fd?)?.class?;
        Some(Container::Class {
            exported: true,
            implements: false,
        })
    }
    fn match_arm(&self, n: Node<'_>, cx: &Cx<'_, '_>) -> Option<WildcardArm> {
        if child_by_field(n, "value").is_some() {
            return None;
        }
        let (scrutinee, variant_count, enum_like) = handlers::wildcard_info(cx);
        Some(WildcardArm {
            pos: pos_of(n),
            enum_like,
            scrutinee,
            variant_count,
            has_nullable_ctor: false,
        })
    }
    fn handler<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>) -> Option<Handler<'s>> {
        if n.kind() != "catch_clause" {
            return None;
        }
        let bound = handlers::catch_binding(cx, n);
        let body = child_by_field(n, "body")?;
        let mut stmts = Vec::new();
        for stmt in named_children(body) {
            if stmt.kind() == "comment" {
                continue;
            }
            stmts.push(handlers::catch_stmt(cx, stmt, bound));
        }
        Some(Handler {
            pos: pos_of(n),
            stmts,
            has_else: false,
            try_imports_only: false,
            in_cleanup: false,
        })
    }
    fn struct_lit<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>) -> Option<FieldCopy<'s>> {
        if n.kind() != "initializer_list" {
            return None;
        }
        let kids: Vec<Node<'_>> = named_children(n)
            .into_iter()
            .filter(|c| c.kind() != "comment")
            .collect();
        if kids.is_empty() {
            return None;
        }
        let mut source: Option<&'s str> = None;
        let mut consistent = true;
        for c in &kids {
            match pair_source(cx, *c) {
                Some(found) if source.is_none() => source = Some(found),
                Some(found) if source.is_some_and(|prev| prev == found) => {}
                _ => {
                    consistent = false;
                    break;
                }
            }
        }
        Some(FieldCopy {
            pos: pos_of(n),
            fields: narrow(kids.len()),
            source: consistent.then_some(source).flatten(),
        })
    }
    fn ambient<'s>(
        &self,
        n: Node<'_>,
        cx: &Cx<'_, 's>,
        in_function: bool,
        out: &mut Vec<(AmbientKind, &'s str, Pos)>,
    ) {
        match n.kind() {
            "declaration" if !in_function => handlers::global_ambient(cx, n, out),
            "assignment_expression" | "update_expression" => {
                handlers::write_ambient(cx, n, in_function, out)
            }
            "call_expression" => handlers::env_ambient(cx, n, out),
            _ => {}
        }
    }
    fn dynamic(&self, n: Node<'_>, cx: &Cx<'_, '_>) -> Option<&'static str> {
        match n.kind() {
            "preproc_def" | "preproc_function_def" => {
                let value = child_by_field(n, "value")?;
                text(cx, value)
                    .contains("##")
                    .then_some("token-pasting macro")
            }
            "call_expression" => c_family::lookup::runtime_symbol(cx, n),
            _ => None,
        }
    }
    fn assertion(&self, n: Node<'_>, cx: &Cx<'_, '_>) -> Option<Assertion> {
        if n.kind() == "static_assert_declaration" {
            let has_message = child_by_field(n, "message").is_some();
            let condition = child_by_field(n, "condition").filter(|c| {
                c.kind() == "binary_expression"
                    && bin_op(cx, *c).is_some_and(|op| op == "==" || op == "!=")
            });
            return Some(Assertion {
                pos: pos_of(n),
                has_message,
                comparison: condition.is_some(),
                shape: if condition.is_some() {
                    AssertShape::TopEqNe
                } else {
                    AssertShape::Other
                },
                in_typecheck: false,
                value_is_bool_literal: false,
            });
        }
        if n.kind() != "call_expression" {
            return None;
        }
        let func = child_by_field(n, "function")?;
        let callee = calls::callee_text(cx, func);
        if callee == "assert" {
            return Some(plain_assert(cx, n));
        }
        if callee.starts_with("ASSERT_") || callee.starts_with("EXPECT_") {
            return Some(calls::gtest_assert(cx, n, callee));
        }
        matches!(
            callee,
            "REQUIRE" | "CHECK" | "REQUIRE_FALSE" | "CHECK_FALSE"
        )
        .then(|| calls::catch2_assert(cx, n))
    }
}
