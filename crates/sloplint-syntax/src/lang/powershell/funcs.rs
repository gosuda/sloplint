use sloplint_core::facts::{Param, PrimitiveKind, TypeDef, Visibility, powershell_primitive};
use tree_sitter::Node;

use super::exports::{PsModuleExports, module_exports};
use super::imports::ends_with_ignore_case;
use crate::hooks::{
    Container, Cx, FunctionHead, TypeHead, any_named_child, first_of_kind, named_children, narrow,
    only_named_child_matching, pos_of, preceding_comments, text, trimmed,
};

fn node_id(n: Node<'_>) -> usize {
    n.id()
}

pub(crate) fn ps_var_name(t: &str) -> &str {
    let s = t.strip_prefix('$').unwrap_or(t);
    let s = s
        .strip_prefix('{')
        .and_then(|r| r.strip_suffix('}'))
        .unwrap_or(s);
    match s.rfind(':') {
        Some(at) => &s[at + 1..],
        None => s,
    }
}

fn ps_param_ty<'s>(cx: &Cx<'_, 's>, p: Node<'_>) -> Option<&'s str> {
    let ty = first_of_kind(p, &["type_literal"]).or_else(|| {
        let attrs = first_of_kind(p, &["attribute_list"])?;
        let attr = named_children(attrs).into_iter().find(|&attr| {
            attr.kind() == "attribute"
                && any_named_child(attr, |child| child.kind() == "type_literal")
        })?;
        first_of_kind(attr, &["type_literal"])
    })?;
    Some(text(cx, ty))
}

fn ps_default_primitive(bool_default: bool) -> PrimitiveKind {
    if bool_default {
        PrimitiveKind::Bool
    } else {
        PrimitiveKind::Other
    }
}

fn push_ps_param<'s>(cx: &Cx<'_, 's>, p: Node<'_>, out: &mut Vec<Param<'s>>) {
    let Some(var) = first_of_kind(p, &["variable"]) else {
        return;
    };
    let name = ps_var_name(text(cx, var));
    let ty = ps_param_ty(cx, p);
    let default = first_of_kind(p, &["script_parameter_default"]);
    let bool_default = default.is_some_and(|d| {
        let t = trimmed(cx, d);
        let v = t.strip_prefix('=').map_or(t, |s| s.trim());
        v.eq_ignore_ascii_case("$true") || v.eq_ignore_ascii_case("$false")
    });
    let primitive_kind = match ty {
        Some(t) => powershell_primitive(t).1,
        None => ps_default_primitive(bool_default),
    };
    out.push(Param {
        name,
        ty,
        primitive_kind,
        has_default: default.is_some(),
        bool_default,
        keyword_only: false,
        is_variadic: false,
    });
}

fn collect_script_params<'s>(cx: &Cx<'_, 's>, list: Node<'_>, out: &mut Vec<Param<'s>>) {
    for child in named_children(list) {
        if child.kind() == "script_parameter" || child.kind() == "class_method_parameter" {
            push_ps_param(cx, child, &mut *out);
        }
    }
}

fn collect_block_params<'s>(cx: &Cx<'_, 's>, block: Node<'_>, out: &mut Vec<Param<'s>>) {
    for sub in named_children(block) {
        if sub.kind() == "param_block"
            && let Some(list) = first_of_kind(sub, &["parameter_list"])
        {
            collect_script_params(cx, list, out);
        }
    }
}

fn ps_params<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> Vec<Param<'s>> {
    let mut out = Vec::new();
    for child in named_children(n) {
        match child.kind() {
            "script_parameter" => push_ps_param(cx, child, &mut out),
            "function_parameter_declaration" => {
                if let Some(list) = first_of_kind(child, &["parameter_list"]) {
                    collect_script_params(cx, list, &mut out);
                }
            }
            "script_block" => collect_block_params(cx, child, &mut out),
            "function_name" | "simple_name" | "comment" | "class_attribute" => {}
            _ => {
                if !matches!(
                    child.kind(),
                    "function_statement" | "class_method_definition" | "script_block_expression"
                ) {
                    collect_script_params(cx, child, &mut out);
                }
            }
        }
    }
    out
}

fn same_class_name(name: &str, class: &str) -> bool {
    if name.is_ascii() && class.is_ascii() {
        return name.eq_ignore_ascii_case(class);
    }
    let ordinal_upper = |c: char| {
        let mut upper = c.to_uppercase();
        match (upper.next(), upper.next()) {
            (Some(one), None) => one,
            _ => c,
        }
    };
    name.chars()
        .map(ordinal_upper)
        .eq(class.chars().map(ordinal_upper))
}

fn enclosing_class<'s>(cx: &Cx<'_, 's>) -> &'s str {
    for parent in cx.ancestors() {
        if parent.kind() == "class_statement" {
            return first_of_kind(parent, &["simple_name"])
                .map(|v| text(cx, v))
                .unwrap_or("");
        }
    }
    ""
}

pub(crate) fn single_named(n: Node<'_>) -> Option<Node<'_>> {
    only_named_child_matching(n, |c| c.kind() != "comment")
}

fn ps_sole_call(n: Node<'_>) -> Option<usize> {
    let body = first_of_kind(n, &["script_block"])?;
    let inner = first_of_kind(body, &["script_block_body"]).unwrap_or(body);
    let list = first_of_kind(inner, &["statement_list"]).unwrap_or(inner);
    let mut stmt = single_named(list)?;
    loop {
        let kind = stmt.kind();
        if kind != "pipeline" && kind != "pipeline_chain" {
            break;
        }
        stmt = single_named(stmt)?;
    }
    (stmt.kind() == "command" || stmt.kind() == "invokation_expression").then(|| node_id(stmt))
}

fn is_nested_function(cx: &Cx<'_, '_>) -> bool {
    let mut ancestors = cx.ancestors();
    while let Some(parent) = ancestors.next() {
        if matches!(
            parent.kind(),
            "function_statement" | "class_method_definition"
        ) {
            return true;
        }
        if parent.kind() != "script_block_expression" {
            continue;
        }
        let dot_sourced = ancestors
            .next()
            .is_some_and(|n| n.kind() == "command_name_expr")
            && ancestors
                .next()
                .and_then(|command| first_of_kind(command, &["command_invokation_operator"]))
                .is_some_and(|op| text(cx, op) == ".");
        if !dot_sourced {
            return true;
        }
    }
    false
}

fn ps_declaration<'s>(cx: &Cx<'_, '_>, n: Node<'_>, mut name: &'s str) -> (&'s str, Visibility) {
    if let Some((scope, bare)) = name.split_once(':') {
        if scope.eq_ignore_ascii_case("private") {
            return (bare, Visibility::Private);
        }
        if scope.eq_ignore_ascii_case("global") || scope.eq_ignore_ascii_case("script") {
            return (bare, Visibility::Exported);
        }
        if scope.eq_ignore_ascii_case("local") {
            name = bare;
        }
    }
    let hidden = any_named_child(n, |c| {
        c.kind() == "class_attribute" && trimmed(cx, c).eq_ignore_ascii_case("hidden")
    });
    let visibility = if hidden || is_nested_function(cx) {
        Visibility::Private
    } else {
        Visibility::Exported
    };
    (name, visibility)
}

fn ps_exported_in_module<'s>(cx: &Cx<'_, 's>, name: &str) -> bool {
    match module_exports(cx) {
        PsModuleExports::Implicit => true,
        PsModuleExports::Listed(names) => {
            names.iter().any(|entry| entry.eq_ignore_ascii_case(name))
        }
        PsModuleExports::Unknown => false,
    }
}

pub(crate) fn ps_function_head<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> Option<FunctionHead<'s>> {
    let kind = n.kind();
    if kind != "function_statement" && kind != "class_method_definition" {
        return None;
    }
    let want = if kind == "function_statement" {
        "function_name"
    } else {
        "simple_name"
    };
    let name_node = first_of_kind(n, &[want])?;
    let raw_name = text(cx, name_node);
    let global = raw_name
        .split_once(':')
        .is_some_and(|(scope, _)| scope.eq_ignore_ascii_case("global"));
    let (name, visibility) = ps_declaration(cx, n, raw_name);
    let mut name_pos = pos_of(name_node);
    name_pos.byte = narrow(name_node.end_byte() - name.len());
    let return_type = if kind == "class_method_definition" {
        first_of_kind(n, &["type_literal"]).map(|t| text(cx, t))
    } else {
        None
    };
    let params = ps_params(cx, n);
    let mut missing: Vec<&'s str> = Vec::new();
    for param in &params {
        if param.ty.is_none() {
            missing.push(param.name);
        }
    }
    let ctor = same_class_name(name, enclosing_class(cx));
    if kind == "class_method_definition" && return_type.is_none() && !ctor {
        missing.push("return");
    }
    if kind == "function_statement"
        && visibility == Visibility::Exported
        && ends_with_ignore_case(cx.path, ".psm1")
        && !global
        && !ps_exported_in_module(cx, name)
    {
        missing.clear();
    }
    let (doc, doc_pos) = preceding_comments(cx, n, &["comment"], &[]);
    Some(FunctionHead {
        shadow_params: Vec::new(),
        name,
        name_pos,
        visibility,
        signature_forced: false,
        entry_point: false,
        in_test: false,
        is_overload: false,
        is_deprecated: false,
        is_decorated: false,
        is_trait_item: false,
        region: None,
        receiver: None,
        params,
        return_type,
        missing_annotations: missing,
        doc,
        doc_pos,
        sole_call: ps_sole_call(n),
    })
}

pub(crate) fn ps_script_block_head<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> Option<FunctionHead<'s>> {
    if n.kind() != "script_block_expression" {
        return None;
    }
    let mut params = Vec::new();
    for child in named_children(n) {
        let block = if child.kind() == "param_block" {
            Some(child)
        } else if child.kind() == "script_block" {
            first_of_kind(child, &["param_block"])
        } else {
            None
        };
        if let Some(block) = block
            && let Some(list) = first_of_kind(block, &["parameter_list"])
        {
            collect_script_params(cx, list, &mut params);
        }
    }
    if params.is_empty() {
        return None;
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
        receiver: None,
        params,
        return_type: None,
        missing_annotations: Vec::new(),
        doc: Vec::new(),
        doc_pos: None,
        sole_call: ps_sole_call(n),
    })
}

pub(crate) fn ps_typedef<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> Option<TypeHead<'s>> {
    let kind = n.kind();
    if kind != "class_statement" && kind != "enum_statement" {
        return None;
    }
    let name_node = first_of_kind(n, &["simple_name"])?;
    let container = if kind == "class_statement" {
        Some(Container::Class {
            exported: true,
            implements: false,
        })
    } else {
        None
    };
    Some(TypeHead {
        def: Some(TypeDef {
            name: text(cx, name_node),
            pos: pos_of(name_node),
            visibility: Visibility::Exported,
            abstraction: false,
        }),
        impls: Vec::new(),
        container,
    })
}
