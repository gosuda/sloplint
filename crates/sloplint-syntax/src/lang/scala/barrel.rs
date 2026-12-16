use std::collections::HashSet;

use sloplint_core::facts::{TypeDeclaration, TypeModule, TypeSource, TypeTarget};
use tree_sitter::Node;

use super::items::{decl_names, unquote};
use crate::hooks::{Cx, any_named_child, child_by_field, first_of_kind, has_child_kind, text};

pub(super) fn type_module(cx: &Cx<'_, '_>, root: Node<'_>) -> Option<TypeModule> {
    object_module(cx, root).or_else(|| namespaces(cx, root))
}

fn object_module(cx: &Cx<'_, '_>, root: Node<'_>) -> Option<TypeModule> {
    let mut scope_ends = Vec::new();
    let (package, object) = single_object(cx, root, &mut scope_ends)?;
    let body = child_by_field(object, "body")?;
    let mut module = TypeModule {
        package,
        declarations: Vec::new(),
        sources: Vec::new(),
    };
    if has_child_kind(object, "case")
        || child_by_field(object, "extend").is_some()
        || child_by_field(object, "derive").is_some()
        || any_named_child(body, |n| !n.is_extra() && n.kind() != "export_declaration")
    {
        definitions(cx, body, &mut module.declarations)?;
    } else {
        let mut relative = HashSet::new();
        let mut parts = Vec::new();
        let mut cursor = body.walk();
        for export in body.named_children(&mut cursor).filter(|n| !n.is_extra()) {
            let mut tokens = export.walk();
            parts.clear();
            parts.extend(
                export
                    .children(&mut tokens)
                    .filter(|n| !n.is_extra() && !matches!(n.kind(), "export" | "." | "given")),
            );
            for expression in parts.split(|n| n.kind() == ",") {
                forward(
                    cx,
                    expression,
                    &mut module,
                    scope_ends.as_slice(),
                    &mut relative,
                )?;
            }
        }
        if module
            .declarations
            .iter()
            .any(|d| relative.contains(d.name.as_ref()))
        {
            return None;
        }
        if !scope_ends.is_empty() && !module.sources.is_empty() {
            module
                .sources
                .push(TypeSource::ScalaScopes(scope_ends.into_boxed_slice()));
        }
    }
    (!module.declarations.is_empty()).then_some(module)
}

fn append_package(cx: &Cx<'_, '_>, item: Node<'_>, package: &mut String) -> Option<()> {
    let name = child_by_field(item, "name")?;
    let mut cursor = name.walk();
    for part in name.named_children(&mut cursor).filter(|n| !n.is_extra()) {
        package.push_str(segment(cx, part)?);
        package.push('.');
    }
    Some(())
}

fn namespaces(cx: &Cx<'_, '_>, root: Node<'_>) -> Option<TypeModule> {
    let mut sources = Vec::new();
    let mut package = String::new();
    let mut stack = vec![(root.named_child(0), 0)];
    while let Some((node, end)) = stack.pop() {
        package.truncate(end);
        let Some(item) = node else { continue };
        let next = item.next_named_sibling();
        if item.kind() == "package_clause" {
            if let Some(body) = child_by_field(item, "body") {
                stack.push((next, end));
                if append_package(cx, item, &mut package).is_some() {
                    stack.push((body.named_child(0), package.len()));
                }
                continue;
            }
            append_package(cx, item, &mut package)?;
        } else if item.kind() == "object_definition"
            && let Some(name) = child_by_field(item, "name").and_then(|n| segment(cx, n))
        {
            sources.push(TypeSource::ScalaNamespace(
                format!("{package}{name}").into(),
            ));
        }
        if next.is_none()
            && let Some(name) = package.strip_suffix('.')
        {
            sources.push(TypeSource::ScalaNamespace(name.into()));
        }
        stack.push((next, package.len()));
    }
    (!sources.is_empty()).then_some(TypeModule {
        package: Box::default(),
        declarations: Vec::new(),
        sources,
    })
}

fn definitions(
    cx: &Cx<'_, '_>,
    body: Node<'_>,
    declarations: &mut Vec<TypeDeclaration>,
) -> Option<()> {
    let mut bindings = Vec::new();
    let mut cursor = body.walk();
    for member in body.named_children(&mut cursor).filter(|n| public(*n)) {
        let mut declare = |name: &str| {
            declarations.push(TypeDeclaration {
                name: name.into(),
                target: None,
            });
        };
        match member.kind() {
            "val_definition" | "var_definition" => {
                decl_names(cx, member, &mut bindings);
                for (name, _) in bindings.drain(..) {
                    declare(name);
                }
            }
            "function_definition"
            | "type_definition"
            | "class_definition"
            | "object_definition"
            | "trait_definition"
            | "enum_definition" => {
                declare(unquote(text(cx, child_by_field(member, "name")?)));
            }
            _ => {}
        }
    }
    Some(())
}

fn single_object<'t>(
    cx: &Cx<'_, '_>,
    mut scope: Node<'t>,
    scope_ends: &mut Vec<usize>,
) -> Option<(Box<str>, Node<'t>)> {
    let mut package = String::new();
    'scope: loop {
        let mut cursor = scope.walk();
        let mut items = scope.named_children(&mut cursor).filter(|n| !n.is_extra());
        let mut item = items.next()?;
        while item.kind() == "package_clause" {
            append_package(cx, item, &mut package)?;
            scope_ends.push(package.strip_suffix('.')?.len());
            if let Some(body) = child_by_field(item, "body") {
                if items.next().is_some() {
                    return None;
                }
                scope = body;
                continue 'scope;
            }
            item = items.next()?;
        }
        if item.kind() != "object_definition" || items.next().is_some() || !public(item) {
            return None;
        }
        package.push_str(segment(cx, child_by_field(item, "name")?)?);
        return Some((package.into_boxed_str(), item));
    }
}

fn public(node: Node<'_>) -> bool {
    !first_of_kind(node, &["modifiers"]).is_some_and(|m| has_child_kind(m, "access_modifier"))
}

fn segment<'s>(cx: &Cx<'_, 's>, node: Node<'_>) -> Option<&'s str> {
    let name = unquote(text(cx, node));
    (matches!(node.kind(), "identifier" | "operator_identifier")
        && !matches!(name, "this" | "super" | "_root_" | "_" | "*")
        && !name.contains('.'))
    .then_some(name)
}

fn forward<'s>(
    cx: &Cx<'_, 's>,
    expression: &[Node<'_>],
    module: &mut TypeModule,
    scope_ends: &[usize],
    relative: &mut HashSet<&'s str>,
) -> Option<()> {
    let (&selector, path) = expression.split_last()?;
    let (segments, scope_ends): (&[_], &[usize]) = match path {
        [root, rest @ ..] if text(cx, *root) == "_root_" => (rest, &[]),
        [first, ..] => {
            relative.insert(segment(cx, *first)?);
            (path, scope_ends)
        }
        [] => return None,
    };
    let path = export_path(cx, segments)?;
    let source = module.sources.len();
    let declared = module.declarations.len();
    if selector.kind() == "namespace_selectors" {
        let mut cursor = selector.walk();
        for member in selector
            .named_children(&mut cursor)
            .filter(|n| !n.is_extra())
        {
            select(cx, member, source, &mut module.declarations)?;
        }
    } else {
        select(cx, selector, source, &mut module.declarations)?;
    }
    if module.declarations.len() > declared {
        let target = if scope_ends.is_empty() {
            TypeSource::Package(path)
        } else {
            TypeSource::ScalaRelative(path)
        };
        module.sources.push(target);
    }
    Some(())
}

fn export_path(cx: &Cx<'_, '_>, segments: &[Node<'_>]) -> Option<Box<str>> {
    let mut path = String::new();
    for part in segments {
        if !path.is_empty() {
            path.push('.');
        }
        path.push_str(segment(cx, *part)?);
    }
    (!path.is_empty()).then(|| path.into_boxed_str())
}

fn select(
    cx: &Cx<'_, '_>,
    node: Node<'_>,
    source: usize,
    declarations: &mut Vec<TypeDeclaration>,
) -> Option<()> {
    let (name, original) = match node.kind() {
        "namespace_wildcard" => return Some(()),
        "as_renamed_identifier" | "arrow_renamed_identifier" => {
            let original = segment(cx, child_by_field(node, "name")?)?;
            let alias = child_by_field(node, "alias")?;
            if alias.kind() == "wildcard" {
                return Some(());
            }
            (segment(cx, alias)?, original)
        }
        _ if node
            .prev_sibling()
            .is_some_and(|given| given.kind() == "given") =>
        {
            return Some(());
        }
        _ => {
            let name = segment(cx, node)?;
            (name, name)
        }
    };
    declarations.push(TypeDeclaration {
        name: name.into(),
        target: Some(TypeTarget {
            source,
            name: original.into(),
        }),
    });
    Some(())
}
