use std::collections::{HashMap, HashSet};

use sloplint_core::facts::{FileFacts, NamedSite, Visibility, WorldFacts};
use sloplint_core::finding::source_column;
use tree_sitter::Node;

use crate::hooks::{child_by_field, first_named_child_matching, has_child_kind, pos_of};

pub(crate) fn resolve(root: Node<'_>, facts: &FileFacts<'_>, world: &mut WorldFacts) {
    let mut modules = HashMap::new();
    let mut methods = HashMap::new();
    let hidden = facts
        .types
        .iter()
        .filter(|ty| ty.abstraction && ty.visibility != Visibility::Exported);
    let sites = std::mem::take(&mut world.abstractions);
    for (ty, mut site) in hidden.zip(sites) {
        let byte = usize::try_from(ty.pos.byte).expect("offset belongs to this source");
        let Some(decl) = root
            .named_descendant_for_byte_range(byte, byte + 1)
            .and_then(|id| id.parent())
        else {
            continue;
        };
        let Some(body) = local_body(decl) else {
            continue;
        };
        let module = modules
            .entry(body.id())
            .or_insert_with(|| implementations(facts.source, body));
        let Some(Some(class)) = module.get(ty.name).copied() else {
            continue;
        };
        let members = methods
            .entry(class.id())
            .or_insert_with(|| implemented_members(facts.source, class));
        if !members_complete(facts.source, decl, members) {
            continue;
        }
        let Some(name) = qualified(facts.source, body, ty.name) else {
            continue;
        };
        let pos = pos_of(class);
        site.name = name.clone();
        world.abstractions.push(site);
        world.impls.push(NamedSite {
            name,
            line: pos.line,
            column: source_column(&facts.line_starts, facts.source, pos),
        });
    }
}

fn local_body(decl: Node<'_>) -> Option<Node<'_>> {
    if decl.kind() != "trait_decl"
        || has_child_kind(decl, "generic_parameters")
        || has_child_kind(decl, "extends_clause")
    {
        return None;
    }
    decl.parent().filter(|n| n.kind() == "module_body")
}

fn qualified(source: &str, body: Node<'_>, name: &str) -> Option<Box<str>> {
    let mut parts = vec![name];
    for module in std::iter::successors(body.parent(), Node::parent)
        .filter(|n| n.kind() == "module_definition")
    {
        if has_child_kind(module, "refines_clause")
            || has_child_kind(module, "replaces_clause")
            || module
                .prev_named_sibling()
                .is_some_and(|n| n.kind() == "decl_modifier")
        {
            return None;
        }
        let path = child_by_field(module, "name")?;
        if path.named_child_count() != 1 {
            return None;
        }
        parts.push(&source[path.byte_range()]);
    }
    parts.reverse();
    Some(parts.join(".").into_boxed_str())
}

fn implementations<'s, 't>(source: &'s str, body: Node<'t>) -> HashMap<&'s str, Option<Node<'t>>> {
    let mut candidates = HashMap::new();
    let mut cursor = body.walk();
    for child in body.named_children(&mut cursor) {
        let Some(clause) = first_named_child_matching(child, &["extends_clause"]) else {
            continue;
        };
        let concrete = child.kind() == "class_decl" && !has_child_kind(child, "generic_parameters");
        let mut base = clause.walk();
        for ty in clause
            .named_children(&mut base)
            .filter(|n| n.kind() == "named_type")
        {
            let Some(path) = first_named_child_matching(ty, &["qualified_name"]) else {
                continue;
            };
            let Some(last) = path
                .named_children(&mut path.walk())
                .filter(|id| id.kind() == "identifier")
                .last()
            else {
                continue;
            };
            let key = &source[last.byte_range()];
            let direct = concrete && ty.byte_range() == last.byte_range();
            candidates
                .entry(key)
                .and_modify(|value| *value = None)
                .or_insert(direct.then_some(child));
        }
    }
    candidates
}

fn members(decl: Node<'_>) -> impl Iterator<Item = Node<'_>> {
    (0..decl.named_child_count()).filter_map(move |i| {
        let item = decl.named_child(u32::try_from(i).ok()?)?;
        first_named_child_matching(item, &["function_decl", "method_decl"])
    })
}

fn defined(member: Node<'_>) -> bool {
    has_child_kind(member, "function_body") || has_child_kind(member, "block_statement")
}

fn implemented_members<'s>(source: &'s str, class: Node<'_>) -> HashSet<&'s str> {
    members(class)
        .filter(|&m| defined(m))
        .filter_map(|m| child_by_field(m, "name"))
        .map(|name| &source[name.byte_range()])
        .collect()
}

fn members_complete(source: &str, decl: Node<'_>, implemented: &HashSet<&str>) -> bool {
    members(decl).all(|m| {
        defined(m)
            || child_by_field(m, "name")
                .is_some_and(|name| implemented.contains(&source[name.byte_range()]))
    })
}
