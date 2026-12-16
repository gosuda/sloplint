use std::borrow::Cow;

use sloplint_core::facts::{FileFacts, Pos, Visibility, WorldFacts};
use tree_sitter::Node;

use crate::SwiftScopes;

pub(crate) fn qualify_protocols(
    root: Node<'_>,
    facts: &FileFacts<'_>,
    world: &mut WorldFacts,
) -> SwiftScopes {
    let protocols = facts
        .types
        .iter()
        .filter(|ty| ty.abstraction && ty.visibility != Visibility::Exported);
    for (ty, site) in protocols.zip(&mut world.abstractions) {
        let declaration = enclosing(root, ty.pos, "protocol_declaration");
        let name = ty.name.trim_matches('`');
        if let Some(owner) = owner_path(facts.source, declaration) {
            site.name = format!("{owner}.{name}").into();
        } else if name != ty.name {
            site.name = name.into();
        }
    }
    let mut scopes = Vec::new();
    let refs = facts
        .impls
        .iter()
        .filter(|item| !item.is_generic && !item.child_is_abstract);
    for (index, (reference, site)) in refs.zip(&mut world.impls).enumerate() {
        let specifier = enclosing(root, reference.pos, "inheritance_specifier");
        let Some(user) = specifier.child_by_field_name("inherits_from") else {
            continue;
        };
        let name = path(facts.source, user);
        if name != site.name.as_ref() {
            site.name = name.into_owned().into_boxed_str();
        }
        if let Some(declaration) = specifier.parent()
            && let Some(owner) = owner_path(facts.source, declaration)
        {
            scopes.push((index, owner));
        }
    }
    scopes.into_boxed_slice()
}

fn enclosing<'t>(root: Node<'t>, pos: Pos, kind: &str) -> Node<'t> {
    let byte = usize::try_from(pos.byte).expect("source offsets fit in memory");
    let node = root.named_descendant_for_byte_range(byte, byte + 1);
    std::iter::successors(node, Node::parent)
        .find(|node| node.kind() == kind)
        .expect("Swift site belongs to the declaration that emitted it")
}

fn owner_path(source: &str, declaration: Node<'_>) -> Option<Box<str>> {
    let mut owners: Vec<_> = std::iter::successors(declaration.parent(), Node::parent)
        .filter(|n| n.kind() == "class_declaration")
        .filter_map(|n| n.child_by_field_name("name"))
        .map(|name| path(source, name))
        .collect();
    if owners.is_empty() {
        return None;
    }
    owners.reverse();
    Some(owners.join(".").into_boxed_str())
}

fn path<'s>(source: &'s str, node: Node<'_>) -> Cow<'s, str> {
    let text = &source[node.byte_range()];
    if !text.contains(['.', '<']) {
        return Cow::Borrowed(text.trim_matches('`'));
    }
    let mut cursor = node.walk();
    let mut parts = node
        .named_children(&mut cursor)
        .filter(|child| child.kind() == "type_identifier")
        .map(|child| source[child.byte_range()].trim_matches('`'));
    let mut name = Cow::Borrowed(parts.next().unwrap_or(text));
    for part in parts {
        name.to_mut().push('.');
        name.to_mut().push_str(part);
    }
    name
}
