use sloplint_core::facts::{
    AmbientKind, Arg, ArgShape, Assertion, Barrel, CallKind, FieldCopy, Handler, Import,
    ImportKind, ImportScope, Pos, ScrutineeKind, WildcardArm,
};
use sloplint_core::text::longest_static_chunk;
use tree_sitter::Node;

use crate::hooks::{
    CallHead, Cx, FileSetKind, FunctionHead, LangHooks, ShadowKind, TypeHead, any_named_child,
    binary_operands, child_by_field, first_named_child, named_children, narrow,
    only_named_child_matching, pos_of, string_arg_shape, text,
};
use crate::lang::c_family::{
    self, C_DECLARATORS, init_value, pair_source, plain_assert, root_of, word,
};
use crate::spec::Role;

pub(crate) static TABLE: crate::lang::Table = &[
    ("function_definition", Role::Function),
    ("if_statement", Role::If),
    ("else_clause", Role::ElseClause),
    ("switch_statement", Role::Match),
    ("for_statement", Role::Loop),
    ("while_statement", Role::Loop),
    ("do_statement", Role::Loop),
    ("seh_except_clause", Role::Catch),
    ("conditional_expression", Role::Ternary),
    ("call_expression", Role::Call),
    ("declaration", Role::Decl),
    ("assignment_expression", Role::Write),
    ("update_expression", Role::Write),
    ("preproc_include", Role::Import),
    ("struct_specifier", Role::TypeDef),
    ("union_specifier", Role::TypeDef),
    ("enum_specifier", Role::TypeDef),
    ("type_definition", Role::TypeDef),
    ("comment", Role::Comment),
    ("case_statement", Role::MatchArm),
    ("initializer_list", Role::StructLit),
    ("field_expression", Role::Member),
    ("subscript_expression", Role::Subscript),
    ("preproc_def", Role::Global),
    ("preproc_function_def", Role::Global),
];
mod sleeps;
mod switch;
mod types;
use switch::{case_labels, switch_scrutinee};
pub(crate) struct CHooks;
pub(crate) static HOOKS: CHooks = CHooks;
impl LangHooks for CHooks {
    fn redundant_else(&self, n: Node<'_>, cx: &Cx<'_, '_>) -> Option<Pos> {
        c_family::flow::redundant_else(n, cx)
    }

    fn blocking_sleep(&self, n: Node<'_>, cx: &Cx<'_, '_>) -> Option<Pos> {
        sleeps::blocking_sleep(n, cx)
    }

    fn shadow_filter(&self) -> ShadowKind {
        ShadowKind::DeclsAndBinds
    }

    fn block_scoped_decls(&self) -> bool {
        true
    }

    fn function<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>) -> Option<FunctionHead<'s>> {
        c_family::functions::head(cx, n)
    }
    fn decl_names<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>, out: &mut Vec<(&'s str, Pos)>) {
        if word(cx, n, &["type_qualifier"], &["const"]) {
            return;
        }
        if word(cx, n, &["storage_class_specifier"], &["extern"]) {
            return;
        }
        out.extend(c_family::decl_info(cx, n, C_DECLARATORS.wrap).0);
    }

    fn decl_scope_parent(&self, depth: usize, node: Node<'_>, cx: &Cx<'_, '_>) -> usize {
        if node.kind() == "declaration"
            && cx
                .parent_of(node)
                .is_some_and(|parent| parent.kind() == "case_statement")
        {
            depth.saturating_sub(2)
        } else {
            depth.saturating_sub(1)
        }
    }
    fn write_roots<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>, out: &mut Vec<(&'s str, Pos)>) {
        let target = match n.kind() {
            "assignment_expression" => child_by_field(n, "left"),
            "update_expression" => child_by_field(n, "argument"),
            _ => None,
        };
        if let Some(root) = target.and_then(|t| root_of(cx, t)) {
            out.push(root);
        }
    }
    fn call<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>) -> Option<CallHead<'s>> {
        if n.kind() != "call_expression" {
            return None;
        }
        let func = child_by_field(n, "function")?;
        let args_node = child_by_field(n, "arguments")?;
        let simple = c_family::is_simple_callee(func);
        Some(CallHead {
            callee: text(cx, func),
            kind: CallKind::Plain,
            callee_root: simple
                .then(|| root_of(cx, func))
                .flatten()
                .map(|(name, _)| name),
            is_simple_path: simple,
            initializes_binding: init_value(cx, n),
            args: call_args(cx, args_node),
        })
    }
    fn imports<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>, out: &mut Vec<Import<'s>>) {
        if n.kind() != "preproc_include" {
            return;
        }
        let Some(path) = child_by_field(n, "path") else {
            return;
        };
        out.push(Import {
            pos: pos_of(n),
            module: c_family::include_module(cx, path),
            name: "",
            alias: None,
            kind: ImportKind::SideEffect,
            scope: ImportScope::Module,
            in_test: false,
            is_reexport: false,
            external_root: None,
        });
    }
    fn barrel(&self, root: Node<'_>, cx: &Cx<'_, '_>) -> Option<Barrel> {
        barrel_file(cx, root)
    }
    fn typedef<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>) -> Option<TypeHead<'s>> {
        match n.kind() {
            "struct_specifier" | "union_specifier" | "enum_specifier" => types::tag_typedef(cx, n),
            "type_definition" => types::alias_typedef(cx, n),
            _ => None,
        }
    }
    fn match_arm(&self, n: Node<'_>, cx: &Cx<'_, '_>) -> Option<WildcardArm> {
        if child_by_field(n, "value").is_some() {
            return None;
        }
        let (scrutinee, variant_count) = cx
            .ancestors()
            .find(|a| a.kind() == "switch_statement")
            .and_then(|switch| {
                let body = child_by_field(switch, "body")?;
                let labels = cx
                    .members
                    .switch_label_count(body, || case_labels(cx, body));
                Some((switch_scrutinee(switch), labels))
            })
            .unwrap_or((ScrutineeKind::Other, 0));
        Some(WildcardArm {
            pos: pos_of(n),
            enum_like: variant_count >= 2,
            scrutinee,
            variant_count,
            has_nullable_ctor: false,
        })
    }
    fn handler<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>) -> Option<Handler<'s>> {
        if n.kind() != "seh_except_clause" {
            return None;
        }
        let is_code = |child: Node<'_>| child.kind() != "comment";
        if any_named_child(child_by_field(n, "body")?, is_code) {
            return None;
        }
        let mut filter = child_by_field(n, "filter")?;
        loop {
            filter = match filter.kind() {
                "parenthesized_expression" => only_named_child_matching(filter, is_code)?,
                "cast_expression" if integer_type(cx, child_by_field(filter, "type")?) => {
                    child_by_field(filter, "value")?
                }
                "identifier" if text(cx, filter) == "EXCEPTION_EXECUTE_HANDLER" => break,
                "number_literal" if integer_one(text(cx, filter)) => break,
                "true" => break,
                _ => return None,
            };
        }
        Some(Handler {
            pos: pos_of(n),
            stmts: Vec::new(),
            has_else: false,
            try_imports_only: false,
            in_cleanup: cx.ancestors().any(|a| a.kind() == "seh_finally_clause"),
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
            "declaration" if !in_function => global_ambient(cx, n, out),
            "assignment_expression" | "update_expression" => write_ambient(cx, n, in_function, out),
            "call_expression" => c_family::env_ambient(cx, n, out, C_DECLARATORS.envs),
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
        if n.kind() != "call_expression" {
            return None;
        }
        let func = child_by_field(n, "function")?;
        if text(cx, func) != "assert" {
            return None;
        }
        Some(plain_assert(cx, n))
    }
}

fn barrel_file(cx: &Cx<'_, '_>, root: Node<'_>) -> Option<Barrel> {
    let stem = cx.path.strip_suffix(".h")?;
    let directory = stem.rsplit_once('/').map(|(dir, _)| dir);
    let mut targets = Vec::new();
    for child in named_children(root) {
        match child.kind() {
            "comment" => {}
            "preproc_include" => {
                let path = child_by_field(child, "path")?;
                if path.kind() != "string_literal" {
                    return None;
                }
                let target = local_header(directory, text(cx, path))?;
                if target.strip_suffix(".h") == Some(stem) {
                    return None;
                }
                targets.push(vec![target]);
            }
            _ => return None,
        }
    }
    if targets.is_empty() {
        None
    } else {
        Some(Barrel { targets })
    }
}

fn local_header(directory: Option<&str>, literal: &str) -> Option<String> {
    let inner = literal.strip_prefix('"')?.strip_suffix('"')?;
    if !inner.ends_with(".h") || inner.starts_with('/') {
        return None;
    }
    let mut segments: Vec<&str> = directory
        .map(|dir| dir.split('/').collect())
        .unwrap_or_default();
    for segment in inner.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                segments.pop()?;
            }
            segment => segments.push(segment),
        }
    }
    Some(segments.join("/"))
}

fn integer_type(cx: &Cx<'_, '_>, node: Node<'_>) -> bool {
    match node.kind() {
        "type_descriptor" | "sized_type_specifier" => node
            .named_children(&mut node.walk())
            .all(|part| integer_type(cx, part)),
        "primitive_type" => matches!(
            text(cx, node),
            "int"
                | "char"
                | "bool"
                | "_Bool"
                | "__int8"
                | "__int16"
                | "__int32"
                | "__int64"
                | "__int128"
        ),
        "type_qualifier" => matches!(text(cx, node), "const" | "volatile"),
        "comment" => true,
        _ => false,
    }
}

fn integer_one(raw: &str) -> bool {
    let digits = raw
        .strip_prefix('0')
        .and_then(|rest| rest.strip_prefix(['x', 'X', 'b', 'B']))
        .unwrap_or(raw);
    let Some(suffix) = digits.trim_start_matches(['0', '\'']).strip_prefix('1') else {
        return false;
    };
    let width = suffix
        .strip_prefix(['u', 'U'])
        .or_else(|| suffix.strip_suffix(['u', 'U']))
        .unwrap_or(suffix);
    matches!(width, "" | "l" | "L" | "ll" | "LL" | "wb" | "WB")
}

fn call_args<'s>(cx: &Cx<'_, 's>, args_node: Node<'_>) -> Vec<Arg<'s>> {
    c_family::call_args(cx, args_node, arg_shape)
}
fn arg_shape<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> ArgShape<'s> {
    match n.kind() {
        "identifier" => ArgShape::Ident(text(cx, n)),
        "initializer_list" => init_shape(n),
        "compound_literal_expression" => compound_shape(n),
        _ => string_shape(cx, n),
    }
}
fn ungroup(mut n: Node<'_>) -> Node<'_> {
    while n.kind() == "parenthesized_expression"
        && let Some(child) = only_named_child_matching(n, |c| c.kind() != "comment")
    {
        n = child;
    }
    n
}

pub(super) fn string_shape<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> ArgShape<'s> {
    let n = ungroup(n);
    if n.kind() != "binary_expression" {
        return literal_shape(cx, n);
    }
    let Some(operands) = binary_operands(cx, n, "+") else {
        return ArgShape::Other;
    };
    let mut pending = Vec::from(operands);
    let mut best = None;
    while let Some(next) = pending.pop() {
        let operand = ungroup(next);
        if operand.kind() == "binary_expression"
            && let Some(parts) = binary_operands(cx, operand, "+")
        {
            pending.extend(parts);
        } else if let ArgShape::Str { longest_static } | ArgShape::Concat { longest_static } =
            literal_shape(cx, operand)
        {
            best = best.max(Some(longest_static));
        }
    }
    best.map_or(ArgShape::Other, |longest_static| ArgShape::Concat {
        longest_static,
    })
}

fn literal_shape<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> ArgShape<'s> {
    match n.kind() {
        "string_literal" => string_arg_shape(cx, n, &["string_content"]),
        "raw_string_literal" => {
            let mut segments = Vec::new();
            c_family::collect_fragments(cx, n, &["raw_string_content"], &mut segments);
            ArgShape::Str {
                longest_static: longest_static_chunk(&segments),
            }
        }
        "concatenated_string" => concat_shape(cx, n),
        "at_expression" => match only_named_child_matching(n, |c| c.kind() != "comment") {
            Some(child) if child.kind() == "string_literal" => {
                string_arg_shape(cx, child, &["string_content"])
            }
            _ => ArgShape::Other,
        },
        _ => ArgShape::Other,
    }
}
fn concat_shape<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> ArgShape<'s> {
    let mut best = 0;
    let mut current = String::new();
    let mut dynamic = false;
    for child in n.named_children(&mut n.walk()) {
        match child.kind() {
            "comment" => continue,
            "identifier" | "call_expression" => {
                best = best.max(longest_static_chunk(&[&current]));
                current.clear();
                dynamic = true;
            }
            "string_literal" | "raw_string_literal" => {
                for piece in child.named_children(&mut child.walk()) {
                    match piece.kind() {
                        "string_content" | "raw_string_content" => {
                            current.push_str(text(cx, piece))
                        }
                        "escape_sequence" => {
                            best = best.max(longest_static_chunk(&[&current]));
                            current.clear();
                        }
                        _ => {}
                    }
                }
            }
            _ => return ArgShape::Other,
        }
    }
    let longest_static = best.max(longest_static_chunk(&[&current]));
    if dynamic {
        ArgShape::Concat { longest_static }
    } else {
        ArgShape::Str { longest_static }
    }
}

fn compound_shape<'s>(n: Node<'_>) -> ArgShape<'s> {
    let Some(value) = child_by_field(n, "value") else {
        return ArgShape::Other;
    };
    if value.kind() != "initializer_list" {
        return ArgShape::Other;
    }
    init_shape(value)
}
fn init_shape<'s>(body: Node<'_>) -> ArgShape<'s> {
    let mut code = false;
    for child in named_children(body) {
        match child.kind() {
            "initializer_pair" => return ArgShape::Other,
            "compound_statement"
            | "function_definition"
            | "lambda_expression"
            | "block_literal" => {
                code = true;
            }
            "parenthesized_expression"
                if first_named_child(child)
                    .is_some_and(|inner| inner.kind() == "compound_statement") =>
            {
                code = true;
            }
            _ => {}
        }
    }
    if code {
        ArgShape::CodeBody
    } else {
        ArgShape::Collection
    }
}
fn file_mutable_globals<'a, 's>(cx: &'a Cx<'_, 's>) -> &'a [&'s str] {
    let Some(root) = cx.root() else {
        return &[];
    };
    cx.file_names(FileSetKind::Scope, || {
        let mut names: Vec<&'s str> = named_children(root)
            .into_iter()
            .filter(|child| child.kind() == "declaration")
            .flat_map(|child| global_ambient_names(cx, child))
            .map(|(name, _)| name)
            .collect();
        names.sort_unstable();
        names.dedup();
        names
    })
}

fn global_ambient_names<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> Vec<(&'s str, Pos)> {
    if word(cx, n, &["type_qualifier"], &["const"])
        || word(cx, n, &["storage_class_specifier"], &["extern"])
    {
        return Vec::new();
    }
    let (names, func) = c_family::decl_info(cx, n, C_DECLARATORS.wrap);
    if func {
        return Vec::new();
    }
    names
}

fn write_ambient<'s>(
    cx: &Cx<'_, 's>,
    n: Node<'_>,
    in_function: bool,
    out: &mut Vec<(AmbientKind, &'s str, Pos)>,
) {
    if !in_function {
        return;
    }
    let target = match n.kind() {
        "assignment_expression" => child_by_field(n, "left"),
        "update_expression" => child_by_field(n, "argument"),
        _ => None,
    };
    let Some((name, _)) = target.and_then(|t| root_of(cx, t)) else {
        return;
    };
    if name != "_" && file_mutable_globals(cx).binary_search(&name).is_ok() {
        out.push((AmbientKind::GlobalWrite, name, pos_of(n)));
    }
}

fn global_ambient<'s>(cx: &Cx<'_, 's>, n: Node<'_>, out: &mut Vec<(AmbientKind, &'s str, Pos)>) {
    for (name, pos) in global_ambient_names(cx, n) {
        out.push((AmbientKind::GlobalMutable, name, pos));
    }
}
