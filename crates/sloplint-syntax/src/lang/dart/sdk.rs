use tree_sitter::Node;

use super::syntax::{COMMENTS, has_anon};
use crate::hooks::{
    Cx, any_named_child, child_by_field, first_named_child_matching, has_child_kind, text,
};

const SCOPES: &[&str] = &[
    "source_file",
    "class_body",
    "extension_body",
    "enum_body",
    "class_declaration",
    "enum_declaration",
    "mixin_declaration",
    "extension_declaration",
    "extension_type_declaration",
    "function_declaration",
    "getter_declaration",
    "setter_declaration",
    "member_declaration",
    "local_function_declaration",
    "function_expression",
    "switch_statement_case",
    "switch_statement_default",
    "switch_expression_case",
];

const DECLARATIONS: &[&str] = &[
    "class_declaration",
    "enum_declaration",
    "enum_entry",
    "extension_declaration",
    "extension_type_declaration",
    "extension_type_representation",
    "function_signature",
    "getter_signature",
    "initialized_identifier",
    "initialized_variable_declaration",
    "mixin_declaration",
    "setter_signature",
    "static_final_declaration",
    "type_parameter",
    "variable_pattern",
];

const STRUCTURE: &[&str] = &[
    "member_declaration",
    "declaration",
    "method_declaration",
    "method_signature",
    "function_declaration",
    "getter_declaration",
    "setter_declaration",
    "external_function_declaration",
    "external_getter_declaration",
    "external_setter_declaration",
    "external_variable_declaration",
    "local_function_declaration",
    "local_variable_declaration",
    "initialized_variable_declaration",
    "top_level_variable_declaration",
    "initialized_identifier_list",
    "static_final_declaration_list",
    "pattern_variable_declaration",
    "list_pattern",
    "map_pattern",
    "record_pattern",
    "object_pattern",
    "rest_pattern",
    "cast_pattern",
    "null_check_pattern",
    "null_assert_pattern",
];

const PARAMETER_PARTS: &[&str] = &[
    "function_signature",
    "setter_signature",
    "constructor_signature",
    "constant_constructor_signature",
    "factory_constructor_signature",
    "redirecting_factory_constructor_signature",
    "formal_parameter_list",
    "optional_formal_parameters",
    "type_parameters",
];

/// Import prefix (`""` when unprefixed) and lexically resolved root of a
/// reference to `member`. Prefixed constructor calls parse as `const p.T(...)`
/// with `p` as the type and `T` as the constructor name.
pub(super) fn reference<'s>(
    n: Node<'_>,
    member: &str,
    cx: &Cx<'_, 's>,
) -> Option<(&'s str, &'s str)> {
    let (prefix, name) = match n.kind() {
        "identifier" => (None, n),
        "member_expression" => {
            let object = child_by_field(n, "object")?;
            if object.kind() != "identifier" {
                return None;
            }
            (Some(object), child_by_field(n, "property")?)
        }
        "constructor_invocation" | "const_object_expression" | "new_expression" => {
            let holder = if n.kind() == "constructor_invocation" {
                n
            } else {
                child_by_field(n, "type")?
            };
            let constructor = child_by_field(n, "constructor").filter(|c| c.kind() != "new");
            let mut cursor = holder.walk();
            let mut types = holder
                .named_children(&mut cursor)
                .filter(|c| c.kind() == "type_identifier");
            let first = types.next()?;
            match (types.next(), constructor) {
                (None, None) => (None, first),
                (Some(last), None) | (None, Some(last)) => (Some(first), last),
                (Some(_), Some(_)) => return None,
            }
        }
        _ => return None,
    };
    if text(cx, name) != member {
        return None;
    }
    Some(match prefix {
        Some(prefix) => (text(cx, prefix), text(cx, prefix)),
        None => ("", text(cx, name)),
    })
}

pub(super) fn shadowed(cx: &Cx<'_, '_>, site: Node<'_>, name: &str) -> bool {
    cx.ancestors().any(|scope| {
        let inside =
            |field: &str| child_by_field(scope, field).is_some_and(|part| encloses(part, site));
        let open = match scope.kind() {
            "block" => {
                if caught(scope, name, cx) {
                    return true;
                }
                true
            }
            "if_statement" | "if_element" => inside("consequence") || inside("guard"),
            "for_statement" | "for_element" => !inside("value"),
            kind => SCOPES.contains(&kind),
        };
        open && (scope_binds(scope, name, cx) || primary_binds(scope, site, name, cx))
    })
}

fn encloses(outer: Node<'_>, inner: Node<'_>) -> bool {
    outer.start_byte() <= inner.start_byte() && inner.end_byte() <= outer.end_byte()
}

/// Dart 3.13 primary-constructor parameters of a class or enum header: a
/// `final` or `var` parameter declares a field of the whole body, any other
/// is in scope only for the `this` member and non-late instance field
/// initializers.
fn primary_binds(scope: Node<'_>, site: Node<'_>, name: &str, cx: &Cx<'_, '_>) -> bool {
    let Some(parameter) = first_named_child_matching(scope, &["primary_constructor"])
        .and_then(|header| child_by_field(header, "parameters"))
        .and_then(|list| named_parameter(list, name, cx))
    else {
        return false;
    };
    has_anon(parameter, "final") || has_anon(parameter, "var") || primary_initializer(scope, site)
}

fn named_parameter<'t>(list: Node<'t>, name: &str, cx: &Cx<'_, '_>) -> Option<Node<'t>> {
    let mut cursor = list.walk();
    list.named_children(&mut cursor)
        .find_map(|part| match part.kind() {
            "optional_formal_parameters" => named_parameter(part, name, cx),
            "formal_parameter" if binds_directly(part, name, cx) => Some(part),
            _ => None,
        })
}

/// Whether `site` lies in the initializer scope of the primary constructor
/// of `scope`: its `this` member or a non-late instance field initializer.
fn primary_initializer(scope: Node<'_>, site: Node<'_>) -> bool {
    let Some(body) = child_by_field(scope, "body") else {
        return false;
    };
    let mut cursor = body.walk();
    let Some(member) = body
        .named_children(&mut cursor)
        .find(|member| encloses(*member, site))
        .and_then(|member| {
            first_named_child_matching(member, &["declaration", "method_declaration"])
        })
    else {
        return false;
    };
    let holder = match member.kind() {
        "method_declaration" => child_by_field(member, "signature"),
        _ => Some(member),
    };
    holder.is_some_and(|holder| has_child_kind(holder, "primary_constructor_body_signature"))
        || (member.kind() == "declaration"
            && has_child_kind(member, "initialized_identifier_list")
            && !has_anon(member, "static")
            && !has_anon(member, "late"))
}

fn caught(block: Node<'_>, name: &str, cx: &Cx<'_, '_>) -> bool {
    let mut previous = block.prev_named_sibling();
    while let Some(comment) = previous.filter(|n| COMMENTS.contains(&n.kind())) {
        previous = comment.prev_named_sibling();
    }
    previous.is_some_and(|clause| {
        clause.kind() == "catch_clause" && any_named_child(clause, |id| text(cx, id) == name)
    })
}

/// Whether `scope` itself declares `name`: its members, locals, parameters
/// and pattern variables, without entering nested scopes.
fn scope_binds(scope: Node<'_>, name: &str, cx: &Cx<'_, '_>) -> bool {
    let parameters =
        scope.kind().ends_with("_declaration") || scope.kind() == "function_expression";
    let mut cursor = scope.walk();
    loop {
        let node = cursor.node();
        let kind = node.kind();
        let loop_variable = node == scope && matches!(kind, "for_statement" | "for_element");
        if (DECLARATIONS.contains(&kind) || loop_variable) && declares(node, name, cx) {
            return true;
        }
        if matches!(kind, "formal_parameter" | "identifier_list" | "type_alias")
            && binds_directly(node, name, cx)
        {
            return true;
        }
        let descend = node == scope
            || (parameters && PARAMETER_PARTS.contains(&kind))
            || STRUCTURE.contains(&kind);
        if descend && cursor.goto_first_child() {
            continue;
        }
        while !cursor.goto_next_sibling() {
            if !cursor.goto_parent() {
                return false;
            }
        }
    }
}

/// Whether a direct identifier of `node`, or the name of its `this.` or
/// `super.` formal, is `name`.
fn binds_directly(node: Node<'_>, name: &str, cx: &Cx<'_, '_>) -> bool {
    any_named_child(node, |part| match part.kind() {
        "identifier" | "type_identifier" => text(cx, part) == name,
        "field_formal_parameter" | "super_formal_parameter" => declares(part, name, cx),
        _ => false,
    })
}

fn declares(node: Node<'_>, name: &str, cx: &Cx<'_, '_>) -> bool {
    child_by_field(node, "name").is_some_and(|id| text(cx, id) == name)
}
