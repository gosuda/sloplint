//! Function and closure heads for JavaScript.

use sloplint_core::facts::{Param, PrimitiveKind, Visibility};
use tree_sitter::Node;

use super::ambient::{hoisted_shadows_for, pattern_names};
use super::imports::is_test_path;
use super::jsdoc_params::apply_jsdoc_params;
use super::{COMMENTS, first_code, header_of, parent_kind_is};
use crate::hooks::{
    Cx, FunctionHead, child_by_field, code_children, find_named_child, pos_of, preceding_comments,
    text,
};
use crate::lang::javascript::calls::sole_call_of;

pub(crate) struct HeadSite<'a> {
    pub name: Node<'a>,
    pub node: Node<'a>,
    pub header: Node<'a>,
    pub visibility: Visibility,
    pub body: Node<'a>,
}

pub(crate) fn declared_public(cx: &Cx<'_, '_>, decl: Node<'_>, name: Node<'_>) -> bool {
    parent_kind_is(cx, decl, "export_statement")
        || (parent_kind_is(cx, decl, "program") && cx.is_exported(text(cx, name)))
}

fn exported_class_member(cx: &Cx<'_, '_>, member: Node<'_>) -> bool {
    cx.parent_of(member)
        .filter(|body| body.kind() == "class_body")
        .and_then(|body| cx.parent_of(body))
        .filter(|class| matches!(class.kind(), "class_declaration" | "class"))
        .is_some_and(|class| class_exported(cx, class))
}

fn class_exported(cx: &Cx<'_, '_>, class: Node<'_>) -> bool {
    if class.kind() == "class_declaration" {
        return child_by_field(class, "name").is_some_and(|name| declared_public(cx, class, name));
    }
    if cx
        .parent_of(class)
        .is_some_and(|parent| parent.kind() == "export_statement")
    {
        return true;
    }
    export_assignment(cx, class).is_some()
}

pub(crate) fn visibility_of(public: bool) -> Visibility {
    if public {
        Visibility::Exported
    } else {
        Visibility::Private
    }
}

fn plain_param<'s>(cx: &Cx<'_, 's>, name: Node<'_>) -> Param<'s> {
    Param {
        name: text(cx, name),
        ty: None,
        primitive_kind: PrimitiveKind::Other,
        has_default: false,
        bool_default: false,
        keyword_only: false,
        is_variadic: false,
    }
}

fn formal_param<'s>(cx: &Cx<'_, 's>, param: Node<'_>) -> Option<Param<'s>> {
    match param.kind() {
        "identifier" | "object_pattern" | "array_pattern" => Some(plain_param(cx, param)),
        "assignment_pattern" => {
            let left = child_by_field(param, "left")?;
            let right = child_by_field(param, "right")?;
            Some(Param {
                name: text(cx, left),
                ty: None,
                primitive_kind: PrimitiveKind::Other,
                has_default: true,
                bool_default: matches!(right.kind(), "true" | "false"),
                keyword_only: false,
                is_variadic: false,
            })
        }
        "rest_pattern" => {
            let name = first_code(param).map_or_else(|| text(cx, param), |inner| text(cx, inner));
            Some(Param {
                name,
                ty: None,
                primitive_kind: PrimitiveKind::Other,
                has_default: false,
                bool_default: false,
                keyword_only: false,
                is_variadic: true,
            })
        }
        _ => None,
    }
}

pub(crate) fn formal_params<'s>(cx: &Cx<'_, 's>, list: Node<'_>) -> Vec<Param<'s>> {
    code_children(list)
        .into_iter()
        .filter_map(|param| formal_param(cx, param))
        .collect()
}

fn shadow_formal_param<'s>(cx: &Cx<'_, 's>, param: Node<'_>, out: &mut Vec<&'s str>) {
    match param.kind() {
        "object_pattern" | "array_pattern" | "rest_pattern" => {
            pattern_names(cx, param, out);
        }
        "assignment_pattern" => {
            if let Some(left) = child_by_field(param, "left") {
                shadow_formal_param(cx, left, out);
            }
        }
        _ => {}
    }
}

pub(crate) fn shadow_param_names<'s>(cx: &Cx<'_, 's>, list: Node<'_>) -> Vec<&'s str> {
    let mut out = Vec::new();
    for param in code_children(list) {
        shadow_formal_param(cx, param, &mut out);
    }
    out
}

pub(crate) fn closure_shadow_params<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> Vec<&'s str> {
    if let Some(single) = child_by_field(n, "parameter") {
        let mut out = Vec::new();
        shadow_formal_param(cx, single, &mut out);
        return out;
    }
    child_by_field(n, "parameters").map_or_else(Vec::new, |list| shadow_param_names(cx, list))
}

struct ClosureSite<'a> {
    name: Node<'a>,
    visibility: Visibility,
    header: Node<'a>,
}

fn declarator_site<'a>(
    cx: &Cx<'a, '_>,
    n: Node<'a>,
    declarator: Node<'a>,
) -> Option<ClosureSite<'a>> {
    if child_by_field(declarator, "value")?.id() != n.id() {
        return None;
    }
    let name = child_by_field(declarator, "name").filter(|name| name.kind() == "identifier")?;
    let declaration = cx.parent_of(declarator)?;
    if !matches!(
        declaration.kind(),
        "lexical_declaration" | "variable_declaration"
    ) {
        return None;
    }
    let scope = cx.parent_of(declaration)?;
    let public = match scope.kind() {
        "export_statement" => true,
        "program" => cx.is_exported(text(cx, name)),
        _ => false,
    };
    let header = if scope.kind() == "export_statement" {
        scope
    } else {
        declaration
    };
    Some(ClosureSite {
        name,
        visibility: visibility_of(public),
        header,
    })
}

fn field_site<'a>(cx: &Cx<'_, '_>, n: Node<'a>, field: Node<'a>) -> Option<ClosureSite<'a>> {
    if child_by_field(field, "value")?.id() != n.id() {
        return None;
    }
    let name = child_by_field(field, "property")?;
    let public = exported_class_member(cx, field) && name.kind() != "private_property_identifier";
    Some(ClosureSite {
        name,
        visibility: visibility_of(public),
        header: field,
    })
}

pub(crate) fn object_key<'a>(pair: Node<'a>) -> Option<Node<'a>> {
    let key = child_by_field(pair, "key")?;
    match key.kind() {
        "property_identifier" => Some(key),
        "string" => find_named_child(key, |child| child.kind() == "string_fragment"),
        _ => None,
    }
}

fn pair_site<'a>(cx: &Cx<'a, '_>, n: Node<'a>, pair: Node<'a>) -> Option<ClosureSite<'a>> {
    if child_by_field(pair, "value")?.id() != n.id() {
        return None;
    }
    if let Some(name) = module_exports_key(cx, pair, "key") {
        return Some(ClosureSite {
            name,
            visibility: Visibility::Exported,
            header: pair,
        });
    }
    Some(ClosureSite {
        name: object_key(pair)?,
        visibility: Visibility::Private,
        header: pair,
    })
}

fn module_exports_key<'a>(cx: &Cx<'a, '_>, member: Node<'a>, key: &str) -> Option<Node<'a>> {
    let object = cx
        .parent_of(member)
        .filter(|object| object.kind() == "object")?;
    let assignment = export_assignment(cx, object)?;
    if !child_by_field(assignment, "left").is_some_and(|left| is_module_exports(cx, left)) {
        return None;
    }
    child_by_field(member, key).filter(|name| name.kind() == "property_identifier")
}

fn closure_site<'a>(
    cx: &Cx<'a, '_>,
    n: Node<'a>,
    parent: Option<Node<'a>>,
) -> Option<ClosureSite<'a>> {
    let parent = parent?;
    match parent.kind() {
        "variable_declarator" => declarator_site(cx, n, parent),
        "field_definition" => field_site(cx, n, parent),
        "pair" => pair_site(cx, n, parent),
        _ => None,
    }
}
fn is_module_exports(cx: &Cx<'_, '_>, n: Node<'_>) -> bool {
    n.kind() == "member_expression"
        && child_by_field(n, "object")
            .is_some_and(|object| object.kind() == "identifier" && text(cx, object) == "module")
        && child_by_field(n, "property").is_some_and(|property| {
            property.kind() == "property_identifier" && text(cx, property) == "exports"
        })
}

fn export_property<'a>(cx: &Cx<'a, '_>, assignment: Node<'a>) -> Option<Node<'a>> {
    let left =
        child_by_field(assignment, "left").filter(|left| left.kind() == "member_expression")?;
    if is_module_exports(cx, left) {
        return None;
    }
    let object = child_by_field(left, "object")?;
    if text(cx, object) != "exports" && !is_module_exports(cx, object) {
        return None;
    }
    child_by_field(left, "property").filter(|property| property.kind() == "property_identifier")
}

fn export_assignment<'a>(cx: &Cx<'a, '_>, value: Node<'a>) -> Option<Node<'a>> {
    let assignment = cx
        .parent_of(value)
        .filter(|parent| parent.kind() == "assignment_expression")?;
    if child_by_field(assignment, "right").is_some_and(|right| right.id() != value.id()) {
        return None;
    }
    let statement = cx
        .parent_of(assignment)
        .filter(|node| node.kind() == "expression_statement")?;
    cx.parent_of(statement)
        .filter(|node| node.kind() == "program")?;
    let left = child_by_field(assignment, "left")?;
    if !is_module_exports(cx, left) && export_property(cx, assignment).is_none() {
        return None;
    }
    Some(assignment)
}

fn closure_export_name(n: Node<'_>) -> Option<Node<'_>> {
    child_by_field(n, "name").filter(|name| name.kind() == "identifier")
}

fn exported_closure_head<'s>(
    cx: &Cx<'_, 's>,
    n: Node<'_>,
    header: Node<'_>,
    name: Option<Node<'_>>,
    body: Node<'_>,
) -> FunctionHead<'s> {
    let site = HeadSite {
        name: name.unwrap_or(n),
        node: n,
        header,
        visibility: Visibility::Exported,
        body,
    };
    let mut head = head_for(cx, site, closure_params(cx, n));
    if name.is_none() {
        head.name = "default";
    }
    head.shadow_params = closure_shadow_params(cx, n);
    hoisted_shadows_for(cx, body, &mut head.shadow_params);
    head
}

fn has_decorator(node: Node<'_>) -> bool {
    find_named_child(node, |child| child.kind() == "decorator").is_some()
}

fn is_deprecated_named(node: Node<'_>, doc: &[&str], cx: &Cx<'_, '_>) -> bool {
    if doc.iter().any(|line| line.contains("@deprecated")) {
        return true;
    }
    find_named_child(node, |child| child.kind() == "decorator")
        .is_some_and(|decorator| text(cx, decorator).contains("deprecated"))
}

pub(crate) fn head_for<'s>(
    cx: &Cx<'_, 's>,
    site: HeadSite<'_>,
    mut params: Vec<Param<'s>>,
) -> FunctionHead<'s> {
    let (doc, doc_pos) = preceding_comments(cx, site.header, COMMENTS, &[]);
    if site.visibility == Visibility::Exported {
        apply_jsdoc_params(&mut params, &doc);
    }
    let deprecated = is_deprecated_named(site.node, &doc, cx);
    FunctionHead {
        shadow_params: Vec::new(),
        name: text(cx, site.name),
        name_pos: pos_of(site.name),
        visibility: site.visibility,
        signature_forced: false,
        entry_point: false,
        in_test: is_test_path(cx.path),
        is_overload: false,
        is_deprecated: deprecated,
        is_decorated: has_decorator(site.node),
        is_trait_item: false,
        region: None,
        receiver: None,
        params,
        return_type: None,
        missing_annotations: Vec::new(),
        doc,
        doc_pos,
        sole_call: sole_call_of(site.body),
    }
}

pub(crate) fn closure_params<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> Vec<Param<'s>> {
    if let Some(single) = child_by_field(n, "parameter") {
        return vec![plain_param(cx, single)];
    }
    child_by_field(n, "parameters").map_or_else(Vec::new, |list| formal_params(cx, list))
}

pub(crate) fn function_head<'s>(n: Node<'_>, cx: &Cx<'_, 's>) -> Option<FunctionHead<'s>> {
    let body = child_by_field(n, "body")?;
    let name = child_by_field(n, "name")?;
    let public = if n.kind() == "method_definition" {
        (exported_class_member(cx, n) && name.kind() != "private_property_identifier")
            || module_exports_key(cx, n, "name").is_some()
    } else {
        declared_public(cx, n, name)
    };
    let params =
        child_by_field(n, "parameters").map_or_else(Vec::new, |list| formal_params(cx, list));
    let shadow =
        child_by_field(n, "parameters").map_or_else(Vec::new, |list| shadow_param_names(cx, list));
    let site = HeadSite {
        name,
        node: n,
        header: header_of(cx, n),
        visibility: visibility_of(public),
        body,
    };
    let mut head = head_for(cx, site, params);
    head.shadow_params = shadow;
    hoisted_shadows_for(cx, body, &mut head.shadow_params);
    Some(head)
}

fn anonymous_head<'s>(cx: &Cx<'_, 's>, n: Node<'_>, body: Node<'_>) -> FunctionHead<'s> {
    let mut shadow = closure_shadow_params(cx, n);
    hoisted_shadows_for(cx, body, &mut shadow);
    FunctionHead {
        shadow_params: shadow,
        name: "",
        name_pos: pos_of(n),
        visibility: Visibility::Private,
        signature_forced: false,
        entry_point: false,
        in_test: is_test_path(cx.path),
        is_overload: false,
        is_deprecated: false,
        is_decorated: false,
        is_trait_item: false,
        region: None,
        receiver: None,
        params: closure_params(cx, n),
        return_type: None,
        missing_annotations: Vec::new(),
        doc: Vec::new(),
        doc_pos: None,
        sole_call: sole_call_of(body),
    }
}

fn ungrouped<'a>(
    cx: &Cx<'a, '_>,
    n: Node<'a>,
    parent: Option<Node<'a>>,
) -> (Node<'a>, Option<Node<'a>>) {
    let (mut value, mut parent) = (n, parent);
    while let Some(group) = parent.filter(|node| node.kind() == "parenthesized_expression") {
        value = group;
        parent = cx.parent_of(group);
    }
    (value, parent)
}

pub(crate) fn closure_head<'s>(
    n: Node<'_>,
    parent: Option<Node<'_>>,
    cx: &Cx<'_, 's>,
) -> Option<FunctionHead<'s>> {
    let body = child_by_field(n, "body")?;
    let (value, parent) = ungrouped(cx, n, parent);
    if let Some(found) = closure_site(cx, value, parent) {
        let site = HeadSite {
            name: found.name,
            node: n,
            header: found.header,
            visibility: found.visibility,
            body,
        };
        let mut head = head_for(cx, site, closure_params(cx, n));
        head.shadow_params = closure_shadow_params(cx, n);
        hoisted_shadows_for(cx, body, &mut head.shadow_params);
        if let Some(field) = parent.filter(|p| p.kind() == "field_definition") {
            head.is_decorated = head.is_decorated || has_decorator(field);
            head.is_deprecated = head.is_deprecated || is_deprecated_named(field, &head.doc, cx);
        }
        return Some(head);
    }
    if let Some(exported) = parent.filter(|parent| parent.kind() == "export_statement") {
        let name = closure_export_name(n);
        return Some(exported_closure_head(cx, n, exported, name, body));
    }
    if let Some(assignment) = export_assignment(cx, value) {
        let name = export_property(cx, assignment).or_else(|| closure_export_name(n));
        let header = cx.parent_of(assignment)?;
        return Some(exported_closure_head(cx, n, header, name, body));
    }
    let bound = parent
        .is_some_and(|parent| matches!(parent.kind(), "variable_declarator" | "field_definition"));
    if bound {
        return None;
    }
    Some(anonymous_head(cx, n, body))
}
