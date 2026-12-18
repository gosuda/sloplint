use std::collections::HashMap;

use sloplint_core::facts::{
    Import, ImportKind, TypeDeclaration, TypeModule, TypeSource, TypeTarget, Visibility,
};
use tree_sitter::Node;

use super::funcs::{go_is_test_file, go_visibility};
use super::imports::go_imports;
use crate::hooks::{Cx, child_by_field, first_of_kind, text};

pub(super) fn type_module(cx: &Cx<'_, '_>, root: Node<'_>) -> Option<TypeModule> {
    if go_is_test_file(cx.path) {
        return None;
    }
    let header = first_of_kind(root, &["package_clause"])?;
    let package = text(cx, first_of_kind(header, &["package_identifier"])?);
    let mut module = TypeModule {
        package: package.into(),
        declarations: Vec::new(),
        sources: Vec::new(),
    };
    let mut imports = Imports::default();
    let mut pure = true;
    let mut cursor = root.walk();
    for node in root.named_children(&mut cursor) {
        match node.kind() {
            "package_clause" if node == header => {}
            "comment" => {}
            "import_declaration" => go_imports(cx, node, &mut imports.specs),
            "type_declaration" => {
                let mut types = node.walk();
                for spec in node.named_children(&mut types) {
                    if spec.kind() == "comment" {
                        continue;
                    }
                    let name = text(cx, child_by_field(spec, "name")?);
                    if go_visibility(name) != Visibility::Exported {
                        pure = false;
                        continue;
                    }
                    let target = pure
                        .then(|| imports.target(cx, spec, &mut module.sources))
                        .flatten();
                    pure &= target.is_some();
                    module.declarations.push(TypeDeclaration {
                        name: name.into(),
                        target,
                    });
                }
            }
            _ => pure = false,
        }
    }
    if !pure
        || imports
            .specs
            .iter()
            .any(|spec| spec.kind != ImportKind::Named)
    {
        module.discard_forwards();
    }
    Some(module)
}

#[derive(Default)]
struct Imports<'s> {
    specs: Vec<Import<'s>>,
    sources: HashMap<Option<&'s str>, usize>,
    unnamed: Option<usize>,
}

impl<'s> Imports<'s> {
    fn target(
        &mut self,
        cx: &Cx<'_, 's>,
        spec: Node<'_>,
        sources: &mut Vec<TypeSource>,
    ) -> Option<TypeTarget> {
        if spec.kind() != "type_alias" || child_by_field(spec, "type_parameters").is_some() {
            return None;
        }
        let rhs = child_by_field(spec, "type")?;
        let (qualifier, name) = match rhs.kind() {
            "type_identifier" => (None, text(cx, rhs)),
            "qualified_type" => (
                Some(text(cx, child_by_field(rhs, "package")?)),
                text(cx, child_by_field(rhs, "name")?),
            ),
            _ => return None,
        };
        if go_visibility(name) != Visibility::Exported {
            return None;
        }
        let source = match self.sources.get(&qualifier) {
            Some(&source) => source,
            None => {
                let source = match qualifier {
                    None => TypeSource::SamePackage,
                    Some(binding) => self.imported(cx.path, binding, sources)?,
                };
                sources.push(source);
                let source = sources.len() - 1;
                self.sources.insert(qualifier, source);
                source
            }
        };
        Some(TypeTarget {
            source,
            name: name.into(),
        })
    }

    fn imported(
        &mut self,
        path: &str,
        binding: &str,
        sources: &mut Vec<TypeSource>,
    ) -> Option<TypeSource> {
        let mut named = self.specs.iter().filter(|spec| spec.alias == Some(binding));
        if let Some(spec) = named.next() {
            if named.next().is_some() {
                return None;
            }
            return directory(path, &spec.module).map(TypeSource::Package);
        }
        let unnamed = match self.unnamed {
            Some(unnamed) => unnamed,
            None => {
                let directories = self
                    .specs
                    .iter()
                    .filter(|spec| spec.kind == ImportKind::Named && spec.alias.is_none())
                    .map(|spec| directory(path, &spec.module))
                    .collect::<Option<Box<[_]>>>()
                    .filter(|directories| !directories.is_empty())?;
                sources.push(TypeSource::Unnamed(directories));
                *self.unnamed.insert(sources.len() - 1)
            }
        };
        Some(TypeSource::Imported {
            unnamed,
            package: binding.into(),
        })
    }
}

fn directory(path: &str, module: &str) -> Option<Box<str>> {
    if !(module == ".." || module.starts_with("./") || module.starts_with("../"))
        || module.contains(['\\', ':'])
    {
        return None;
    }
    let mut parts: Vec<_> = path.split('/').collect();
    parts.pop();
    for segment in module.split('/') {
        match segment {
            "." => {}
            ".." => {
                parts.pop()?;
            }
            "" => return None,
            _ => parts.push(segment),
        }
    }
    let directory = parts.join("/");
    let own = path.rsplit_once('/').map_or("", |(dir, _)| dir);
    (own != directory).then(|| directory.into_boxed_str())
}
