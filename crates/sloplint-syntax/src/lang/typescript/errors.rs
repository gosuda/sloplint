use std::collections::HashMap;

use tree_sitter::Node;

use crate::hooks::{
    Cx, FileSetKind, child_by_field, find_named_child, has_child_kind, only_named_child_matching,
    text,
};

use super::{type_shadowed, unwrapped_type as unwrapped};

pub(super) fn untyped(cx: &Cx<'_, '_>, function: Node<'_>) -> bool {
    let Some(ret) = child_by_field(function, "return_type").and_then(unwrapped) else {
        return false;
    };
    let Some(name) = child_by_field(ret, "name")
        .or_else(|| (ret.kind() == "type_identifier").then_some(ret))
        .filter(|id| id.kind() == "type_identifier")
    else {
        return false;
    };
    let wrapper = text(cx, name);
    if type_shadowed(cx, wrapper) || type_shadowed(cx, "Error") {
        return false;
    }
    let names = cx.file_names(FileSetKind::Module, || aliases(cx));
    let Ok(index) = names.binary_search(&wrapper) else {
        return false;
    };
    let Some(range) = cx.src.substr_range(names[index]) else {
        return false;
    };
    let Some(alias) = cx
        .root()
        .and_then(|root| root.named_descendant_for_byte_range(range.start, range.end))
        .and_then(|id| id.parent())
    else {
        return false;
    };
    failure_is_error(cx, alias, ret) == Some(true)
}

fn aliases<'s>(cx: &Cx<'_, 's>) -> Vec<&'s str> {
    let Some(root) = cx.root() else {
        return Vec::new();
    };
    let mut types = HashMap::new();
    let mut cursor = root.walk();
    for statement in root.named_children(&mut cursor) {
        let decl = child_by_field(statement, "declaration").unwrap_or(statement);
        if decl.kind() == "import_statement" {
            imported_names(cx, decl, &mut types);
        } else if let Some(name) = child_by_field(decl, "name")
            && matches!(
                decl.kind(),
                "type_alias_declaration"
                    | "interface_declaration"
                    | "class_declaration"
                    | "abstract_class_declaration"
                    | "enum_declaration"
                    | "internal_module"
                    | "import_equals_declaration"
            )
        {
            types
                .entry(text(cx, name))
                .and_modify(|alias| *alias = false)
                .or_insert(decl.kind() == "type_alias_declaration");
        }
    }
    if types.contains_key("Error") {
        return Vec::new();
    }
    let mut names: Vec<_> = types
        .into_iter()
        .filter_map(|(name, alias)| alias.then_some(name))
        .collect();
    names.sort_unstable();
    names
}

fn imported_names<'s>(cx: &Cx<'_, 's>, node: Node<'_>, names: &mut HashMap<&'s str, bool>) {
    let Some(clause) = find_named_child(node, |child| child.kind() == "import_clause") else {
        return;
    };
    let mut cursor = clause.walk();
    for binding in clause.named_children(&mut cursor) {
        match binding.kind() {
            "identifier" => {
                names.insert(text(cx, binding), false);
            }
            "named_imports" | "namespace_import" => {
                let mut children = binding.walk();
                for spec in binding
                    .named_children(&mut children)
                    .filter(|c| !c.is_extra())
                {
                    let local = child_by_field(spec, "alias")
                        .or_else(|| child_by_field(spec, "name"))
                        .unwrap_or(spec);
                    names.insert(text(cx, local), false);
                }
            }
            _ => {}
        }
    }
}

fn simple_name<'s>(cx: &Cx<'_, 's>, node: Node<'_>) -> Option<&'s str> {
    let ty = unwrapped(node)?;
    (ty.kind() == "type_identifier").then(|| text(cx, ty))
}

fn failure_is_error<'s>(cx: &Cx<'_, 's>, alias: Node<'_>, ret: Node<'_>) -> Option<bool> {
    let body = unwrapped(child_by_field(alias, "value")?)?;
    if body.kind() != "union_type" {
        return None;
    }
    let mut cursor = body.walk();
    let mut arms = body
        .named_children(&mut cursor)
        .filter(|arm| !arm.is_extra());
    let left = arm(cx, arms.next()?)?;
    let right = arm(cx, arms.next()?)?;
    let parameter = match (left, right, arms.next()) {
        (Arm::Success, Arm::Failure(p), None) | (Arm::Failure(p), Arm::Success, None) => p,
        _ => return None,
    };
    let Some(params) = child_by_field(alias, "type_parameters") else {
        return child_by_field(ret, "type_arguments")
            .is_none()
            .then_some(parameter == "Error");
    };
    let args = child_by_field(ret, "type_arguments");
    let mut cursor = args.unwrap_or(ret).walk();
    let mut supplied = args
        .as_ref()
        .map(|args| args.named_children(&mut cursor))
        .into_iter()
        .flatten()
        .filter(|n| !n.is_extra());
    let mut bindings = HashMap::new();
    let mut cursor = params.walk();
    for param in params.named_children(&mut cursor).filter(|n| !n.is_extra()) {
        let name = text(cx, child_by_field(param, "name")?);
        let is_error = match supplied.next() {
            Some(arg) => simple_name(cx, arg) == Some("Error"),
            None => {
                let default = child_by_field(param, "value")?;
                let ty = only_named_child_matching(default, |child| !child.is_extra())?;
                simple_name(cx, ty).is_some_and(|ty| {
                    bindings
                        .get(ty)
                        .copied()
                        .unwrap_or(ty == "Error" && ty != name)
                })
            }
        };
        if bindings.insert(name, is_error).is_some() {
            return None;
        }
    }
    supplied.next().is_none().then(|| {
        bindings
            .get(parameter)
            .copied()
            .unwrap_or(parameter == "Error")
    })
}

enum Arm<'s> {
    Success,
    Failure(&'s str),
}

fn arm<'s>(cx: &Cx<'_, 's>, member: Node<'_>) -> Option<Arm<'s>> {
    let mut object = unwrapped(member)?;
    if object.kind() == "union_type" {
        object = only_named_child_matching(object, |child| !child.is_extra())?;
    }
    if object.kind() != "object_type" {
        return None;
    }
    let mut ok = None;
    let mut error = None;
    let mut cursor = object.walk();
    for property in object.named_children(&mut cursor).filter(|p| !p.is_extra()) {
        if property.kind() != "property_signature" {
            return None;
        }
        let name = child_by_field(property, "name")?;
        if name.kind() != "property_identifier" {
            return None;
        }
        match text(cx, name) {
            "ok" if ok.is_none() && !has_child_kind(property, "?") => {
                let ty = unwrapped(child_by_field(property, "type")?)?;
                ok = Some(text(cx, ty));
            }
            "error" if error.is_none() && !has_child_kind(property, "?") => {
                error = Some(simple_name(cx, child_by_field(property, "type")?)?);
            }
            "ok" | "error" => return None,
            _ => {}
        }
    }
    match (ok?, error) {
        ("true", None) => Some(Arm::Success),
        ("false", Some(parameter)) => Some(Arm::Failure(parameter)),
        _ => None,
    }
}
