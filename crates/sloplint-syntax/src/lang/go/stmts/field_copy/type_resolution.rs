use tree_sitter::Node;

use crate::hooks::{Cx, child_by_field, first_named_child, named_children, text};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum TypeResolution<'s> {
    Package(&'s str),
    PackageType(usize),
    Local(usize),
    TypeParameter(usize),
}

#[derive(Clone, Copy)]
struct TypeBinding<'t, 's> {
    resolution: TypeResolution<'s>,
    spec: Option<Node<'t>>,
}

fn type_parameter_declaration<'t>(
    cx: &Cx<'t, '_>,
    name: &str,
    usage: Node<'t>,
) -> Option<Node<'t>> {
    let mut current = usage;
    while let Some(parent) = current.parent() {
        if parent.kind() == "function_declaration" {
            if let Some(parameters) = child_by_field(parent, "type_parameters") {
                for declaration in named_children(parameters) {
                    if declaration.kind() != "type_parameter_declaration" {
                        continue;
                    }
                    let mut cursor = declaration.walk();
                    for identifier in declaration.children_by_field_name("name", &mut cursor) {
                        if text(cx, identifier) == name {
                            return Some(identifier);
                        }
                    }
                }
            }
            return None;
        }
        current = parent;
    }
    None
}

fn package_type_declaration<'t>(cx: &Cx<'t, '_>, name: &str, usage: Node<'t>) -> Option<Node<'t>> {
    let mut root = usage;
    while let Some(parent) = root.parent() {
        root = parent;
    }
    if root.kind() != "source_file" {
        return None;
    }
    for declaration in named_children(root) {
        if declaration.kind() != "type_declaration" {
            continue;
        }
        for spec in named_children(declaration) {
            if matches!(spec.kind(), "type_spec" | "type_alias")
                && child_by_field(spec, "name").is_some_and(|id| text(cx, id) == name)
            {
                return Some(spec);
            }
        }
    }
    None
}

fn type_declaration_spec<'t>(
    cx: &Cx<'t, '_>,
    declaration: Node<'t>,
    name: &str,
) -> Option<Node<'t>> {
    named_children(declaration).into_iter().find(|spec| {
        matches!(spec.kind(), "type_spec" | "type_alias")
            && child_by_field(*spec, "name").is_some_and(|node| text(cx, node) == name)
    })
}

fn statement_type_declaration(statement: Node<'_>) -> Option<Node<'_>> {
    match statement.kind() {
        "type_declaration" => Some(statement),
        "labeled_statement" => named_children(statement)
            .into_iter()
            .find(|child| child.kind() != "label_name" && child.kind() != "comment")
            .and_then(statement_type_declaration),
        _ => None,
    }
}

fn local_type_declaration<'t>(cx: &Cx<'t, '_>, name: &str, usage: Node<'t>) -> Option<Node<'t>> {
    let mut child = usage;
    let mut ancestor = usage.parent();
    while let Some(scope) = ancestor {
        if scope.kind() == "statement_list" {
            for sibling in named_children(scope) {
                if sibling.id() == child.id() {
                    break;
                }
                if sibling.end_byte() <= usage.start_byte()
                    && let Some(declaration) = statement_type_declaration(sibling)
                    && let Some(spec) = type_declaration_spec(cx, declaration, name)
                {
                    return Some(spec);
                }
            }
        }
        if scope.kind() == "source_file" {
            return None;
        }
        child = scope;
        ancestor = scope.parent();
    }
    None
}

fn direct_type_binding<'t, 's>(
    cx: &Cx<'t, 's>,
    name: &'s str,
    usage: Node<'t>,
) -> TypeBinding<'t, 's> {
    if let Some(spec) = local_type_declaration(cx, name, usage) {
        return TypeBinding {
            resolution: TypeResolution::Local(spec.id()),
            spec: Some(spec),
        };
    }
    if let Some(declaration) = type_parameter_declaration(cx, name, usage) {
        return TypeBinding {
            resolution: TypeResolution::TypeParameter(declaration.id()),
            spec: None,
        };
    }
    if let Some(spec) = package_type_declaration(cx, name, usage) {
        return TypeBinding {
            resolution: TypeResolution::PackageType(spec.id()),
            spec: Some(spec),
        };
    }
    TypeBinding {
        resolution: TypeResolution::Package(name),
        spec: None,
    }
}

fn simple_alias_target(mut target: Node<'_>) -> Option<Node<'_>> {
    while target.kind() == "parenthesized_type" {
        target = first_named_child(target)?;
    }
    (target.kind() == "type_identifier").then_some(target)
}

fn type_resolution<'s>(cx: &Cx<'_, 's>, name: &'s str, usage: Node<'_>) -> TypeResolution<'s> {
    let mut binding = direct_type_binding(cx, name, usage);
    let mut seen = Vec::new();
    while let Some(spec) = binding.spec {
        if spec.kind() != "type_alias" || seen.contains(&spec.id()) {
            break;
        }
        seen.push(spec.id());
        let Some(target) = child_by_field(spec, "type").and_then(simple_alias_target) else {
            break;
        };
        binding = direct_type_binding(cx, text(cx, target), target);
    }
    binding.resolution
}

pub(super) fn collect_type_resolutions<'s>(
    cx: &Cx<'_, 's>,
    node: Node<'_>,
    resolutions: &mut Vec<TypeResolution<'s>>,
) {
    if node.kind() == "qualified_type" {
        return;
    }
    if node.kind() == "type_identifier" {
        resolutions.push(type_resolution(cx, text(cx, node), node));
        return;
    }
    for child in named_children(node) {
        collect_type_resolutions(cx, child, resolutions);
    }
}
