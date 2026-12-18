//! Java record constructions that copy every component from one value.

use std::collections::HashSet;

use sloplint_core::facts::FieldCopy;
use tree_sitter::Node;

use super::calls::struct_copy;
use super::sleeps::{bound_names, is_type_declaration};
use super::{COMMENTS, has_keyword};
use crate::hooks::{
    Cx, FileSetKind, any_named_child, child_by_field, count_named_child, find_named_child,
    first_named_child_matching, first_of_kind, has_child_kind, narrow, pos_of, text,
};

const BODIES: &[&str] = &[
    "program",
    "class_body",
    "interface_body",
    "enum_body",
    "enum_body_declarations",
    "annotation_type_body",
];

/// Visits `root` and its descendants in tree order; false when `visit` stopped the walk.
fn walk_until<'t>(root: Node<'t>, mut visit: impl FnMut(Node<'t>) -> bool) -> bool {
    let mut cursor = root.walk();
    loop {
        if !visit(cursor.node()) {
            return false;
        }
        if cursor.goto_first_child() {
            continue;
        }
        while !cursor.goto_next_sibling() {
            if !cursor.goto_parent() {
                return true;
            }
        }
    }
}

fn is_named(cx: &Cx<'_, '_>, n: Node<'_>, name: &str) -> bool {
    child_by_field(n, "name").is_some_and(|id| text(cx, id) == name)
}

/// Names of every type declaration and type parameter in the file, or none
/// when a unicode escape could spell one name two ways.
fn type_names<'c, 's>(cx: &'c Cx<'_, 's>) -> &'c [&'s str] {
    cx.file_names(FileSetKind::Type, || {
        let mut names = Vec::new();
        let complete = cx.root().is_some_and(|root| {
            walk_until(root, |node| {
                let name = match node.kind() {
                    "identifier" | "type_identifier" if text(cx, node).contains('\\') => {
                        return false;
                    }
                    "type_parameter" => first_named_child_matching(node, &["type_identifier"]),
                    kind if is_type_declaration(kind) => child_by_field(node, "name"),
                    _ => None,
                };
                names.extend(name.map(|name| text(cx, name)));
                true
            })
        });
        if complete { names } else { Vec::new() }
    })
}

/// The only type named `name` in the file, when it is declared in a scope
/// enclosing the site and no enclosing class can inherit a member type that
/// hides it.
fn visible_type<'t>(cx: &Cx<'t, '_>, name: &str) -> Option<Node<'t>> {
    if type_names(cx)
        .iter()
        .filter(|&&known| known == name)
        .count()
        != 1
    {
        return None;
    }
    let mut below: Option<Node<'t>> = None;
    for scope in cx.ancestors() {
        let declared = find_named_child(scope, |child| {
            is_type_declaration(child.kind()) && is_named(cx, child, name)
        });
        if declared.is_some() {
            return declared;
        }
        let inherits = if scope.kind() == "object_creation_expression" {
            below.is_some_and(|body| body.kind() == "class_body")
        } else {
            is_type_declaration(scope.kind())
                && first_of_kind(
                    scope,
                    &["superclass", "super_interfaces", "extends_interfaces"],
                )
                .is_some()
        };
        if inherits {
            return None;
        }
        below = Some(scope);
    }
    None
}

/// The simple type `decl` gives `name`, for a parameter list or a local declaration.
fn simple_type<'s>(cx: &Cx<'_, 's>, decl: Node<'_>, name: &str) -> Option<&'s str> {
    let (ty, declared) = match decl.kind() {
        "formal_parameters" => {
            let param = find_named_child(decl, |param| {
                param.kind() == "formal_parameter" && is_named(cx, param, name)
            })?;
            (child_by_field(param, "type")?, param)
        }
        "local_variable_declaration" => (
            child_by_field(decl, "type")?,
            find_named_child(decl, |declarator| {
                declarator.kind() == "variable_declarator" && is_named(cx, declarator, name)
            })?,
        ),
        _ => return None,
    };
    (ty.kind() == "type_identifier" && child_by_field(declared, "dimensions").is_none())
        .then(|| text(cx, ty))
}

/// The declared type of `name` when it is a parameter or an earlier local of
/// the innermost member; any other binding met on the way yields `None`.
fn local_type<'s>(cx: &Cx<'_, 's>, name: &str) -> Option<&'s str> {
    let mut bound = HashSet::new();
    for pair in cx.levels.windows(2).rev() {
        let outer = *pair[0].last()?;
        if BODIES.contains(&outer.kind()) {
            return None;
        }
        let (_, prior) = pair[1].split_last()?;
        for &node in prior.iter().rev() {
            let unbound = walk_until(node, |inner| {
                bound_names(inner, cx, &mut bound);
                !bound.contains(name)
            });
            if !unbound {
                return simple_type(cx, node, name);
            }
        }
        bound_names(outer, cx, &mut bound);
        if bound.contains(name) {
            return None;
        }
    }
    None
}

/// `source.member` or the argument-free accessor call `source.member()`.
fn read_of(arg: Node<'_>) -> Option<(Node<'_>, Node<'_>, bool)> {
    let (member, accessor) = match arg.kind() {
        "field_access" => (child_by_field(arg, "field")?, false),
        "method_invocation"
            if child_by_field(arg, "type_arguments").is_none()
                && count_named_child(child_by_field(arg, "arguments")?, |inner| {
                    !COMMENTS.contains(&inner.kind())
                }) == 0 =>
        {
            (child_by_field(arg, "name")?, true)
        }
        _ => return None,
    };
    let object = child_by_field(arg, "object").filter(|object| object.kind() == "identifier")?;
    (member.kind() == "identifier" && !has_child_kind(arg, "super"))
        .then_some((object, member, accessor))
}

/// Whether reading `field` from a value of type `origin` reads its field:
/// a record component through a field access or an implicit accessor, or
/// an instance field the class declares itself.
fn reads_field(cx: &Cx<'_, '_>, origin: Node<'_>, field: &str, accessor: bool) -> bool {
    let Some(body) = child_by_field(origin, "body") else {
        return false;
    };
    match origin.kind() {
        "record_declaration" => {
            child_by_field(origin, "parameters").is_some_and(|params| {
                any_named_child(params, |param| {
                    param.kind() == "formal_parameter" && is_named(cx, param, field)
                })
            }) && !(accessor
                && any_named_child(body, |member| {
                    member.kind() == "method_declaration" && is_named(cx, member, field)
                }))
        }
        "class_declaration" => {
            !accessor
                && any_named_child(body, |member| {
                    member.kind() == "field_declaration"
                        && !has_keyword(member, "static")
                        && any_named_child(member, |declarator| {
                            declarator.kind() == "variable_declarator"
                                && is_named(cx, declarator, field)
                        })
                })
        }
        _ => false,
    }
}

/// `new R(src.a(), src.b)` where `R` is a visible record with only its
/// implicit canonical constructor, so argument `i` initializes component `i`,
/// and every argument reads the same-named field of one parameter or local
/// whose type is another visible type declared in the file.
pub(crate) fn record_copy<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> Option<FieldCopy<'s>> {
    if n.kind() != "object_creation_expression" {
        return None;
    }
    let target = child_by_field(n, "type").filter(|ty| ty.kind() == "type_identifier")?;
    let list = child_by_field(n, "arguments")?;
    let mut cursor = list.walk();
    let mut source = None;
    for arg in list
        .named_children(&mut cursor)
        .filter(|arg| !COMMENTS.contains(&arg.kind()))
    {
        let (object, _, _) = read_of(arg)?;
        let object = text(cx, object);
        if source.is_some_and(|known| known != object) {
            return None;
        }
        source = Some(object);
    }
    let source = source?;
    let target = text(cx, target);
    let record = visible_type(cx, target).filter(|decl| {
        decl.kind() == "record_declaration"
            && child_by_field(*decl, "body").is_some_and(|body| {
                !any_named_child(body, |member| {
                    matches!(
                        member.kind(),
                        "constructor_declaration" | "compact_constructor_declaration"
                    )
                })
            })
    })?;
    let source_type = local_type(cx, source).filter(|ty| *ty != target)?;
    let origin = visible_type(cx, source_type)?;
    let params = child_by_field(record, "parameters")?;
    let mut walk = params.walk();
    let mut components = params
        .named_children(&mut walk)
        .filter(|param| !COMMENTS.contains(&param.kind()));
    let mut fields = 0;
    for arg in list
        .named_children(&mut cursor)
        .filter(|arg| !COMMENTS.contains(&arg.kind()))
    {
        let component = components
            .next()
            .filter(|param| param.kind() == "formal_parameter")?;
        let (_, member, accessor) = read_of(arg)?;
        let field = text(cx, member);
        if !is_named(cx, component, field) || !reads_field(cx, origin, field, accessor) {
            return None;
        }
        fields += 1;
    }
    if components.next().is_some() {
        return None;
    }
    Some(FieldCopy {
        pos: pos_of(n),
        fields: narrow(fields),
        source: Some(source),
    })
}

pub(crate) fn copy_site<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> Option<FieldCopy<'s>> {
    if let Some(copy) = record_copy(cx, n) {
        return Some(copy);
    }
    let declared = child_by_field(n, "type")
        .filter(|ty| ty.kind() == "type_identifier")
        .is_some_and(|ty| type_names(cx).iter().any(|known| *known == text(cx, ty)));
    if declared {
        return None;
    }
    struct_copy(cx, n)
}
