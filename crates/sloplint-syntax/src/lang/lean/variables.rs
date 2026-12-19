use std::collections::HashMap;
use std::ops::Range;

use tree_sitter::Node;

use super::funcs::{BINDER_KINDS, binder_names, name_depth};
use super::scope::component;
use crate::hooks::{Cx, child_by_field, text};

#[derive(Default)]
pub(crate) struct Variables<'s> {
    spans: HashMap<&'s str, Vec<Range<usize>>>,
}

impl<'s> Variables<'s> {
    pub(crate) fn collect(cx: &Cx<'_, 's>, root: Node<'_>) -> Self {
        let mut scopes = Vec::new();
        let mut active = Vec::new();
        let mut vars = Self::default();
        let mut cursor = root.walk();
        for command in root.named_children(&mut cursor) {
            match command.kind() {
                "variable" => vars.bind(cx, command, &mut active),
                "section" | "namespace" | "mutual" => {
                    scopes.extend(std::iter::repeat_n(active.len(), name_depth(cx, command)));
                }
                "end" => {
                    let from = scopes.len().saturating_sub(name_depth(cx, command));
                    if let Some(&cut) = scopes.get(from) {
                        scopes.truncate(from);
                        vars.close(&mut active, cut, command.start_byte());
                    }
                }
                _ => {}
            }
        }
        vars
    }

    fn bind(&mut self, cx: &Cx<'_, 's>, command: Node<'_>, active: &mut Vec<&'s str>) {
        let mut names = Vec::new();
        let mut cursor = command.walk();
        for part in command.named_children(&mut cursor) {
            if BINDER_KINDS.contains(&part.kind()) {
                binder_names(cx, part, &mut names);
            } else if part.kind() == "identifier" && child_by_field(command, "type") != Some(part) {
                names.push(text(cx, part));
            }
        }
        let body = child_by_field(command, "body");
        let span = body.map_or(command.end_byte()..usize::MAX, |node| node.byte_range());
        for name in names {
            let name = component(name);
            let entries = self.spans.entry(name).or_default();
            if entries
                .last()
                .is_some_and(|range| range.contains(&span.start))
            {
                continue;
            }
            entries.push(span.clone());
            if body.is_none() {
                active.push(name);
            }
        }
    }

    fn close(&mut self, active: &mut Vec<&'s str>, cut: usize, end: usize) {
        for name in active.drain(cut..) {
            if let Some(span) = self
                .spans
                .get_mut(name)
                .and_then(|ranges| ranges.last_mut())
            {
                span.end = end;
            }
        }
    }

    pub(crate) fn binds(&self, name: &str, offset: usize) -> bool {
        self.spans.get(component(name)).is_some_and(|ranges| {
            let index = ranges.partition_point(|r| r.end <= offset);
            ranges.get(index).is_some_and(|r| r.contains(&offset))
        })
    }
}
