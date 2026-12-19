use std::borrow::Cow;
use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};

use sloplint_core::facts::{TypeDeclaration, TypeModule, TypeSource, TypeTarget};
use tree_sitter::Node;

use crate::hooks::{Cx, any_named_child, child_by_field, strip_quotes, text};

pub(super) fn type_module(cx: &Cx<'_, '_>, root: Node<'_>) -> Option<TypeModule> {
    let forwarding = !any_named_child(root, |module| {
        module.kind() == "module_definition"
            && any_named_child(module, |node| {
                !matches!(
                    node.kind(),
                    "identifier"
                        | "qualified_identifier"
                        | "comment"
                        | "documentation_comment"
                        | "module_import_declaration"
                        | "named_import_declaration"
                        | "wildcard_import_declaration"
                        | "module_export_declaration"
                        | "named_export_declaration"
                        | "wildcard_export_declaration"
                )
            })
    });
    let mut file = TypeModule {
        package: cx.path.strip_suffix(".qnt")?.into(),
        declarations: Vec::new(),
        sources: Vec::new(),
    };
    let mut owners = HashSet::new();
    let mut cursor = root.walk();
    for module in root
        .named_children(&mut cursor)
        .filter(|n| n.kind() == "module_definition")
    {
        let owner = identifier(cx, child_by_field(module, "name")?)?;
        if !owners.insert(owner.clone()) {
            return None;
        }
        if forwarding {
            forward(cx, module, &owner, &mut file)?;
        } else {
            declare(cx, module, &owner, &mut file.declarations);
        }
    }
    (!file.declarations.is_empty()).then_some(file)
}

fn declare(cx: &Cx<'_, '_>, module: Node<'_>, owner: &str, out: &mut Vec<TypeDeclaration>) {
    out.push(TypeDeclaration {
        name: owner.into(),
        target: None,
    });
    let mut cursor = module.walk();
    for node in module.named_children(&mut cursor) {
        if !matches!(
            node.kind(),
            "operator_definition"
                | "value_definition"
                | "type_alias_declaration"
                | "uninterpreted_type_declaration"
                | "constant_declaration"
                | "variable_declaration"
        ) {
            continue;
        }
        if let Some(name) = child_by_field(node, "name").and_then(|n| identifier(cx, n)) {
            out.push(TypeDeclaration {
                name: format!("{owner}.{name}").into(),
                target: None,
            });
        }
    }
}

struct Binding<'s> {
    module: Cow<'s, str>,
    source: usize,
    visible_from: usize,
    members: Option<HashSet<Cow<'s, str>>>,
}

fn bindings<'s>(
    cx: &Cx<'_, 's>,
    module: Node<'_>,
    owner: &str,
    sources: &mut Vec<TypeSource>,
) -> Option<HashMap<Cow<'s, str>, Binding<'s>>> {
    let mut bindings = HashMap::<_, Binding<'s>>::new();
    let mut cursor = module.walk();
    for import in module
        .named_children(&mut cursor)
        .filter(|n| n.kind().ends_with("_import_declaration"))
    {
        let name = identifier(cx, child_by_field(import, "module")?)?;
        let source = local_source(cx, child_by_field(import, "source")?)?;
        if name == owner {
            return None;
        }
        let binding = match bindings.entry(name.clone()) {
            Entry::Occupied(entry) => {
                let previous = entry.into_mut();
                if previous.module != name || sources[previous.source] != source {
                    return None;
                }
                previous
            }
            Entry::Vacant(entry) => {
                let index = sources.len();
                sources.push(source);
                entry.insert(Binding {
                    module: name.clone(),
                    source: index,
                    visible_from: 0,
                    members: Some(HashSet::new()),
                })
            }
        };
        if let Some(member) = child_by_field(import, "name") {
            if let Some(members) = &mut binding.members {
                members.insert(identifier(cx, member)?);
            }
        } else {
            binding.members = None;
        }
        let index = binding.source;
        if let Some(alias) = child_by_field(import, "alias") {
            let alias = identifier(cx, alias)?;
            if alias == owner {
                return None;
            }
            let bound = bindings.entry(alias).or_insert(Binding {
                module: name,
                source: index,
                visible_from: import.end_byte(),
                members: None,
            });
            if bound.source != index {
                return None;
            }
        }
    }
    Some(bindings)
}

fn forward(cx: &Cx<'_, '_>, module: Node<'_>, owner: &str, file: &mut TypeModule) -> Option<()> {
    let bindings = bindings(cx, module, owner, &mut file.sources)?;
    let mut whole = None;
    let mut unique = true;
    let mut cursor = module.walk();
    for export in module
        .named_children(&mut cursor)
        .filter(|n| n.kind().ends_with("_export_declaration"))
    {
        let name = identifier(cx, child_by_field(export, "module")?)?;
        let binding = bindings.get(&name)?;
        if export.start_byte() < binding.visible_from {
            return None;
        }
        let member = match child_by_field(export, "name") {
            Some(node) => Some(identifier(cx, node)?),
            None => None,
        };
        let selected = match (&binding.members, &member) {
            (Some(names), Some(name)) if !names.contains(name) => return None,
            (Some(names), None) if names.len() == 1 => names.iter().next(),
            (Some(_), None) => return None,
            _ => member.as_ref(),
        };
        let target = TypeTarget {
            source: binding.source,
            name: match selected {
                Some(name) => format!("{}.{name}", binding.module).into(),
                None => binding.module.as_ref().into(),
            },
        };
        let exported = match member {
            Some(member) => format!("{owner}.{member}"),
            None if export.kind() == "wildcard_export_declaration" => format!("{owner}.*"),
            None => {
                let namespace = match child_by_field(export, "alias") {
                    Some(alias) => identifier(cx, alias)?,
                    None => name,
                };
                format!("{owner}.{namespace}::")
            }
        };
        file.declarations.push(TypeDeclaration {
            name: exported.into(),
            target: Some(target.clone()),
        });
        unique &= whole.as_ref().is_none_or(|previous| *previous == target);
        whole = Some(target);
    }
    if unique {
        file.declarations.push(TypeDeclaration {
            name: owner.into(),
            target: Some(whole?),
        });
    }
    Some(())
}

fn identifier<'s>(cx: &Cx<'_, 's>, node: Node<'_>) -> Option<Cow<'s, str>> {
    match node.kind() {
        "identifier" => Some(Cow::Borrowed(text(cx, node))),
        "qualified_identifier" => {
            let raw = text(cx, node);
            if !raw.contains(['/', ' ', '\t', '\n', '\r']) {
                return Some(Cow::Borrowed(raw));
            }
            let mut name = String::new();
            let mut cursor = node.walk();
            for part in node
                .named_children(&mut cursor)
                .filter(|n| n.kind() == "identifier")
            {
                if !name.is_empty() {
                    name.push_str("::");
                }
                name.push_str(text(cx, part));
            }
            Some(Cow::Owned(name))
        }
        _ => None,
    }
}

fn local_source(cx: &Cx<'_, '_>, source: Node<'_>) -> Option<TypeSource> {
    let spec = strip_quotes(text(cx, source));
    if spec.starts_with('/')
        || spec.contains(['\\', ':', '$', '\0', '\r', '\n'])
        || matches!(spec.rsplit('/').next()?, "" | "." | "..")
    {
        return None;
    }
    let mut parts: Vec<_> = cx.path.split('/').collect();
    parts.pop();
    for segment in spec.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            _ => parts.push(segment),
        }
    }
    let path = parts.join("/");
    (path != cx.path.strip_suffix(".qnt")?).then(|| TypeSource::Package(path.into_boxed_str()))
}
