use std::collections::HashMap;

use sloplint_core::facts::{TypeDeclaration, TypeModule, TypeSource, TypeTarget, Visibility};
use tree_sitter::Node;

use super::{is_comment, modifiers_of};
use crate::hooks::{Cx, child_by_field, first_of_kind, has_child_kind, strip_quotes, text};

const CLASS_BODIES: &[&str] = &["class_body", "enum_class_body"];

pub(super) fn type_module(cx: &Cx<'_, '_>, root: Node<'_>) -> Option<TypeModule> {
    first_of_kind(
        root,
        &["type_alias", "class_declaration", "object_declaration"],
    )?;
    let mut module = TypeModule {
        package: Box::default(),
        declarations: Vec::new(),
        sources: Vec::new(),
    };
    let mut imports = Imports::default();
    let mut bodies = Vec::new();
    let mut pure = true;
    let mut cursor = root.walk();
    for node in root.named_children(&mut cursor) {
        match node.kind() {
            "package_header" => {
                let path = first_of_kind(node, &["qualified_identifier"])?;
                module.package = identifiers(cx, path)?.join(".").into_boxed_str();
            }
            "import" => pure &= imports.bind(cx, node).is_some(),
            "class_declaration" | "object_declaration" | "type_alias" => {
                let alias = node.kind() == "type_alias";
                if modifiers_of(cx, node).visibility != Visibility::Exported {
                    pure = false;
                    continue;
                }
                let name = child_by_field(node, if alias { "type" } else { "name" })?;
                let target = (pure && alias)
                    .then(|| imports.target(cx, node, &mut module.sources))
                    .flatten();
                pure &= target.is_some();
                if !alias && let Some(body) = first_of_kind(node, CLASS_BODIES) {
                    bodies.push((body, module.declarations.len()));
                }
                module.declarations.push(TypeDeclaration {
                    name: strip_quotes(text(cx, name)).into(),
                    target,
                });
            }
            _ if is_comment(node) => {}
            _ => pure = false,
        }
    }
    if module.declarations.is_empty() {
        return None;
    }
    if !pure {
        module.discard_forwards();
        nested_classifiers(cx, bodies, &mut module);
    }
    Some(module)
}

fn nested_classifiers(
    cx: &Cx<'_, '_>,
    mut bodies: Vec<(Node<'_>, usize)>,
    module: &mut TypeModule,
) {
    while let Some((body, owner)) = bodies.pop() {
        let mut cursor = body.walk();
        for node in body.named_children(&mut cursor) {
            if !matches!(
                node.kind(),
                "class_declaration" | "object_declaration" | "companion_object"
            ) {
                continue;
            }
            let modifiers = modifiers_of(cx, node);
            if modifiers.visibility != Visibility::Exported || modifiers.protected {
                continue;
            }
            let name = match child_by_field(node, "name") {
                Some(name) => strip_quotes(text(cx, name)),
                None if node.kind() == "companion_object" => "Companion",
                None => continue,
            };
            if let Some(body) = first_of_kind(node, CLASS_BODIES) {
                bodies.push((body, module.declarations.len() + module.sources.len()));
            }
            module.sources.push(TypeSource::KotlinNested {
                owner,
                name: name.into(),
            });
        }
    }
}

fn identifiers<'s>(cx: &Cx<'_, 's>, node: Node<'_>) -> Option<Vec<&'s str>> {
    let mut cursor = node.walk();
    node.named_children(&mut cursor)
        .filter(|child| !is_comment(*child))
        .map(|child| (child.kind() == "identifier").then(|| strip_quotes(text(cx, child))))
        .collect()
}

#[derive(Default)]
struct Imports<'s> {
    bindings: HashMap<&'s str, Vec<&'s str>>,
    packages: HashMap<Vec<&'s str>, usize>,
}

impl<'s> Imports<'s> {
    fn bind(&mut self, cx: &Cx<'_, 's>, import: Node<'_>) -> Option<()> {
        if has_child_kind(import, "*") {
            return None;
        }
        let path = identifiers(cx, first_of_kind(import, &["qualified_identifier"])?)?;
        if path.len() < 2 {
            return None;
        }
        let binding = first_of_kind(import, &["identifier"])
            .map_or(*path.last()?, |node| strip_quotes(text(cx, node)));
        self.bindings.insert(binding, path).is_none().then_some(())
    }

    fn target(
        &mut self,
        cx: &Cx<'_, 's>,
        alias: Node<'_>,
        sources: &mut Vec<TypeSource>,
    ) -> Option<TypeTarget> {
        if has_child_kind(alias, "type_parameters") {
            return None;
        }
        let mut path = identifiers(cx, first_of_kind(alias, &["user_type"])?)?;
        let (name, package) = if let Some(import) = self.bindings.get(path.first()?) {
            let (&owner, package) = import.split_last()?;
            path[0] = owner;
            (path.join(".").into_boxed_str(), package)
        } else {
            let (&name, package) = path.split_last()?;
            (name.into(), package)
        };
        let source = match self.packages.get(package) {
            Some(&source) => source,
            None => {
                let source = sources.len();
                sources.push(if package.is_empty() {
                    TypeSource::SamePackage
                } else {
                    TypeSource::Package(package.join(".").into_boxed_str())
                });
                self.packages.insert(package.to_vec(), source);
                source
            }
        };
        Some(TypeTarget { source, name })
    }
}
