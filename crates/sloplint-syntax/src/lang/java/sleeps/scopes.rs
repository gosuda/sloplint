use tree_sitter::Node;

use super::imports;
use crate::hooks::{
    Cx, LangHooks, any_named_child, child_by_field, first_of_kind, has_child_kind, text,
};
use crate::lang::scala;

pub(in crate::lang) fn shadowed(
    cx: &Cx<'_, '_>,
    call: Node<'_>,
    name: &'static str,
    import_kind: &str,
) -> bool {
    let offset = call.start_byte();
    let mut child = call;
    let mut grandchild = call;
    let mut has_instance = true;
    let mut initializer = false;
    cx.ancestors().any(|scope| {
        let member = std::mem::replace(&mut child, scope);
        let nested = std::mem::replace(&mut grandchild, member);
        match scope.kind() {
            "class_body" | "enum_class_body" => {
                has_instance &= captures_instance(member, nested, cx);
                initializer = member.kind() == "anonymous_initializer"
                    || (member.kind() == "property_declaration"
                        && !matches!(nested.kind(), "getter" | "setter"));
                if !has_instance {
                    return false;
                }
            }
            "class_declaration" => {
                if !has_instance {
                    return false;
                }
                let in_constructor =
                    matches!(
                        member.kind(),
                        "primary_constructor" | "delegation_specifiers"
                    ) || (matches!(member.kind(), "class_body" | "enum_class_body") && initializer);
                if in_constructor && constructor_shadows(cx, scope, name, offset) {
                    return true;
                }
            }
            "source_file"
            | "compilation_unit"
            | "template_body"
            | "with_template_body"
            | "enum_body"
            | "block"
            | "indented_block"
            | "lambda_literal"
            | "lambda_expression"
            | "function_declaration"
            | "function_definition"
            | "anonymous_function"
            | "class_definition"
            | "trait_definition"
            | "enum_definition"
            | "secondary_constructor"
            | "extension_definition"
            | "given_definition"
            | "property_declaration"
            | "setter"
            | "catch_block"
            | "when_expression"
            | "for_statement"
            | "for_expression"
            | "case_clause"
            | "colon_argument" => {}
            _ => return false,
        }
        cx.members
            .sleep_shadow_start(scope, name, || binding_start(cx, scope, name, import_kind))
            .is_some_and(|start| start <= offset)
    })
}

pub(in crate::lang) fn captures_instance(
    member: Node<'_>,
    child: Node<'_>,
    cx: &Cx<'_, '_>,
) -> bool {
    match member.kind() {
        "companion_object" | "object_declaration" => false,
        "enum_entry" => child.kind() == "class_body",
        "class_declaration" => first_of_kind(member, &["modifiers"]).is_some_and(|modifiers| {
            any_named_child(modifiers, |modifier| {
                modifier.kind() == "class_modifier" && text(cx, modifier) == "inner"
            })
        }),
        _ => true,
    }
}

fn constructor_shadows(
    cx: &Cx<'_, '_>,
    class: Node<'_>,
    name: &'static str,
    offset: usize,
) -> bool {
    let Some(ctor) = first_of_kind(class, &["primary_constructor"]) else {
        return false;
    };
    cx.members
        .sleep_shadow_start(ctor, name, || {
            parameter_start(cx, first_of_kind(ctor, &["class_parameters"])?, name)
        })
        .is_some_and(|start| start <= offset)
}

fn binding_start(cx: &Cx<'_, '_>, scope: Node<'_>, name: &str, import_kind: &str) -> Option<usize> {
    if let Some(start) = header_binding(cx, scope, name) {
        return Some(start);
    }
    let mut cursor = scope.walk();
    scope
        .named_children(&mut cursor)
        .filter_map(|item| match item.kind() {
            kind if kind == import_kind => {
                imports::rebinds(cx, item, name).then(|| item.end_byte())
            }
            "class_parameters"
            | "parameters"
            | "given_conditional"
            | "bindings"
            | "context_parameters"
            | "function_value_parameters" => parameter_start(cx, item, name),
            "lambda_parameters" | "when_subject" => {
                variables_bind(cx, item, name).then(|| item.end_byte())
            }
            "primary_constructor" => constructor_property_start(cx, item, name),
            "companion_object" if companion_binds(cx, item, name) => Some(scope.start_byte()),
            _ if declares(cx, item, name) => Some(declaration_start(scope, item)),
            _ => None,
        })
        .min()
}

fn declaration_start(scope: Node<'_>, item: Node<'_>) -> usize {
    match scope.kind() {
        "source_file" | "compilation_unit" | "template_body" | "with_template_body"
        | "class_body" | "enum_class_body" | "enum_body" => scope.start_byte(),
        _ if matches!(
            item.kind(),
            "property_declaration" | "val_definition" | "var_definition"
        ) =>
        {
            item.end_byte()
        }
        _ => item.start_byte(),
    }
}

fn header_binding(cx: &Cx<'_, '_>, scope: Node<'_>, name: &str) -> Option<usize> {
    match scope.kind() {
        "catch_block" | "setter" => first_of_kind(scope, &["identifier"])
            .filter(|id| is_name(cx, *id, name))
            .map(|id| id.end_byte()),
        "for_statement" if variables_bind(cx, scope, name) => {
            first_of_kind(scope, &[")"]).map(|close| close.end_byte())
        }
        "case_clause" | "for_expression" => {
            let mut names = Vec::new();
            scala::HOOKS.shadow_names(scope, cx, &mut names);
            if !names.contains(&name) {
                return None;
            }
            let head = if scope.kind() == "case_clause" {
                child_by_field(scope, "pattern")
            } else {
                first_of_kind(scope, &["enumerators"])
            };
            head.map(|node| node.end_byte())
        }
        "lambda_expression" | "colon_argument" => {
            let field = if scope.kind() == "lambda_expression" {
                "parameters"
            } else {
                "lambda_start"
            };
            let mut cursor = scope.walk();
            scope
                .children_by_field_name(field, &mut cursor)
                .find(|n| n.kind() == "identifier" && is_name(cx, *n, name))
                .map(|id| id.end_byte())
        }
        _ => None,
    }
}

fn is_name(cx: &Cx<'_, '_>, id: Node<'_>, name: &str) -> bool {
    text(cx, id).trim_matches('`') == name
}

fn declares(cx: &Cx<'_, '_>, item: Node<'_>, name: &str) -> bool {
    match item.kind() {
        "property_declaration" => variables_bind(cx, item, name),
        "val_definition" | "var_definition" => scala_value_binds(cx, item, name),
        "val_declaration" | "var_declaration" => {
            let mut cursor = item.walk();
            item.children_by_field_name("name", &mut cursor)
                .any(|id| is_name(cx, id, name))
        }
        "enum_case_definitions" => any_named_child(item, |case| {
            matches!(case.kind(), "simple_enum_case" | "full_enum_case")
                && child_by_field(case, "name").is_some_and(|id| is_name(cx, id, name))
        }),
        "type_alias" => child_by_field(item, "type").is_some_and(|id| is_name(cx, id, name)),
        "self_type" | "enum_entry" => {
            first_of_kind(item, &["identifier"]).is_some_and(|id| is_name(cx, id, name))
        }
        "class_declaration"
        | "object_declaration"
        | "companion_object"
        | "class_definition"
        | "object_definition"
        | "trait_definition"
        | "enum_definition"
        | "package_object"
        | "given_definition"
        | "function_definition"
        | "function_declaration" => {
            child_by_field(item, "name").is_some_and(|id| is_name(cx, id, name))
        }
        _ => false,
    }
}

fn scala_value_binds(cx: &Cx<'_, '_>, item: Node<'_>, name: &str) -> bool {
    let mut cursor = item.walk();
    for pattern in item.children_by_field_name("pattern", &mut cursor) {
        if !pattern.is_named() {
            continue;
        }
        if pattern.kind() != "identifier" {
            let mut names = Vec::new();
            scala::HOOKS.decl_names(item, cx, &mut names);
            return names.iter().any(|(binding, _)| *binding == name);
        }
        if is_name(cx, pattern, name) {
            return true;
        }
    }
    false
}

fn companion_binds(cx: &Cx<'_, '_>, item: Node<'_>, name: &str) -> bool {
    first_of_kind(item, &["class_body"])
        .is_some_and(|body| any_named_child(body, |member| declares(cx, member, name)))
}

fn variables_bind(cx: &Cx<'_, '_>, holder: Node<'_>, name: &str) -> bool {
    let binds = |var: Node<'_>| {
        var.kind() == "variable_declaration"
            && first_of_kind(var, &["identifier"]).is_some_and(|id| is_name(cx, id, name))
    };
    any_named_child(holder, |child| {
        binds(child)
            || (child.kind() == "multi_variable_declaration" && any_named_child(child, binds))
    })
}

fn constructor_property_start(cx: &Cx<'_, '_>, ctor: Node<'_>, name: &str) -> Option<usize> {
    let list = first_of_kind(ctor, &["class_parameters"])?;
    any_named_child(list, |param| {
        param.kind() == "class_parameter"
            && (has_child_kind(param, "val") || has_child_kind(param, "var"))
            && first_of_kind(param, &["identifier"]).is_some_and(|id| is_name(cx, id, name))
    })
    .then(|| list.end_byte())
}

fn parameter_start(cx: &Cx<'_, '_>, list: Node<'_>, name: &str) -> Option<usize> {
    let mut cursor = list.walk();
    let mut untyped = false;
    let mut bound = false;
    for child in list.children(&mut cursor) {
        match child.kind() {
            "," | ")" if bound => return Some(child.end_byte()),
            "(" | "," => untyped = list.kind() == "function_value_parameters",
            "parameter" | "class_parameter" | "binding" => {
                bound = child_by_field(child, "name")
                    .or_else(|| first_of_kind(child, &["identifier"]))
                    .is_some_and(|id| is_name(cx, id, name));
                untyped = false;
            }
            "identifier" if untyped => {
                bound = is_name(cx, child, name);
                untyped = false;
            }
            _ => {}
        }
    }
    None
}
