use std::collections::HashSet;

use sloplint_core::facts::Pos;
use tree_sitter::Node;

use crate::hooks::{
    Cx, FileSetKind, first_of_kind, has_child_kind, named_children, pos_of, rfind_named_child, text,
};
use crate::lang::java::sleeps::{scopes, thread_receiver};

#[derive(Clone, Copy, PartialEq, Eq)]
enum ImportForm {
    Type,
    Function,
}

pub(crate) fn blocking_sleep(n: Node<'_>, cx: &Cx<'_, '_>) -> Option<Pos> {
    if n.kind() != "call_expression" || has_child_kind(n, "type_arguments") {
        return None;
    }
    if has_child_kind(n, "annotated_lambda") {
        return None;
    }
    let callee = callee_node(n)?;
    let (form, name) = match callee.kind() {
        "identifier" => (ImportForm::Function, text(cx, callee)),
        "navigation_expression" => {
            if let Some(standard) = thread_receiver(cx, callee) {
                (ImportForm::Type, standard)
            } else {
                let method = rfind_named_child(callee, |c| c.kind() == "identifier")?;
                let receiver = first_code(callee)?;
                if receiver.kind() != "identifier" || text(cx, method) != "sleep" {
                    return None;
                }
                (ImportForm::Type, text(cx, receiver))
            }
        }
        _ => return None,
    };
    let slot = match form {
        ImportForm::Type => FileSetKind::SleepModules,
        ImportForm::Function => FileSetKind::SleepFunctions,
    };
    if cx
        .file_names(slot, || imported_names(cx, form))
        .binary_search(&name)
        .is_err()
    {
        return None;
    }
    let args = call_args(n);
    if args.len() != 1 && args.len() != 2 {
        return None;
    }
    let millis = integer_value(args[0], cx);
    let nanos = args.get(1).and_then(|arg| integer_value(*arg, cx));
    if millis.is_some_and(|value| value < 0)
        || nanos.is_some_and(|value| !(0..=999_999).contains(&value))
        || (millis == Some(0) && (args.len() == 1 || nanos == Some(0)))
    {
        return None;
    }
    let shadowed = match name {
        "Thread" => scopes::shadowed(cx, n, "Thread", "import"),
        "java.lang.Thread" => scopes::shadowed(cx, n, "java", "import"),
        alias => shadowed_at(n, cx, alias),
    };
    if shadowed {
        return None;
    }
    Some(pos_of(n))
}

fn callee_node(n: Node<'_>) -> Option<Node<'_>> {
    let mut cursor = n.walk();
    n.children(&mut cursor).find(|child| {
        child.is_named()
            && !matches!(
                child.kind(),
                "value_arguments" | "annotated_lambda" | "type_arguments"
            )
            && child.kind() != "line_comment"
            && child.kind() != "block_comment"
    })
}

fn first_code(n: Node<'_>) -> Option<Node<'_>> {
    let mut cursor = n.walk();
    n.children(&mut cursor).find(|child| {
        child.is_named() && child.kind() != "line_comment" && child.kind() != "block_comment"
    })
}

fn call_args(n: Node<'_>) -> Vec<Node<'_>> {
    let Some(list) = first_of_kind(n, &["value_arguments"]) else {
        return Vec::new();
    };
    named_children(list)
        .into_iter()
        .filter(|child| child.kind() == "value_argument")
        .collect()
}

fn arg_expression(arg: Node<'_>) -> Option<Node<'_>> {
    rfind_named_child(arg, |child| {
        child.kind() != "line_comment" && child.kind() != "block_comment"
    })
}

fn imported_names<'s>(cx: &Cx<'_, 's>, wanted: ImportForm) -> Vec<&'s str> {
    let Some(root) = cx.root() else {
        return Vec::new();
    };
    let mut rebound = HashSet::new();
    let mut explicit_thread = false;
    let mut thread_aliases: Vec<&'s str> = Vec::new();
    let mut static_sleep = false;
    let mut sleep_aliases: Vec<&'s str> = Vec::new();
    let mut wildcard_type = false;
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        if node.kind() == "import" {
            let Some(qualified) = first_of_kind(node, &["qualified_identifier"]) else {
                continue;
            };
            let path = text(cx, qualified);
            let wildcard = has_child_kind(node, "*");
            let alias = named_children(node)
                .into_iter()
                .find(|child| child.kind() == "identifier")
                .map(|id| text(cx, id));
            if wildcard {
                if !is_stdlib_wildcard(path) {
                    wildcard_type = true;
                }
                continue;
            }
            match (path, alias) {
                ("java.lang.Thread", None) => explicit_thread = true,
                ("java.lang.Thread", Some(alias)) => thread_aliases.push(alias),
                ("java.lang.Thread.sleep", None) => static_sleep = true,
                ("java.lang.Thread.sleep", Some(alias)) => sleep_aliases.push(alias),
                (_, alias) => {
                    if let Some(name) = alias.or_else(|| path.rsplit('.').next()) {
                        rebound.insert(name);
                    }
                }
            }
            continue;
        }
        declared_names(node, cx, &mut rebound);
        stack.extend(named_children(node));
    }
    let mut names = Vec::new();
    if wanted == ImportForm::Type {
        names.push("java.lang.Thread");
        if !wildcard_type || explicit_thread {
            names.push("Thread");
        }
        names.extend(
            thread_aliases
                .into_iter()
                .filter(|alias| !rebound.contains(alias)),
        );
    } else if static_sleep && !rebound.contains("sleep") && !wildcard_type {
        names.push("sleep");
        names.extend(
            sleep_aliases
                .into_iter()
                .filter(|alias| !rebound.contains(alias)),
        );
    } else {
        names.extend(
            sleep_aliases
                .into_iter()
                .filter(|alias| !rebound.contains(alias) && !wildcard_type),
        );
    }
    names.sort_unstable();
    names.dedup();
    names
}

fn is_stdlib_wildcard(path: &str) -> bool {
    matches!(path, "java.lang" | "kotlin" | "kotlin.collections")
        || path.starts_with("kotlin.")
        || path.starts_with("java.")
        || path.starts_with("javax.")
}

fn declared_names<'s>(n: Node<'_>, cx: &Cx<'_, 's>, out: &mut HashSet<&'s str>) {
    match n.kind() {
        "function_declaration" | "class_declaration" | "object_declaration" | "type_alias" => {
            let field = if n.kind() == "type_alias" {
                "type"
            } else {
                "name"
            };
            if let Some(name) = n.child_by_field_name(field) {
                out.insert(text(cx, name));
            }
        }
        _ => {}
    }
}

fn shadowed_at(n: Node<'_>, cx: &Cx<'_, '_>, name: &str) -> bool {
    let mut child = n;
    let mut grandchild = n;
    let mut has_instance = true;
    while let Some(scope) = child.parent() {
        let bound = match scope.kind() {
            "class_body" | "enum_class_body" => {
                has_instance = has_instance && scopes::captures_instance(child, grandchild, cx);
                has_instance
                    && (properties_bind(scope, cx, name)
                        || constructor_parameter(scope, cx, name)
                            .is_some_and(|param| member_sees_parameter(child, grandchild, param)))
            }
            "delegation_specifiers" => constructor_parameter(scope, cx, name).is_some(),
            _ => scope_binds(scope, cx, name) || preceding_sibling_binds(child, cx, name),
        };
        if bound {
            return true;
        }
        grandchild = child;
        child = scope;
    }
    false
}

fn scope_binds(scope: Node<'_>, cx: &Cx<'_, '_>, name: &str) -> bool {
    match scope.kind() {
        "function_declaration" | "secondary_constructor" => {
            type_params_bind(scope, cx, name)
                || super::funcs::function_params(cx, scope)
                    .iter()
                    .any(|param| param.name == name)
        }
        "lambda_literal" | "anonymous_function" => super::funcs::closure_head(cx, scope)
            .is_some_and(|head| head.params.iter().any(|param| param.name == name)),
        "for_statement" | "when_expression" => {
            let mut names = Vec::new();
            super::items::shadow_names(cx, scope, &mut names);
            names.contains(&name)
        }
        "catch_block" => {
            first_of_kind(scope, &["identifier"]).is_some_and(|id| text(cx, id) == name)
        }
        "class_declaration" => {
            type_params_bind(scope, cx, name)
                || first_of_kind(scope, &["class_body", "enum_class_body"])
                    .and_then(|body| first_of_kind(body, &["companion_object"]))
                    .and_then(|companion| first_of_kind(companion, &["class_body"]))
                    .is_some_and(|body| properties_bind(body, cx, name))
        }
        "source_file" => properties_bind(scope, cx, name),
        _ => false,
    }
}

fn properties_bind(scope: Node<'_>, cx: &Cx<'_, '_>, name: &str) -> bool {
    let mut cursor = scope.walk();
    scope
        .named_children(&mut cursor)
        .any(|child| child.kind() == "property_declaration" && decl_binds(child, cx, name))
}

fn constructor_parameter<'t>(scope: Node<'t>, cx: &Cx<'_, '_>, name: &str) -> Option<Node<'t>> {
    let ctor = first_of_kind(scope.parent()?, &["primary_constructor"])?;
    let params = first_of_kind(ctor, &["class_parameters"])?;
    let mut cursor = params.walk();
    params
        .named_children(&mut cursor)
        .find(|param| param.kind() == "class_parameter" && decl_binds(*param, cx, name))
}

fn member_sees_parameter(member: Node<'_>, child: Node<'_>, param: Node<'_>) -> bool {
    has_child_kind(param, "val")
        || has_child_kind(param, "var")
        || member.kind() == "anonymous_initializer"
        || (member.kind() == "property_declaration" && !matches!(child.kind(), "getter" | "setter"))
}

fn type_params_bind(scope: Node<'_>, cx: &Cx<'_, '_>, name: &str) -> bool {
    let Some(list) = first_of_kind(scope, &["type_parameters"]) else {
        return false;
    };
    named_children(list).into_iter().any(|param| {
        param.kind() == "type_parameter"
            && first_of_kind(param, &["identifier"]).is_some_and(|id| text(cx, id) == name)
    })
}

fn preceding_sibling_binds(child: Node<'_>, cx: &Cx<'_, '_>, name: &str) -> bool {
    let mut sibling = child.prev_sibling();
    while let Some(node) = sibling {
        if node.is_named() && decl_binds(node, cx, name) {
            return true;
        }
        sibling = node.prev_sibling();
    }
    false
}

fn decl_binds(node: Node<'_>, cx: &Cx<'_, '_>, name: &str) -> bool {
    match node.kind() {
        "property_declaration" => named_children(node)
            .into_iter()
            .any(|child| variable_binds(child, cx, name)),
        "variable_declaration" | "parameter" | "class_parameter" => {
            first_of_kind(node, &["identifier"]).is_some_and(|id| text(cx, id) == name)
        }
        "multi_variable_declaration" => named_children(node)
            .into_iter()
            .any(|child| variable_binds(child, cx, name)),
        "function_declaration" | "class_declaration" | "object_declaration" => node
            .child_by_field_name("name")
            .is_some_and(|id| text(cx, id) == name),
        "type_alias" => node
            .child_by_field_name("type")
            .is_some_and(|id| text(cx, id) == name),
        _ => false,
    }
}

fn variable_binds(node: Node<'_>, cx: &Cx<'_, '_>, name: &str) -> bool {
    match node.kind() {
        "variable_declaration" => {
            first_of_kind(node, &["identifier"]).is_some_and(|id| text(cx, id) == name)
        }
        "multi_variable_declaration" => named_children(node)
            .into_iter()
            .any(|child| variable_binds(child, cx, name)),
        _ => false,
    }
}

fn integer_value(mut n: Node<'_>, cx: &Cx<'_, '_>) -> Option<i64> {
    let mut negative = false;
    loop {
        n = match n.kind() {
            "parenthesized_expression" => first_code(n)?,
            "unary_expression" => {
                let operator = n.child_by_field_name("operator")?;
                let operator_text = text(cx, operator);
                if !matches!(operator_text, "+" | "-") {
                    return None;
                }
                negative ^= operator_text == "-";
                n.child_by_field_name("argument")?
            }
            "number_literal" => return literal_value(n, cx, negative),
            "value_argument" => arg_expression(n)?,
            _ => return None,
        };
    }
}

fn literal_value(n: Node<'_>, cx: &Cx<'_, '_>, negative: bool) -> Option<i64> {
    let raw = text(cx, n);
    let trimmed = raw.trim_end_matches(['l', 'L', 'u', 'U', 'f', 'F']);
    let (radix, digits) = if let Some(hex) = trimmed
        .strip_prefix("0x")
        .or_else(|| trimmed.strip_prefix("0X"))
    {
        (16u32, hex)
    } else if let Some(bin) = trimmed
        .strip_prefix("0b")
        .or_else(|| trimmed.strip_prefix("0B"))
    {
        (2u32, bin)
    } else {
        (10u32, trimmed)
    };
    if digits.is_empty() {
        return None;
    }
    let value = digits
        .bytes()
        .filter(|byte| *byte != b'_')
        .try_fold(0_i64, |value, byte| {
            let digit = char::from(byte).to_digit(radix)?;
            value
                .checked_mul(i64::from(radix))?
                .checked_add(i64::from(digit))
        })?;
    Some(if negative {
        value.checked_neg()?
    } else {
        value
    })
}
