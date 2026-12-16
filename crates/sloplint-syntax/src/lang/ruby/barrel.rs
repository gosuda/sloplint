//! Ruby files as typed module facts keyed by their exact scan-root path.
//!
//! A file forwards only when it holds one receiverless literal
//! `require_relative` and one module whose body only assigns constants to
//! `Scope::Name`; each forwarder then targets the required file, where the
//! world must find `Scope::Name` declared. Any other file declares the public
//! constants its top-level classes and modules define as a class, a module,
//! `Data.define`, `Struct.new`, or a literal.

use sloplint_core::facts::{TypeDeclaration, TypeModule, TypeSource, TypeTarget};
use tree_sitter::Node;

use super::calls::call_args;
use super::field_text;
use super::imports::literal_feature;
use crate::hooks::{Cx, child_by_field, code_children, text};

pub(super) fn type_module(cx: &Cx<'_, '_>, root: Node<'_>) -> Option<TypeModule> {
    let items = code_children(root);
    let forwarded = match items.as_slice() {
        [load, module] if module.kind() == "module" => forwarders(cx, *load, *module),
        _ => None,
    };
    let (declarations, sources) =
        forwarded.unwrap_or_else(|| (definitions(cx, &items), Vec::new()));
    (!declarations.is_empty()).then(|| TypeModule {
        package: cx.path.into(),
        declarations,
        sources,
    })
}

fn forwarders(
    cx: &Cx<'_, '_>,
    load: Node<'_>,
    module: Node<'_>,
) -> Option<(Vec<TypeDeclaration>, Vec<TypeSource>)> {
    let owner = namespace(cx, module)?;
    let source = relative_file(cx, load)?;
    let declarations = code_children(child_by_field(module, "body")?)
        .into_iter()
        .map(|item| {
            let (name, value) = constant_assignment(cx, item)?;
            if value.kind() != "scope_resolution" {
                return None;
            }
            let scope = child_by_field(value, "scope").filter(|n| n.kind() == "constant")?;
            Some(TypeDeclaration {
                name: format!("{owner}::{name}").into(),
                target: Some(TypeTarget {
                    source: 0,
                    name: format!("{}::{}", text(cx, scope), field_text(cx, value, "name")?).into(),
                }),
            })
        })
        .collect::<Option<Vec<_>>>()?;
    Some((declarations, vec![TypeSource::Package(source)]))
}

fn definitions(cx: &Cx<'_, '_>, items: &[Node<'_>]) -> Vec<TypeDeclaration> {
    let mut declarations = Vec::new();
    for item in items
        .iter()
        .filter(|n| matches!(n.kind(), "class" | "module"))
    {
        let (Some(owner), Some(body)) = (namespace(cx, *item), child_by_field(*item, "body"))
        else {
            continue;
        };
        let members = code_children(body);
        let Some(hidden) = private_constants(cx, &members) else {
            continue;
        };
        declarations.extend(
            members
                .iter()
                .filter_map(|member| defined_constant(cx, *member))
                .filter(|name| !hidden.contains(name))
                .map(|name| TypeDeclaration {
                    name: format!("{owner}::{name}").into(),
                    target: None,
                }),
        );
    }
    declarations
}

fn namespace<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> Option<&'s str> {
    child_by_field(n, "name")
        .filter(|name| name.kind() == "constant")
        .map(|name| text(cx, name))
}

fn private_constants<'s>(cx: &Cx<'_, 's>, members: &[Node<'_>]) -> Option<Vec<&'s str>> {
    let mut hidden = Vec::new();
    for call in members
        .iter()
        .filter(|n| field_text(cx, **n, "method") == Some("private_constant"))
    {
        for arg in call_args(*call) {
            if arg.kind() != "simple_symbol" {
                return None;
            }
            hidden.push(text(cx, arg).trim_start_matches(':'));
        }
    }
    Some(hidden)
}

fn defined_constant<'s>(cx: &Cx<'_, 's>, member: Node<'_>) -> Option<&'s str> {
    match member.kind() {
        "class" | "module" => namespace(cx, member),
        _ => constant_assignment(cx, member)
            .filter(|&(_, value)| local_value(cx, value))
            .map(|(name, _)| name),
    }
}

fn constant_assignment<'s, 't>(cx: &Cx<'_, 's>, item: Node<'t>) -> Option<(&'s str, Node<'t>)> {
    if item.kind() != "assignment" {
        return None;
    }
    let left = child_by_field(item, "left").filter(|n| n.kind() == "constant")?;
    Some((text(cx, left), child_by_field(item, "right")?))
}

fn local_value(cx: &Cx<'_, '_>, value: Node<'_>) -> bool {
    match value.kind() {
        "integer" | "float" | "rational" | "complex" | "true" | "false" | "nil"
        | "simple_symbol" | "delimited_symbol" | "string" | "array" | "hash" => true,
        "call" => matches!(
            (
                field_text(cx, value, "receiver"),
                field_text(cx, value, "method")
            ),
            (Some("Data"), Some("define")) | (Some("Struct"), Some("new"))
        ),
        _ => false,
    }
}

fn relative_file(cx: &Cx<'_, '_>, load: Node<'_>) -> Option<Box<str>> {
    if field_text(cx, load, "method")? != "require_relative"
        || child_by_field(load, "receiver").is_some()
    {
        return None;
    }
    let feature = literal_feature(cx, load)?;
    if feature.starts_with(['/', '~']) || feature.contains([':', '\\']) {
        return None;
    }
    let stem = feature.strip_suffix(".rb").unwrap_or(feature);
    let leaf = stem.rsplit('/').next()?;
    if leaf.is_empty() || leaf.contains('.') {
        return None;
    }
    let mut parts: Vec<_> = cx.path.split('/').collect();
    parts.pop()?;
    for part in stem.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            _ => parts.push(part),
        }
    }
    Some(format!("{}.rb", parts.join("/")).into())
}
