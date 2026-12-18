//! Function and closure heads for the Dafny adapter.

use sloplint_core::facts::{Param, PrimitiveKind, Visibility};
use tree_sitter::Node;

use super::shapes::{COMMENT_KINDS, is_type_kind, pattern_names, sole_call_in};
use crate::hooks::{
    Cx, FunctionHead, child_by_field, first_named_child_matching, named_children, pos_of,
    preceding_comments, text, trimmed,
};

fn primitive_of(type_node: Node<'_>) -> PrimitiveKind {
    match type_node.kind() {
        "string_type" | "char_type" => PrimitiveKind::Str,
        "bool_type" => PrimitiveKind::Bool,
        "int_type" | "nat_type" => PrimitiveKind::Int,
        "real_type" | "float_type" => PrimitiveKind::Float,
        _ => PrimitiveKind::Other,
    }
}

pub(crate) fn is_bool_literal(node: Node<'_>) -> bool {
    node.kind() == "boolean_literal"
        || (node.kind() == "literal_expression" && node.named_child(0).is_some_and(is_bool_literal))
}

fn param_of<'s>(cx: &Cx<'_, 's>, formal: Node<'_>) -> Option<Param<'s>> {
    let name_node = child_by_field(formal, "name")?;
    let name = trimmed(cx, name_node);
    let mut type_node = None;
    let mut default_node = None;
    for child in named_children(formal) {
        if child.id() == name_node.id() {
            continue;
        }
        if type_node.is_none() && is_type_kind(child.kind()) {
            type_node = Some(child);
        } else {
            default_node = Some(child);
        }
    }
    Some(Param {
        name,
        ty: type_node.map(|ty| trimmed(cx, ty)),
        primitive_kind: type_node.map(primitive_of).unwrap_or(PrimitiveKind::Other),
        has_default: default_node.is_some(),
        bool_default: default_node.is_some_and(is_bool_literal),
        keyword_only: false,
        is_variadic: false,
    })
}

fn lambda_params<'s>(cx: &Cx<'_, 's>, lambda: Node<'_>) -> Vec<Param<'s>> {
    let mut params = Vec::new();
    for child in named_children(lambda) {
        match child.kind() {
            "formal" => {
                if let Some(param) = param_of(cx, child) {
                    params.push(param);
                }
            }
            "case_pattern" => {
                let mut names = Vec::new();
                pattern_names(cx, child, &mut names);
                params.extend(names.into_iter().map(|(name, _)| Param {
                    name,
                    ty: None,
                    primitive_kind: PrimitiveKind::Other,
                    has_default: false,
                    bool_default: false,
                    keyword_only: false,
                    is_variadic: false,
                }));
            }
            "identifier" => params.push(Param {
                name: text(cx, child),
                ty: None,
                primitive_kind: PrimitiveKind::Other,
                has_default: false,
                bool_default: false,
                keyword_only: false,
                is_variadic: false,
            }),
            _ => {}
        }
    }
    params
}

fn formals_params<'s>(cx: &Cx<'_, 's>, formals: Node<'_>) -> Vec<Param<'s>> {
    named_children(formals)
        .into_iter()
        .filter(|child| child.kind() == "formal")
        .filter_map(|formal| param_of(cx, formal))
        .collect()
}

fn is_dafny_deprecated(doc: &[&str]) -> bool {
    doc.iter()
        .any(|line| line.to_lowercase().contains("deprecat"))
}

/// Dafny rejects declared names that begin with `_`, so reach comes from the
/// export sets a module declares or inherits from the modules it refines or
/// replaces: a chain without any exports everything, and one with them
/// exports only what a `provides` or `reveals` list names or covers with `*`.
/// A base module this file does not define hides its sets, so its heirs'
/// declarations stay exported.
pub(crate) fn dafny_visibility(cx: &Cx<'_, '_>, decl: Node<'_>, name: &str) -> Visibility {
    let mut owner = None;
    let mut scope = decl.parent();
    if let Some(member) = scope.filter(|node| node.kind() == "class_member") {
        let owner_decl = member.parent();
        owner = owner_decl
            .and_then(|node| child_by_field(node, "name"))
            .map(|id| text(cx, id));
        scope = owner_decl.and_then(|node| node.parent());
    }
    let Some(module) = scope
        .filter(|node| node.kind() == "module_body")
        .and_then(|body| body.parent())
    else {
        return Visibility::Exported;
    };
    let Some(exports) = export_chain(cx, module) else {
        return Visibility::Exported;
    };
    if exports.is_empty()
        || exports
            .iter()
            .any(|export| export_lists(cx, *export, owner, name))
    {
        Visibility::Exported
    } else {
        Visibility::Restricted
    }
}

/// The export declarations `module` makes or inherits through `refines` and
/// `replaces`, or `None` when a base module is not defined in this file.
fn export_chain<'t>(cx: &Cx<'_, '_>, module: Node<'t>) -> Option<Vec<Node<'t>>> {
    let mut exports = Vec::new();
    let mut seen = Vec::new();
    let mut current = module;
    loop {
        if seen.contains(&current.id()) {
            return None;
        }
        seen.push(current.id());
        if let Some(body) = first_named_child_matching(current, &["module_body"]) {
            exports.extend(
                named_children(body)
                    .into_iter()
                    .filter(|node| node.kind() == "module_export"),
            );
        }
        let Some(clause) =
            first_named_child_matching(current, &["refines_clause", "replaces_clause"])
        else {
            return Some(exports);
        };
        current = base_module(cx, current, clause)?;
    }
}

/// Resolves a `refines` or `replaces` target as Dafny does: the first segment
/// through the enclosing module scopes outward, each later segment inside the
/// module found. A target bound by an import, a prefix-named module, or
/// another file stays unresolved.
fn base_module<'t>(cx: &Cx<'_, '_>, module: Node<'t>, clause: Node<'t>) -> Option<Node<'t>> {
    let mut path = path_segments(cx, first_named_child_matching(clause, &["qualified_name"])?);
    let first = path.next()?;
    let mut scope = module;
    let mut base = loop {
        let container = plain_module(cx, scope)?.parent()?;
        if let Some(bound) = binding(cx, container, first) {
            break bound;
        }
        scope = container.parent()?;
    };
    for segment in path {
        let body = first_named_child_matching(plain_module(cx, base)?, &["module_body"])?;
        base = binding(cx, body, segment)?;
    }
    plain_module(cx, base)
}

/// The module definition or import that binds `name` directly in `scope`. A
/// prefix-named `module name.Sub` binds `name` too, unless a definition of
/// `name` itself sits beside it.
fn binding<'t>(cx: &Cx<'_, '_>, scope: Node<'t>, name: &str) -> Option<Node<'t>> {
    let mut prefixed = None;
    for child in named_children(scope) {
        match child.kind() {
            "module_definition" => {
                let Some(path) = child_by_field(child, "name") else {
                    continue;
                };
                let mut segments = path_segments(cx, path);
                if segments.next() == Some(name) {
                    if segments.next().is_none() {
                        return Some(child);
                    }
                    prefixed = Some(child);
                }
            }
            "module_import" => {
                let local = child_by_field(child, "name")
                    .map(|alias| text(cx, alias))
                    .or_else(|| {
                        first_named_child_matching(child, &["qualified_name"])
                            .and_then(|path| path_segments(cx, path).last())
                    });
                if local == Some(name) {
                    return Some(child);
                }
            }
            _ => {}
        }
    }
    prefixed
}

/// `node` when it is a module definition named by one identifier, the only
/// binding whose contents this file fully shows.
fn plain_module<'t>(cx: &Cx<'_, '_>, node: Node<'t>) -> Option<Node<'t>> {
    let path = child_by_field(node, "name").filter(|_| node.kind() == "module_definition")?;
    path_segments(cx, path).nth(1).is_none().then_some(node)
}

fn path_segments<'s>(cx: &Cx<'_, 's>, path: Node<'_>) -> impl Iterator<Item = &'s str> {
    named_children(path)
        .into_iter()
        .filter(|id| id.kind() == "identifier")
        .map(move |id| text(cx, id))
}

fn export_lists(cx: &Cx<'_, '_>, export: Node<'_>, owner: Option<&str>, name: &str) -> bool {
    let mut listing = false;
    let mut cursor = export.walk();
    for child in export.children(&mut cursor) {
        match child.kind() {
            "provides" | "reveals" => listing = true,
            "extends" => listing = false,
            "export_id" if listing => {
                let Some(path) = first_named_child_matching(child, &["qualified_name"]) else {
                    return true;
                };
                if path_segments(cx, path).eq(owner.into_iter().chain([name])) {
                    return true;
                }
            }
            _ => {}
        }
    }
    false
}

fn return_type_of<'s>(
    cx: &Cx<'_, 's>,
    node: Node<'_>,
    formals: Option<Node<'_>>,
) -> Option<&'s str> {
    let mut seen_formals = 0;
    for child in named_children(node) {
        if child.kind() == "formals" {
            seen_formals += 1;
            if seen_formals == 1 && Some(child.id()) == formals.map(|form| form.id()) {
                // The input parameter list — keep looking for the
                // `returns`/`yields` output list or a `:` return type.
                continue;
            }
            // A second formals list is the `returns`/`yields` output.
            return Some(trimmed(cx, child));
        }
        if is_type_kind(child.kind()) && seen_formals > 0 {
            return Some(trimmed(cx, child));
        }
    }
    None
}

pub(crate) fn function_head<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> Option<FunctionHead<'s>> {
    let name_node = child_by_field(n, "name")?;
    let name = trimmed(cx, name_node);
    if name.is_empty() {
        return None;
    }
    let (doc, doc_pos) = preceding_comments(cx, n, COMMENT_KINDS, &["attribute"]);
    let formals = first_named_child_matching(n, &["formals"]);
    let params = formals
        .map(|form| formals_params(cx, form))
        .unwrap_or_default();
    let is_trait_item = cx.ancestors().any(|a| a.kind() == "trait_decl");
    Some(FunctionHead {
        shadow_params: Vec::new(),
        name,
        name_pos: pos_of(name_node),
        visibility: dafny_visibility(cx, n, name),
        signature_forced: false,
        entry_point: name == "Main",
        in_test: false,
        is_overload: false,
        is_deprecated: is_dafny_deprecated(&doc),
        is_decorated: named_children(n)
            .iter()
            .any(|child| child.kind() == "attribute"),
        is_trait_item,
        region: None,
        params,
        receiver: None,
        return_type: return_type_of(cx, n, formals),
        missing_annotations: Vec::new(),
        doc,
        doc_pos,
        sole_call: sole_call_in(n),
    })
}

pub(crate) fn closure_head<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> FunctionHead<'s> {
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
        params: lambda_params(cx, n),
        receiver: None,
        return_type: None,
        missing_annotations: Vec::new(),
        doc: Vec::new(),
        doc_pos: None,
        sole_call: sole_call_in(n),
    }
}
