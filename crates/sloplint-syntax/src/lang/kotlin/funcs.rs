use sloplint_core::facts::{Param, PrimitiveKind, Visibility};
use tree_sitter::Node;

use super::{
    calls::callee_node, first_code, is_comment, modifiers_of, stricter_visibility, type_after_colon,
};
use crate::hooks::{
    Cx, FunctionHead, child_by_field, first_of_kind, named_children, only_named_child_matching,
    pos_of, preceding_comments, region_of, rfind_named_child, text,
};

use super::COMMENTS;

pub(crate) fn primitive_of(ty: &str) -> PrimitiveKind {
    let stepped = ty.trim().trim_end_matches('?').trim();
    if stepped.contains('<') || stepped.contains(' ') || stepped.contains('(') {
        return PrimitiveKind::Other;
    }
    match stepped.rsplit('.').next().unwrap_or(stepped) {
        "String" => PrimitiveKind::Str,
        "Boolean" => PrimitiveKind::Bool,
        "Int" | "Long" | "Short" | "Byte" | "Char" | "UInt" | "ULong" | "UShort" | "UByte" => {
            PrimitiveKind::Int
        }
        "Float" | "Double" => PrimitiveKind::Float,
        _ => PrimitiveKind::Other,
    }
}

fn default_value(n: Node<'_>) -> Option<Node<'_>> {
    let mut sib = n.next_sibling();
    while let Some(s) = sib {
        if s.is_named() {
            return None;
        }
        if s.kind() == "=" {
            let mut value = s.next_sibling();
            while let Some(v) = value {
                if v.is_named() {
                    return (!is_comment(v)).then_some(v);
                }
                value = v.next_sibling();
            }
            return None;
        }
        sib = s.next_sibling();
    }
    None
}

fn is_variadic(cx: &Cx<'_, '_>, parameter: Node<'_>) -> bool {
    let mut prev = parameter.prev_sibling();
    while let Some(p) = prev {
        if p.kind() == "parameter_modifiers" {
            return named_children(p)
                .into_iter()
                .any(|child| child.kind() == "parameter_modifier" && text(cx, child) == "vararg");
        }
        if p.is_named() {
            return false;
        }
        prev = p.prev_sibling();
    }
    false
}

fn build_param<'s>(cx: &Cx<'_, 's>, parameter: Node<'_>) -> Option<Param<'s>> {
    let name = text(cx, first_of_kind(parameter, &["identifier"])?);
    let ty = type_after_colon(parameter).map(|ty| text(cx, ty));
    let default = default_value(parameter);
    Some(Param {
        name,
        ty,
        primitive_kind: primitive_of(ty.unwrap_or("")),
        has_default: default.is_some(),
        bool_default: default.is_some_and(|d| matches!(text(cx, d), "true" | "false")),
        keyword_only: false,
        is_variadic: is_variadic(cx, parameter),
    })
}

pub(crate) fn function_params<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> Vec<Param<'s>> {
    if n.kind() == "primary_constructor" {
        return first_of_kind(n, &["class_parameters"]).map_or_else(Vec::new, |list| {
            named_children(list)
                .into_iter()
                .filter(|child| child.kind() == "class_parameter")
                .filter_map(|parameter| build_param(cx, parameter))
                .collect()
        });
    }
    let Some(list) = first_of_kind(n, &["function_value_parameters"]) else {
        return Vec::new();
    };
    named_children(list)
        .into_iter()
        .filter(|child| child.kind() == "parameter" || child.kind() == "identifier")
        .filter_map(|parameter| {
            if parameter.kind() == "parameter" {
                return build_param(cx, parameter);
            }
            // Untyped anonymous-function params (`fun(x) = x`) emit a bare
            // identifier; it still binds a name, so it must count as a param.
            // A default value (`t: Long = DEFAULT`) also lands as a bare
            // identifier sibling, so only `(`- or `,`-led identifiers count.
            // Comments and parameter modifiers sit between the delimiter and
            // the name (`fun(/* c */ x)`, `fun(@Anno y)`), so skip them too.
            let mut delimiter = parameter.prev_sibling();
            while let Some(node) = delimiter {
                if matches!(
                    node.kind(),
                    "line_comment" | "block_comment" | "parameter_modifiers" | "annotation"
                ) {
                    delimiter = node.prev_sibling();
                } else {
                    break;
                }
            }
            if !matches!(delimiter.map(|s| s.kind()), Some("(" | ",")) {
                return None;
            }
            let default = default_value(parameter);
            Some(Param {
                name: text(cx, parameter),
                ty: None,
                primitive_kind: PrimitiveKind::Other,
                has_default: default.is_some(),
                bool_default: default.is_some_and(|d| matches!(text(cx, d), "true" | "false")),
                keyword_only: false,
                is_variadic: false,
            })
        })
        .collect()
}

fn lambda_param<'s>(cx: &Cx<'_, 's>, decl: Node<'_>) -> Option<Param<'s>> {
    let name = text(cx, first_of_kind(decl, &["identifier"])?);
    let ty = first_of_kind(decl, &["type"]).map(|ty| text(cx, ty));
    Some(Param {
        name,
        ty,
        primitive_kind: primitive_of(ty.unwrap_or("")),
        has_default: false,
        bool_default: false,
        keyword_only: false,
        is_variadic: false,
    })
}

fn push_lambda_multi<'s>(cx: &Cx<'_, 's>, params: &mut Vec<Param<'s>>, n: Node<'_>) {
    for inner in named_children(n) {
        if inner.kind() == "variable_declaration" {
            params.extend(lambda_param(cx, inner));
        }
    }
}

fn push_lambda_child<'s>(cx: &Cx<'_, 's>, params: &mut Vec<Param<'s>>, child: Node<'_>) {
    if child.kind() == "variable_declaration" {
        params.extend(lambda_param(cx, child));
    } else if child.kind() == "multi_variable_declaration" {
        push_lambda_multi(cx, params, child);
    }
}

fn lambda_params<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> Vec<Param<'s>> {
    let Some(list) = first_of_kind(n, &["lambda_parameters"]) else {
        return Vec::new();
    };
    let mut params = Vec::new();
    for child in named_children(list) {
        push_lambda_child(cx, &mut params, child);
    }
    params
}

fn lambda_head<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> FunctionHead<'s> {
    let params = lambda_params(cx, n);
    let implicit = params.is_empty();
    FunctionHead {
        shadow_params: implicit.then_some("it").into_iter().collect(),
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
        sole_call: None,
    }
}

fn fun_head<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> FunctionHead<'s> {
    FunctionHead {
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
        params: function_params(cx, n),
        receiver: None,
        return_type: None,
        missing_annotations: Vec::new(),
        doc: Vec::new(),
        doc_pos: None,
        sole_call: None,
    }
}

pub(crate) fn closure_head<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> Option<FunctionHead<'s>> {
    match n.kind() {
        "lambda_literal" => Some(lambda_head(cx, n)),
        "anonymous_function" => Some(fun_head(cx, n)),
        _ => None,
    }
}

fn statement_call(statement: Node<'_>) -> Option<usize> {
    match statement.kind() {
        "call_expression" => Some(statement.id()),
        "return_expression" => rfind_named_child(statement, |child| {
            child.kind() != "line_comment" && child.kind() != "block_comment"
        })
        .filter(|inner| inner.kind() == "call_expression")
        .map(|inner| inner.id()),
        _ => None,
    }
}

fn block_call(block: Node<'_>) -> Option<usize> {
    let only = only_named_child_matching(block, |c| {
        c.kind() != "line_comment" && c.kind() != "block_comment"
    })?;
    statement_call(only)
}

fn sole_call_of(n: Node<'_>) -> Option<usize> {
    if n.kind() == "secondary_constructor" {
        return first_of_kind(n, &["block"]).and_then(block_call);
    }
    let body = first_of_kind(n, &["function_body"])?;
    let inner = first_code(body)?;
    if inner.kind() == "block" {
        block_call(inner)
    } else {
        (inner.kind() == "call_expression").then(|| inner.id())
    }
}

fn expression_body(n: Node<'_>) -> bool {
    first_of_kind(n, &["function_body"])
        .and_then(first_code)
        .is_some_and(|inner| inner.kind() != "block")
}

fn scope_flags(cx: &Cx<'_, '_>) -> (Visibility, bool) {
    let mut cap = Visibility::Exported;
    let mut nested = false;
    for p in cx.ancestors() {
        match p.kind() {
            "object_literal" => cap = Visibility::Private,
            "class_declaration" | "object_declaration" | "companion_object" => {
                cap = stricter_visibility(cap, modifiers_of(cx, p).visibility);
            }
            "function_declaration"
            | "secondary_constructor"
            | "lambda_literal"
            | "anonymous_function"
            | "anonymous_initializer"
            | "block"
                if !nested =>
            {
                nested = true;
            }
            _ => {}
        }
        if cap == Visibility::Private && nested {
            break;
        }
    }
    (cap, nested)
}

/// The JVM starts `main()` or `main` with program arguments when it returns nothing.
fn plain_type(ty: &str) -> String {
    ty.replace(' ', "").replace("kotlin.", "")
}

fn takes_program_parameters(params: &[Param<'_>]) -> bool {
    if params.is_empty() {
        return true;
    }
    let [only] = params else {
        return false;
    };
    match only.ty.map(plain_type).as_deref() {
        Some("Array<String>") => !only.is_variadic,
        Some("String") => only.is_variadic,
        _ => false,
    }
}

fn unit_sequence(cx: &Cx<'_, '_>, sequence: Node<'_>) -> bool {
    let Some(last) = rfind_named_child(sequence, |child| {
        !is_comment(child) && child.kind() != "lambda_parameters"
    }) else {
        return true;
    };
    unit_expression(cx, last)
}

fn unit_block(cx: &Cx<'_, '_>, block: Node<'_>) -> bool {
    unit_sequence(cx, block)
}

fn if_branches(expression: Node<'_>) -> Option<(Node<'_>, Option<Node<'_>>)> {
    let condition = child_by_field(expression, "condition")?;
    let mut cursor = expression.walk();
    let mut children = expression.children(&mut cursor);
    children.find(|child| *child == condition)?;
    let consequence = children.find(|child| child.is_named() && !is_comment(*child))?;
    let alternative = children
        .find(|child| !child.is_named() && child.kind() == "else")
        .and_then(|_| children.find(|child| child.is_named() && !is_comment(*child)));
    Some((consequence, alternative))
}

fn unit_if(cx: &Cx<'_, '_>, expression: Node<'_>) -> bool {
    let Some((consequence, alternative)) = if_branches(expression) else {
        return false;
    };
    unit_expression(cx, consequence) && alternative.is_none_or(|branch| unit_expression(cx, branch))
}

fn unit_try(cx: &Cx<'_, '_>, expression: Node<'_>) -> bool {
    let mut saw_result = false;
    for child in named_children(expression) {
        let block = match child.kind() {
            "block" => Some(child),
            "catch_block" => first_of_kind(child, &["block"]),
            _ => None,
        };
        if let Some(block) = block {
            saw_result = true;
            if !unit_block(cx, block) {
                return false;
            }
        }
    }
    saw_result
}

fn unit_scope_call(cx: &Cx<'_, '_>, expression: Node<'_>) -> bool {
    let Some(callee) = callee_node(expression).map(|node| text(cx, node)) else {
        return false;
    };
    let compact: String = callee.chars().filter(|ch| !ch.is_whitespace()).collect();
    if compact != "run" && !compact.ends_with(".run") {
        return false;
    }
    first_of_kind(expression, &["annotated_lambda", "lambda_literal"])
        .is_some_and(|lambda| unit_expression(cx, lambda))
}

fn unit_call(callee: &str) -> bool {
    if callee.contains("?.") {
        return false;
    }
    let compact: String = callee.chars().filter(|ch| !ch.is_whitespace()).collect();
    matches!(
        compact.as_str(),
        "print" | "println" | "printStackTrace" | "exitProcess"
    ) || compact.ends_with(".printStackTrace")
        || {
            let system = compact.strip_prefix("java.lang.").unwrap_or(&compact);
            matches!(
                system,
                "System.out.print"
                    | "System.out.println"
                    | "System.err.print"
                    | "System.err.println"
            ) || system.ends_with(".System.out.print")
                || system.ends_with(".System.out.println")
                || system.ends_with(".System.err.print")
                || system.ends_with(".System.err.println")
        }
}

fn unit_expression(cx: &Cx<'_, '_>, expression: Node<'_>) -> bool {
    match expression.kind() {
        "call_expression" => {
            callee_node(expression).is_some_and(|callee| unit_call(text(cx, callee)))
                || unit_scope_call(cx, expression)
        }
        "annotated_lambda" => first_of_kind(expression, &["lambda_literal"])
            .is_some_and(|lambda| unit_expression(cx, lambda)),
        "lambda_literal" | "statements" => unit_sequence(cx, expression),
        "if_expression" => unit_if(cx, expression),
        "try_expression" => unit_try(cx, expression),
        "block" => unit_block(cx, expression),
        "assignment" | "return_expression" | "throw_expression" => true,
        kind if kind.ends_with("_declaration") => true,
        _ => false,
    }
}

fn unit_return(cx: &Cx<'_, '_>, n: Node<'_>, return_type: Option<&str>) -> bool {
    if let Some(ty) = return_type {
        return plain_type(ty) == "Unit";
    }
    let Some(body) = first_of_kind(n, &["function_body"]).and_then(first_code) else {
        return true;
    };
    if body.kind() == "block" {
        return true;
    }
    unit_expression(cx, body)
}

pub(crate) fn function_head<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> Option<FunctionHead<'s>> {
    let (name, name_pos) = match n.kind() {
        "function_declaration" => {
            let name = child_by_field(n, "name")?;
            (text(cx, name), pos_of(name))
        }
        "secondary_constructor" => {
            first_of_kind(n, &["block"])?;
            ("constructor", pos_of(n))
        }
        "primary_constructor" => ("constructor", pos_of(n)),
        _ => return None,
    };
    let is_declaration = n.kind() == "function_declaration";
    let return_type = if is_declaration {
        type_after_colon(n).map(|ty| text(cx, ty))
    } else {
        None
    };
    let mut missing: Vec<&'s str> = Vec::new();
    if is_declaration && return_type.is_none() && expression_body(n) {
        missing.push("return");
    }
    let modifiers = modifiers_of(cx, n);
    let (enclosing, nested) = scope_flags(cx);
    let visibility = if nested {
        Visibility::Private
    } else {
        stricter_visibility(modifiers.visibility, enclosing)
    };
    let in_trait = matches!(
        cx.innermost_container(),
        Some(crate::hooks::Container::Trait { .. })
    );
    let (doc, doc_pos) = preceding_comments(cx, n, COMMENTS, &[]);
    let params = function_params(cx, n);
    let program_shape = takes_program_parameters(&params) && unit_return(cx, n, return_type);
    Some(FunctionHead {
        shadow_params: Vec::new(),
        name,
        name_pos,
        visibility,
        signature_forced: modifiers.is_override,
        entry_point: name == "main"
            && program_shape
            && (modifiers.jvm_static || cx.parent().is_some_and(|p| p.kind() == "source_file")),
        in_test: modifiers.role.is_some(),
        is_overload: false,
        is_deprecated: modifiers.is_deprecated,
        is_decorated: modifiers.is_decorated,
        is_trait_item: in_trait,
        region: modifiers.role.map(|role| region_of(n, role)),
        receiver: None,
        params,
        return_type,
        missing_annotations: missing,
        doc,
        doc_pos,
        sole_call: sole_call_of(n),
    })
}
