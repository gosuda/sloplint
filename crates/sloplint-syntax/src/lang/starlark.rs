use std::borrow::Cow;
use std::collections::HashMap;

use sloplint_core::facts::{
    AmbientKind, AssertShape, Assertion, Barrel, CallKind, FieldCopy, Import, ImportKind,
    ImportScope, Param, Pos, PrimitiveKind, Visibility,
};
use tree_sitter::Node;

use crate::hooks::{
    CallHead, Cx, FunctionHead, LangHooks, child_by_field, count_named_child, find_named_child,
    first_named_child_matching, ident_root, named_children, narrow, pos_of, preceding_comments,
    rfind_named_child, text, trimmed,
};
use crate::spec::Role;

mod ambient;
mod shapes;

use shapes::{argument_nodes, call_args, is_static_name, name_from_literal_loop};

pub(crate) struct StarlarkHooks;

pub(crate) static TABLE: crate::lang::Table = &[
    ("function_definition", Role::Function),
    ("lambda", Role::Closure),
    ("if_statement", Role::If),
    ("elif_clause", Role::ElseIf),
    ("for_statement", Role::Loop),
    ("while_statement", Role::Loop),
    ("conditional_expression", Role::Ternary),
    ("call", Role::Call),
    ("type_alias_statement", Role::Bind),
    ("assignment", Role::Bind),
    ("augmented_assignment", Role::Write),
    ("comment", Role::Comment),
    ("assert_statement", Role::Assert),
];

pub(crate) static HOOKS: StarlarkHooks = StarlarkHooks;

const COMMENT_KINDS: &[&str] = &["comment"];

impl LangHooks for StarlarkHooks {
    fn function<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>) -> Option<FunctionHead<'s>> {
        let name_node = child_by_field(n, "name")?;
        let body = child_by_field(n, "body");
        let (mut doc, comment_pos) = preceding_comments(cx, n, COMMENT_KINDS, &[]);
        let docstring = body
            .and_then(docstring_statement)
            .and_then(|s| s.named_child(0));
        let doc_pos = match (comment_pos, docstring) {
            (Some(comment), Some(string)) => Some(comment.min(pos_of(string))),
            (comment, string) => comment.or(string.map(pos_of)),
        };
        doc.extend(docstring.map(|string| trimmed(cx, string)));
        let name = trimmed(cx, name_node);
        Some(FunctionHead {
            shadow_params: Vec::new(),
            name,
            name_pos: pos_of(name_node),
            visibility: starlark_visibility(cx, name),
            signature_forced: false,
            entry_point: false,
            in_test: is_starlark_test_path(cx.path),
            is_overload: false,
            is_deprecated: false,
            is_decorated: false,
            is_trait_item: false,
            region: None,
            receiver: None,
            params: params(cx, n),
            return_type: child_by_field(n, "return_type").map(|ty| trimmed(cx, ty)),
            missing_annotations: Vec::new(),
            doc,
            doc_pos,
            sole_call: sole_call(body),
        })
    }

    fn is_else_if(&self, _n: Node<'_>, _parent: Option<Node<'_>>) -> bool {
        false
    }

    fn redundant_else(&self, n: Node<'_>, _cx: &Cx<'_, '_>) -> Option<Pos> {
        starlark_redundant_else(n)
    }

    fn decl_names<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>, out: &mut Vec<(&'s str, Pos)>) {
        let Some(left) = child_by_field(n, "left") else {
            return;
        };
        if n.kind() == "type_alias_statement" {
            let head = first_named_child_matching(left, &["generic_type"]).unwrap_or(left);
            if let Some(name) = first_named_child_matching(head, &["identifier"]) {
                out.push((text(cx, name), pos_of(name)));
            }
            return;
        }
        collect_identifiers(cx, left, out);
    }

    fn write_roots<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>, out: &mut Vec<(&'s str, Pos)>) {
        match n.kind() {
            "augmented_assignment" => out.extend(
                child_by_field(n, "left")
                    .and_then(|left| ident_root(cx, left, &["object", "value"])),
            ),
            "assignment" => {
                let targets =
                    child_by_field(n, "left").map_or_else(Vec::new, ambient::write_targets);
                out.extend(
                    targets
                        .into_iter()
                        .filter_map(|target| ident_root(cx, target, &["object", "value"])),
                );
            }
            _ => {}
        }
    }

    fn ambient_bind(&self) -> bool {
        true
    }

    fn ambient<'s>(
        &self,
        n: Node<'_>,
        cx: &Cx<'_, 's>,
        in_function: bool,
        out: &mut Vec<(AmbientKind, &'s str, Pos)>,
    ) {
        ambient::emit(cx, n, in_function, out);
    }

    fn binds_flow_targets(&self, kind: &str) -> bool {
        kind == "for_statement"
    }

    fn call<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>) -> Option<CallHead<'s>> {
        let callee = child_by_field(n, "function")?;
        Some(CallHead {
            callee: starlark_callee(cx, callee),
            kind: CallKind::Plain,
            callee_root: starlark_callee_root(cx, callee),
            is_simple_path: starlark_is_simple_path(callee),
            initializes_binding: starlark_initializes_binding(cx, n),
            args: call_args(cx, n),
        })
    }

    fn imports<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>, out: &mut Vec<Import<'s>>) {
        if !is_top_level_statement(cx) {
            return;
        }
        let Some((module, arguments)) = load_parts(cx, n) else {
            return;
        };
        let pos = pos_of(n);
        let start = out.len();
        out.extend(arguments.filter_map(|argument| symbol_import(cx, module, argument, pos)));
        if out.len() == start {
            out.push(Import {
                pos,
                module: Cow::Borrowed(module),
                name: module,
                alias: None,
                kind: ImportKind::SideEffect,
                scope: ImportScope::Module,
                in_test: false,
                is_reexport: false,
                external_root: starlark_external_root(module),
            });
        }
    }

    fn barrel(&self, root: Node<'_>, cx: &Cx<'_, '_>) -> Option<Barrel> {
        if !cx.path.ends_with(".bzl") {
            return None;
        }
        let mut loaded = HashMap::new();
        let mut modules = Vec::new();
        for statement in named_children(root) {
            if is_comment(statement.kind()) || is_docstring_statement(statement) {
                continue;
            }
            if statement.kind() != "expression_statement" || statement.named_child_count() != 1 {
                return None;
            }
            let expression = statement.named_child(0)?;
            if let Some((module, arguments)) = load_parts(cx, expression) {
                for argument in arguments {
                    let (name, alias) = load_symbol(cx, argument)?;
                    loaded.insert(alias.unwrap_or(name), module);
                }
                continue;
            }
            if expression.kind() != "assignment" {
                return None;
            }
            let public = child_by_field(expression, "left").filter(|n| n.kind() == "identifier")?;
            let private =
                child_by_field(expression, "right").filter(|n| n.kind() == "identifier")?;
            let (public, private) = (text(cx, public), text(cx, private));
            if public.starts_with('_') || !private.starts_with('_') {
                return None;
            }
            let module = *loaded.get(private)?;
            if !modules.contains(&module) {
                modules.push(module);
            }
        }
        if modules.is_empty() {
            return None;
        }
        let targets = modules
            .into_iter()
            .map(|module| main_repo_path(module).into_iter().collect())
            .collect();
        Some(Barrel { targets })
    }

    fn struct_lit<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>) -> Option<FieldCopy<'s>> {
        if trimmed(cx, child_by_field(n, "function")?) != "struct" {
            return None;
        }
        let arguments = argument_nodes(n);
        if arguments.is_empty() || arguments.iter().any(|a| a.kind() != "keyword_argument") {
            return None;
        }
        let sources: Option<Vec<&'s str>> =
            arguments.iter().map(|a| keyword_source(cx, *a)).collect();
        let source = sources.and_then(|list| {
            let first = *list.first()?;
            list.iter().all(|s| *s == first).then_some(first)
        });
        Some(FieldCopy {
            pos: pos_of(n),
            fields: narrow(arguments.len()),
            source,
        })
    }

    fn dynamic(&self, n: Node<'_>, cx: &Cx<'_, '_>) -> Option<&'static str> {
        let callee = trimmed(cx, child_by_field(n, "function")?);
        if !matches!(callee, "getattr" | "hasattr")
            || super::python::builtins::shadowed(cx, n, callee)
        {
            return None;
        }
        let arguments = child_by_field(n, "arguments")?;
        let mut cursor = arguments.walk();
        let second = arguments
            .named_children(&mut cursor)
            .filter(|child| !is_comment(child.kind()))
            .nth(1)?;
        if is_static_name(second) {
            return None;
        }
        if second.kind() == "identifier" && name_from_literal_loop(cx, second) {
            return None;
        }
        match callee {
            "getattr" => Some("getattr() with computed name"),
            "hasattr" => Some("hasattr() with computed name"),
            _ => None,
        }
    }

    fn assertion(&self, n: Node<'_>, _cx: &Cx<'_, '_>) -> Option<Assertion> {
        if n.kind() != "assert_statement" {
            return None;
        }
        let first = find_named_child(n, |c| !matches!(c.kind(), "assert_keyword" | "comment"));
        let comparison = first.is_some_and(|found| found.kind() == "comparison_operator");
        let shape = if comparison {
            if first.is_some_and(has_equality_operator) {
                AssertShape::TopEqNe
            } else {
                AssertShape::Other
            }
        } else if first.is_some_and(|found| found.kind() == "identifier") {
            AssertShape::BareName
        } else {
            AssertShape::Other
        };
        Some(Assertion {
            pos: pos_of(n),
            has_message: count_named_child(n, |c| {
                !matches!(c.kind(), "assert_keyword" | "comment")
            }) >= 2,
            comparison,
            shape,
            in_typecheck: false,
            value_is_bool_literal: false,
        })
    }
}

fn has_equality_operator(node: Node<'_>) -> bool {
    let mut cursor = node.walk();
    node.children(&mut cursor)
        .any(|child| matches!(child.kind(), "==" | "!="))
}

fn starlark_redundant_else(n: Node<'_>) -> Option<Pos> {
    if n.kind() != "if_statement" {
        return None;
    }
    let alternative = child_by_field(n, "alternative")?;
    if alternative.kind() != "else_clause" {
        return None;
    }
    let consequence = child_by_field(n, "consequence")?;
    let last = rfind_named_child(consequence, |c| !is_comment(c.kind()))?;
    if !matches!(
        last.kind(),
        "return_statement" | "break_statement" | "continue_statement"
    ) {
        return None;
    }
    let body = child_by_field(alternative, "body")?;
    find_named_child(body, |c| !is_comment(c.kind()))?;
    Some(pos_of(alternative))
}

fn is_comment(kind: &str) -> bool {
    kind == "comment"
}

fn is_docstring_statement(statement: Node<'_>) -> bool {
    statement.kind() == "expression_statement"
        && statement.named_child_count() == 1
        && statement
            .named_child(0)
            .is_some_and(|child| child.kind() == "string")
}

fn docstring_statement(body: Node<'_>) -> Option<Node<'_>> {
    find_named_child(body, |c| !is_comment(c.kind())).filter(|c| is_docstring_statement(*c))
}

fn sole_call(body: Option<Node<'_>>) -> Option<usize> {
    let body = body?;
    let count = u32::try_from(body.named_child_count()).unwrap_or(u32::MAX);
    let mut statements = (0..count)
        .filter_map(|i| body.named_child(i))
        .filter(|c| !is_comment(c.kind()));
    let first = statements.next()?;
    let only = if is_docstring_statement(first) {
        statements.next()?
    } else {
        first
    };
    if statements.next().is_some() {
        return None;
    }
    let call = match only.kind() {
        "return_statement" | "expression_statement" => only.named_child(0)?,
        _ => return None,
    };
    (call.kind() == "call").then(|| call.id())
}

fn params<'s>(cx: &Cx<'_, 's>, func: Node<'_>) -> Vec<Param<'s>> {
    child_by_field(func, "parameters").map_or_else(Vec::new, |list| {
        let mut out = Vec::new();
        let mut keyword_only = false;
        for parameter in named_children(list) {
            if parameter.kind() == "keyword_separator" {
                keyword_only = true;
                continue;
            }
            if parameter.kind() == "positional_separator" {
                keyword_only = false;
                continue;
            }
            if let Some(param) = param_of(cx, parameter, keyword_only) {
                keyword_only |= param.is_variadic;
                out.push(param);
            }
        }
        out
    })
}

fn param_of<'s>(cx: &Cx<'_, 's>, parameter: Node<'_>, keyword_only: bool) -> Option<Param<'s>> {
    let pattern = match parameter.kind() {
        "identifier" | "list_splat_pattern" | "dictionary_splat_pattern" => parameter,
        "typed_parameter" => first_named_child_matching(
            parameter,
            &[
                "identifier",
                "list_splat_pattern",
                "dictionary_splat_pattern",
            ],
        )?,
        "default_parameter" | "typed_default_parameter" => child_by_field(parameter, "name")?,
        _ => return None,
    };
    let (name, is_variadic) = match pattern.kind() {
        "list_splat_pattern" | "dictionary_splat_pattern" => {
            (first_named_child_matching(pattern, &["identifier"])?, true)
        }
        _ => (pattern, false),
    };
    let ty = child_by_field(parameter, "type").map(|node| trimmed(cx, node));
    let value = child_by_field(parameter, "value");
    Some(Param {
        name: text(cx, name),
        ty,
        primitive_kind: match ty {
            Some("str") => PrimitiveKind::Str,
            Some("bool") => PrimitiveKind::Bool,
            Some("int") => PrimitiveKind::Int,
            Some("float") => PrimitiveKind::Float,
            _ => PrimitiveKind::Other,
        },
        has_default: value.is_some(),
        bool_default: value.is_some_and(|v| matches!(v.kind(), "true" | "false")),
        keyword_only: keyword_only || pattern.kind() == "dictionary_splat_pattern",
        is_variadic,
    })
}

fn collect_identifiers<'s>(cx: &Cx<'_, 's>, target: Node<'_>, out: &mut Vec<(&'s str, Pos)>) {
    let mut pending = vec![target];
    while let Some(node) = pending.pop() {
        match node.kind() {
            "identifier" => out.push((text(cx, node), pos_of(node))),
            "pattern_list" | "tuple_pattern" | "list_pattern" => {
                pending.extend(named_children(node).into_iter().rev());
            }
            _ => {}
        }
    }
}

fn string_content<'s>(cx: &Cx<'_, 's>, string: Node<'_>) -> Option<&'s str> {
    first_named_child_matching(string, &["string_content"]).map(|content| text(cx, content))
}

fn is_top_level_statement(cx: &Cx<'_, '_>) -> bool {
    cx.parent()
        .filter(|p| p.kind() == "expression_statement")
        .is_some_and(|statement| {
            cx.parent_of(statement)
                .is_some_and(|module| module.kind() == "module")
        })
}

pub(super) fn load_parts<'s, 't>(
    cx: &Cx<'_, 's>,
    call: Node<'t>,
) -> Option<(&'s str, std::vec::IntoIter<Node<'t>>)> {
    if trimmed(cx, child_by_field(call, "function")?) != "load" {
        return None;
    }
    let mut arguments = argument_nodes(call).into_iter();
    let label = arguments
        .next()
        .filter(|argument| argument.kind() == "string")?;
    Some((string_content(cx, label).unwrap_or(""), arguments))
}

pub(super) fn load_symbol<'s>(
    cx: &Cx<'_, 's>,
    argument: Node<'_>,
) -> Option<(&'s str, Option<&'s str>)> {
    match argument.kind() {
        "string" => Some((string_content(cx, argument)?, None)),
        "keyword_argument" => {
            let label = trimmed(cx, child_by_field(argument, "name")?);
            let value = child_by_field(argument, "value").filter(|v| v.kind() == "string")?;
            let original = string_content(cx, value)?;
            Some((original, (label != original).then_some(label)))
        }
        _ => None,
    }
}

fn symbol_import<'s>(
    cx: &Cx<'_, 's>,
    module: &'s str,
    argument: Node<'_>,
    pos: Pos,
) -> Option<Import<'s>> {
    let (name, alias) = load_symbol(cx, argument)?;
    Some(Import {
        pos,
        module: Cow::Borrowed(module),
        name,
        alias,
        kind: ImportKind::Named,
        scope: ImportScope::Module,
        in_test: false,
        is_reexport: false,
        external_root: starlark_external_root(module),
    })
}

fn keyword_source<'s>(cx: &Cx<'_, 's>, argument: Node<'_>) -> Option<&'s str> {
    let label = trimmed(cx, child_by_field(argument, "name")?);
    let value = child_by_field(argument, "value")?;
    if value.kind() != "attribute" {
        return None;
    }
    let object = child_by_field(value, "object").filter(|o| o.kind() == "identifier")?;
    let member = trimmed(cx, child_by_field(value, "attribute")?);
    (member == label).then(|| text(cx, object))
}
fn starlark_visibility(cx: &Cx<'_, '_>, name: &str) -> Visibility {
    if name.starts_with('_') || cx.ancestors().any(|a| a.kind() == "function_definition") {
        Visibility::Private
    } else {
        Visibility::Exported
    }
}

fn starlark_is_simple_path(callee: Node<'_>) -> bool {
    let mut current = callee;
    loop {
        match current.kind() {
            "identifier" => return true,
            "attribute" => match child_by_field(current, "object") {
                Some(next) => current = next,
                None => return false,
            },
            _ => return false,
        }
    }
}

fn starlark_callee<'s>(cx: &Cx<'_, 's>, callee: Node<'_>) -> &'s str {
    if starlark_is_simple_path(callee) {
        return trimmed(cx, callee);
    }
    if callee.kind() == "attribute" {
        return child_by_field(callee, "attribute").map_or("", |name| trimmed(cx, name));
    }
    ""
}

fn starlark_callee_root<'s>(cx: &Cx<'_, 's>, callee: Node<'_>) -> Option<&'s str> {
    if !starlark_is_simple_path(callee) {
        return None;
    }
    ident_root(cx, callee, &["object"]).map(|(name, _)| name)
}
fn starlark_external_root(module: &str) -> Option<&str> {
    let rest = module
        .strip_prefix("@@")
        .or_else(|| module.strip_prefix('@'))?;
    let end = rest.find('/').unwrap_or(rest.len());
    let repo = &rest[..end];
    (!repo.is_empty()).then_some(repo)
}

fn main_repo_path(label: &str) -> Option<String> {
    let repo_relative = label
        .strip_prefix("@@")
        .or_else(|| label.strip_prefix('@'))
        .unwrap_or(label);
    let (package, target) = repo_relative.strip_prefix("//")?.split_once(':')?;
    let path = if package.is_empty() {
        target.to_owned()
    } else {
        format!("{package}/{target}")
    };
    path.split('/')
        .all(|segment| !matches!(segment, "" | "." | ".."))
        .then_some(path)
}

fn is_starlark_test_path(path: &str) -> bool {
    path.split('/')
        .any(|segment| segment == "test" || segment == "tests" || segment == "__tests__")
        || path
            .rsplit('/')
            .next()
            .unwrap_or(path)
            .ends_with("_test.bzl")
}

fn starlark_initializes_binding(cx: &Cx<'_, '_>, call: Node<'_>) -> bool {
    let Some(parent) = cx.parent() else {
        return false;
    };
    if parent.kind() != "assignment" {
        return false;
    }
    if child_by_field(parent, "right").is_none_or(|right| right.id() != call.id()) {
        return false;
    }
    child_by_field(parent, "left").is_some_and(|left| left.kind() == "identifier")
}
