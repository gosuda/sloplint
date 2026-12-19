use std::collections::HashSet;

use sloplint_core::facts::{Barrel, ImportKind};
use tree_sitter::Node;

use super::argument_nodes;
use super::box_use::{Spec, box_call, identifier, parse_spec};
use crate::hooks::{Cx, child_by_field, trimmed};

#[derive(Default)]
struct Exports<'s> {
    names: Option<HashSet<&'s str>>,
    bound: HashSet<&'s str>,
    wildcard: Option<Vec<&'s str>>,
    ambiguous: bool,
}

impl<'s> Exports<'s> {
    fn declare(&mut self, cx: &Cx<'_, 's>, statement: Node<'_>) -> Option<()> {
        let names = self.names.get_or_insert_default();
        for argument in argument_nodes(statement) {
            if child_by_field(argument, "name").is_some() {
                return None;
            }
            names.insert(identifier(cx, child_by_field(argument, "value")?)?);
        }
        Some(())
    }

    fn forwarded(&mut self, spec: Spec<'s>) -> Option<Vec<&'s str>> {
        self.ambiguous |= !spec.complete;
        let names = self.names.as_ref()?;
        let mut forwards = false;
        let mut wildcard = false;
        for binding in spec.bindings {
            if binding.kind == ImportKind::Wildcard {
                wildcard = true;
            } else {
                let local = binding.alias.unwrap_or(binding.name);
                self.bound.insert(local);
                forwards |= names.contains(local);
            }
        }
        if wildcard {
            self.ambiguous |= self.wildcard.is_some() || forwards;
            if !forwards {
                self.wildcard = Some(spec.segments);
                return None;
            }
        }
        forwards.then_some(spec.segments)
    }

    fn unambiguous_wildcard(self) -> Option<Vec<&'s str>> {
        if self.ambiguous || self.names?.is_subset(&self.bound) {
            return None;
        }
        self.wildcard
    }
}

pub(super) fn barrel(cx: &Cx<'_, '_>, root: Node<'_>) -> Option<Barrel> {
    let mut uses = Vec::new();
    let mut exports = Exports::default();
    let mut cursor = root.walk();
    for statement in root
        .named_children(&mut cursor)
        .filter(|node| node.kind() != "comment")
    {
        if statement.kind() != "call" {
            return None;
        }
        match box_call(cx, statement)? {
            "use" => uses.push(statement),
            "export" => exports.declare(cx, statement)?,
            _ => return None,
        }
    }
    let dir = cx.path.rsplit_once('/').map_or("", |(dir, _)| dir);
    let paths = |segments: Vec<&str>| candidates(cx.path, dir, &segments);
    let mut targets = Vec::new();
    for call in uses {
        let tagged = exports.names.is_none() && export_tagged(cx, call);
        for argument in argument_nodes(call) {
            let Some(spec) = parse_spec(cx, argument) else {
                exports.ambiguous = true;
                continue;
            };
            let forwarded = if tagged {
                Some(spec.segments)
            } else {
                exports.forwarded(spec)
            };
            targets.extend(forwarded.and_then(paths));
        }
    }
    targets.extend(exports.unambiguous_wildcard().and_then(paths));
    (!targets.is_empty()).then_some(Barrel { targets })
}

fn candidates(path: &str, dir: &str, segments: &[&str]) -> Option<Vec<String>> {
    if !matches!(segments, ["." | "..", .., last] if !matches!(*last, "." | "..")) {
        return None;
    }
    let mut parts: Vec<&str> = dir.split('/').filter(|part| !part.is_empty()).collect();
    for &segment in segments {
        match segment {
            "." => {}
            ".." => {
                parts.pop()?;
            }
            _ => parts.push(segment),
        }
    }
    let base = parts.join("/");
    let paths: Vec<_> = [".r", ".R", "/__init__.r", "/__init__.R"]
        .iter()
        .map(|end| format!("{base}{end}"))
        .collect();
    (!paths.iter().any(|candidate| candidate == path)).then_some(paths)
}

fn export_tagged(cx: &Cx<'_, '_>, call: Node<'_>) -> bool {
    let mut row = call.start_position().row;
    let mut sibling = call.prev_named_sibling();
    while let Some(comment) =
        sibling.filter(|node| node.kind() == "comment" && node.end_position().row + 1 == row)
    {
        let Some(tag) = trimmed(cx, comment).strip_prefix("#'") else {
            return false;
        };
        if tag.trim() == "@export" {
            return true;
        }
        row = comment.start_position().row;
        sibling = comment.prev_named_sibling();
    }
    false
}
