use sloplint_core::facts::{
    AmbientKind, Assertion, FieldCopy, Handler, Import, Pos, Visibility, WildcardArm,
};
use sloplint_core::role::CodeRole;
use tree_sitter::Node;

use crate::hooks::{
    CallHead, Container, Cx, FunctionHead, LangHooks, ShadowKind, TypeHead, named_children, text,
};
use crate::spec::Role;

mod barrel;
mod calls;
mod flow;
mod funcs;
mod items;
mod sleeps;

pub(crate) static TABLE: &[(&str, Role)] = &[
    ("function_declaration", Role::Function),
    ("secondary_constructor", Role::Function),
    ("primary_constructor", Role::Function),
    ("lambda_literal", Role::Closure),
    ("anonymous_function", Role::Closure),
    ("if_expression", Role::If),
    ("when_expression", Role::Match),
    ("for_statement", Role::Loop),
    ("while_statement", Role::Loop),
    ("do_while_statement", Role::Loop),
    ("catch_block", Role::Catch),
    ("call_expression", Role::Call),
    ("property_declaration", Role::Decl),
    ("assignment", Role::Write),
    ("unary_expression", Role::Write),
    ("import", Role::Import),
    ("class_declaration", Role::TypeDef),
    ("object_declaration", Role::TypeDef),
    ("object_literal", Role::Impl),
    ("type_alias", Role::TypeDef),
    ("line_comment", Role::Comment),
    ("block_comment", Role::Comment),
    ("when_entry", Role::MatchArm),
];

pub(crate) static HOOKS: KotlinHooks = KotlinHooks;

pub(crate) struct KotlinHooks;

pub(crate) const COMMENTS: &[&str] = &["line_comment", "block_comment"];
pub(crate) const TEST_ANNOTATIONS: &[&str] = &[
    "Test",
    "ParameterizedTest",
    "RepeatedTest",
    "TestFactory",
    "TestTemplate",
];
pub(crate) const TYPE_KINDS: &[&str] = &[
    "user_type",
    "nullable_type",
    "function_type",
    "non_nullable_type",
    "parenthesized_type",
    "dynamic",
];
pub(crate) const REFLECTION: &[&str] = &[
    "getMethod",
    "getDeclaredMethod",
    "getField",
    "getDeclaredField",
    "getConstructor",
    "getDeclaredConstructor",
];

fn children_of(n: Node<'_>) -> Vec<Node<'_>> {
    (0..n.child_count()).filter_map(|i| n.child(i)).collect()
}

pub(crate) fn code_children(n: Node<'_>) -> Vec<Node<'_>> {
    named_children(n)
        .into_iter()
        .filter(|child| child.kind() != "line_comment" && child.kind() != "block_comment")
        .collect()
}

pub(crate) fn first_code(n: Node<'_>) -> Option<Node<'_>> {
    crate::hooks::find_named_child(n, |child| {
        child.kind() != "line_comment" && child.kind() != "block_comment"
    })
}

struct Modifiers {
    visibility: Visibility,
    protected: bool,
    is_abstract: bool,
    is_override: bool,
    is_decorated: bool,
    is_deprecated: bool,
    jvm_static: bool,
    role: Option<CodeRole>,
}

impl Modifiers {
    fn add_annotations(&mut self, cx: &Cx<'_, '_>, annotation: Node<'_>) {
        self.is_decorated = true;
        let mut cursor = annotation.walk();
        let names = annotation.named_children(&mut cursor).filter_map(|entry| {
            let ty = match entry.kind() {
                "user_type" => entry,
                "constructor_invocation" => crate::hooks::first_of_kind(entry, &["user_type"])?,
                _ => return None,
            };
            crate::hooks::rfind_named_child(ty, |part| part.kind() == "identifier")
        });
        for name in names {
            match text(cx, name) {
                "Deprecated" => self.is_deprecated = true,
                "JvmStatic" => self.jvm_static = true,
                "Benchmark" if self.role.is_none() => self.role = Some(CodeRole::Bench),
                name if TEST_ANNOTATIONS.contains(&name) => self.role = Some(CodeRole::Test),
                _ => {}
            }
        }
    }
}

fn modifiers_of(cx: &Cx<'_, '_>, n: Node<'_>) -> Modifiers {
    let mut result = Modifiers {
        visibility: Visibility::Exported,
        protected: false,
        is_abstract: false,
        is_override: false,
        is_decorated: false,
        is_deprecated: false,
        jvm_static: false,
        role: None,
    };
    let groups = (0..n.child_count())
        .filter_map(|i| n.child(i))
        .take_while(|child| {
            matches!(child.kind(), "modifiers" | "context_parameters") || is_comment(*child)
        })
        .filter(|child| child.kind() == "modifiers");
    for group in groups {
        for part in (0..group.child_count()).filter_map(|i| group.child(i)) {
            match (part.kind(), text(cx, part)) {
                ("visibility_modifier", "private") => result.visibility = Visibility::Private,
                ("visibility_modifier", "internal") => {
                    result.visibility =
                        stricter_visibility(result.visibility, Visibility::Restricted);
                }
                ("visibility_modifier", "protected") => result.protected = true,
                ("inheritance_modifier", "abstract") => result.is_abstract = true,
                ("member_modifier", "override") => result.is_override = true,
                ("annotation", _)
                    if matches!(
                        n.kind(),
                        "function_declaration" | "primary_constructor" | "secondary_constructor"
                    ) =>
                {
                    result.add_annotations(cx, part);
                }
                _ => {}
            }
        }
    }
    result
}

pub(crate) fn type_after_colon(n: Node<'_>) -> Option<Node<'_>> {
    let mut seen_colon = false;
    for child in children_of(n) {
        if child.kind() == ":" {
            seen_colon = true;
        } else if seen_colon && TYPE_KINDS.contains(&child.kind()) {
            return Some(child);
        }
    }
    None
}

pub(crate) fn is_comment(n: Node<'_>) -> bool {
    matches!(n.kind(), "line_comment" | "block_comment")
}

pub(crate) fn previous_code_sibling(n: Node<'_>) -> Option<Node<'_>> {
    let mut previous = n.prev_sibling();
    while let Some(sibling) = previous {
        if !matches!(sibling.kind(), ";" | "line_comment" | "block_comment") {
            return Some(sibling);
        }
        previous = sibling.prev_sibling();
    }
    None
}

pub(crate) fn stricter_visibility(first: Visibility, second: Visibility) -> Visibility {
    match (first, second) {
        (Visibility::Private, _) | (_, Visibility::Private) => Visibility::Private,
        (Visibility::Restricted, _) | (_, Visibility::Restricted) => Visibility::Restricted,
        _ => Visibility::Exported,
    }
}

impl LangHooks for KotlinHooks {
    fn type_module(
        &self,
        root: Node<'_>,
        cx: &Cx<'_, '_>,
    ) -> Option<sloplint_core::facts::TypeModule> {
        barrel::type_module(cx, root)
    }

    fn shadow_filter(&self) -> ShadowKind {
        ShadowKind::DeclsAndBinds
    }

    fn function<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>) -> Option<FunctionHead<'s>> {
        funcs::function_head(cx, n)
    }

    fn closure_as_function<'s>(
        &self,
        n: Node<'_>,
        parent: Option<Node<'_>>,
        cx: &Cx<'_, 's>,
    ) -> Option<FunctionHead<'s>> {
        let _ = parent;
        funcs::closure_head(cx, n)
    }

    fn block_scoped_decls(&self) -> bool {
        true
    }

    fn decl_scope_parent(&self, depth: usize, node: Node<'_>, cx: &Cx<'_, '_>) -> usize {
        let _ = cx;
        if matches!(node.kind(), "for_statement" | "when_expression") {
            return depth;
        }
        depth.saturating_sub(1)
    }

    fn shadow_decl_kind(&self, kind: &str) -> bool {
        matches!(kind, "for_statement" | "when_expression")
    }

    fn shadow_names<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>, out: &mut Vec<&'s str>) {
        items::shadow_names(cx, n, out);
    }

    fn is_else_if(&self, n: Node<'_>, parent: Option<Node<'_>>) -> bool {
        items::is_else_if(n, parent)
    }

    fn decl_names<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>, out: &mut Vec<(&'s str, Pos)>) {
        items::decl_names(cx, n, out);
    }

    fn write_roots<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>, out: &mut Vec<(&'s str, Pos)>) {
        items::write_targets(cx, n, out);
    }

    fn call<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>) -> Option<CallHead<'s>> {
        calls::call_head(cx, n)
    }

    fn imports<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>, out: &mut Vec<Import<'s>>) {
        if n.kind() == "import" {
            out.extend(items::import_fact(cx, n));
        }
    }
    fn typedef<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>) -> Option<TypeHead<'s>> {
        items::typedef_head(cx, n)
    }

    fn container(&self, n: Node<'_>, _cx: &Cx<'_, '_>) -> Option<Container> {
        (n.kind() == "object_literal").then_some(Container::Class {
            exported: false,
            implements: false,
        })
    }

    fn match_arm(&self, n: Node<'_>, cx: &Cx<'_, '_>) -> Option<WildcardArm> {
        items::match_arm(cx, n)
    }

    fn handler<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>) -> Option<Handler<'s>> {
        items::handler_site(cx, n)
    }

    fn struct_lit<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>) -> Option<FieldCopy<'s>> {
        calls::struct_copy(cx, n)
    }

    fn ambient<'s>(
        &self,
        n: Node<'_>,
        cx: &Cx<'_, 's>,
        _in_function: bool,
        out: &mut Vec<(AmbientKind, &'s str, Pos)>,
    ) {
        items::ambient_sites(cx, n, out);
    }

    fn dynamic(&self, n: Node<'_>, cx: &Cx<'_, '_>) -> Option<&'static str> {
        calls::dynamic_site(cx, n)
    }

    fn assertion(&self, n: Node<'_>, cx: &Cx<'_, '_>) -> Option<Assertion> {
        calls::assertion_site(cx, n)
    }

    fn redundant_else(&self, n: Node<'_>, cx: &Cx<'_, '_>) -> Option<Pos> {
        flow::redundant_else(n, cx)
    }

    fn blocking_sleep(&self, n: Node<'_>, cx: &Cx<'_, '_>) -> Option<Pos> {
        sleeps::blocking_sleep(n, cx)
    }
}
