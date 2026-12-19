use sloplint_core::facts::implementation::{MethodContract, Methods};
use sloplint_core::facts::{FileFacts, NamedSite, Visibility};
use sloplint_core::finding::source_column;
use tree_sitter::Node;

use super::funcs::go_visibility;
use super::stmts::go_var_specs;
use crate::hooks::{
    any_named_child, child_by_field, first_of_kind, only_named_child_matching, pos_of,
};

pub(crate) fn collect(root: Node<'_>, facts: &FileFacts<'_>) -> Option<Box<Methods>> {
    let source = facts.source;
    let package = first_of_kind(
        first_of_kind(root, &["package_clause"])?,
        &["package_identifier"],
    )?;
    let mut file = Methods::default();
    let mut cursor = root.walk();
    for item in root.named_children(&mut cursor) {
        match item.kind() {
            "type_declaration" => {
                let mut types = item.walk();
                for spec in item.named_children(&mut types) {
                    declaration(source, spec, &mut file);
                }
            }
            "method_declaration" => file.receivers.extend(receiver(source, item)),
            "var_declaration" => file.assertions.extend(
                go_var_specs(item)
                    .into_iter()
                    .filter_map(|spec| assertion(facts, spec)),
            ),
            "comment" if source[item.byte_range()].starts_with("//go:build ") => {
                file.uncertain = true
            }
            _ => {}
        }
    }
    if super::funcs::go_is_test_file(facts.path) {
        file.contracts.clear();
    }
    if file.contracts.is_empty()
        && file.receivers.is_empty()
        && file.assertions.is_empty()
        && !file.uncertain
    {
        return None;
    }
    file.package = source[package.byte_range()].into();
    Some(Box::new(file))
}

fn declaration(source: &str, spec: Node<'_>, file: &mut Methods) {
    let Some(ty) = child_by_field(spec, "type") else {
        return;
    };
    if spec.kind() == "type_alias" {
        file.uncertain = true;
        return;
    }
    match ty.kind() {
        "struct_type" => {
            file.uncertain |=
                first_of_kind(ty, &["field_declaration_list"]).is_some_and(|fields| {
                    any_named_child(fields, |f| {
                        f.kind() == "field_declaration" && child_by_field(f, "name").is_none()
                    })
                });
        }
        "interface_type" => file.contracts.extend(contract(source, spec, ty)),
        _ => {}
    }
}

fn contract(source: &str, spec: Node<'_>, ty: Node<'_>) -> Option<MethodContract> {
    let name = &source[child_by_field(spec, "name")?.byte_range()];
    if go_visibility(name) != Visibility::Private
        || child_by_field(spec, "type_parameters").is_some()
    {
        return None;
    }
    let mut private_methods = Vec::new();
    let mut cursor = ty.walk();
    for item in ty.named_children(&mut cursor).filter(|n| !n.is_extra()) {
        if item.kind() != "method_elem" {
            return None;
        }
        let method = &source[child_by_field(item, "name")?.byte_range()];
        if go_visibility(method) == Visibility::Private {
            private_methods.push(method.into());
        }
    }
    (!private_methods.is_empty()).then(|| MethodContract {
        name: name.into(),
        private_methods,
    })
}

fn receiver(source: &str, method: Node<'_>) -> Option<(Box<str>, Box<str>)> {
    let name = &source[child_by_field(method, "name")?.byte_range()];
    if go_visibility(name) != Visibility::Private {
        return None;
    }
    let params = child_by_field(method, "receiver")?;
    let param = first_of_kind(params, &["parameter_declaration"])?;
    let mut ty = child_by_field(param, "type")?;
    while matches!(
        ty.kind(),
        "pointer_type" | "parenthesized_type" | "generic_type"
    ) {
        ty = child_by_field(ty, "type")
            .or_else(|| only_named_child_matching(ty, |n| !n.is_extra()))?;
    }
    (ty.kind() == "type_identifier").then(|| (name.into(), source[ty.byte_range()].into()))
}

fn assertion(facts: &FileFacts<'_>, spec: Node<'_>) -> Option<(NamedSite, Box<str>)> {
    let source = facts.source;
    let name = child_by_field(spec, "name")?;
    let ty = child_by_field(spec, "type")?;
    if &source[name.byte_range()] != "_" || ty.kind() != "type_identifier" {
        return None;
    }
    let values = child_by_field(spec, "value")?;
    let value = only_named_child_matching(values, |n| !n.is_extra())?;
    let owner = asserted_type(value, source)?;
    let pos = pos_of(ty);
    let site = NamedSite {
        name: source[ty.byte_range()].into(),
        line: pos.line,
        column: source_column(&facts.line_starts, source, pos),
    };
    Some((site, source[owner.byte_range()].into()))
}

fn asserted_type<'t>(value: Node<'t>, source: &str) -> Option<Node<'t>> {
    let owner = match value.kind() {
        "composite_literal" => child_by_field(value, "type")?,
        "unary_expression" if &source[child_by_field(value, "operator")?.byte_range()] == "&" => {
            let literal = child_by_field(value, "operand")?;
            if literal.kind() != "composite_literal" {
                return None;
            }
            child_by_field(literal, "type")?
        }
        "call_expression" => {
            let function = child_by_field(value, "function")?;
            let arguments = child_by_field(value, "arguments")?;
            let arg = only_named_child_matching(arguments, |n| !n.is_extra())?;
            if function.kind() != "parenthesized_expression" || arg.kind() != "nil" {
                return None;
            }
            let pointer = only_named_child_matching(function, |n| !n.is_extra())?;
            if pointer.kind() != "unary_expression"
                || &source[child_by_field(pointer, "operator")?.byte_range()] != "*"
            {
                return None;
            }
            child_by_field(pointer, "operand")?
        }
        _ => return None,
    };
    matches!(owner.kind(), "identifier" | "type_identifier").then_some(owner)
}
