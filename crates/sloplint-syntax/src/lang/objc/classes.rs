use sloplint_core::facts::FileFacts;
use sloplint_core::facts::implementation::Classes;
use tree_sitter::Node;

use crate::hooks::{child_by_field, first_named_child_matching};

pub(crate) fn collect(root: Node<'_>, facts: &FileFacts<'_>) -> Option<Box<Classes>> {
    let mut classes = Classes::default();
    let source = facts.source;
    let mut pending = vec![root];
    while let Some(node) = pending.pop() {
        match node.kind() {
            "translation_unit" | "guarded_linkage" | "preproc_if" | "preproc_ifdef"
            | "preproc_ifndef" | "preproc_elif" | "preproc_elifdef" | "preproc_else" => {
                let mut cursor = node.walk();
                pending.extend(node.named_children(&mut cursor));
            }
            "class_implementation" if child_by_field(node, "category").is_none() => {
                if let Some(name) = first_named_child_matching(node, &["identifier"]) {
                    classes.implemented.push(source[name.byte_range()].into());
                }
            }
            "class_interface" => {
                if let (Some(name), Some(base)) = (
                    first_named_child_matching(node, &["identifier"]),
                    child_by_field(node, "superclass"),
                ) {
                    classes.parents.push((
                        source[name.byte_range()].into(),
                        source[base.byte_range()].into(),
                    ));
                }
            }
            _ => {}
        }
    }
    for adoption in &facts.impls {
        let at = adoption.pos.byte as usize;
        let Some(node) = root.named_descendant_for_byte_range(at, at + 1) else {
            continue;
        };
        if let Some(interface) = std::iter::successors(Some(node), Node::parent)
            .find(|item| item.kind() == "class_interface")
            && let Some(name) = first_named_child_matching(interface, &["identifier"])
        {
            classes
                .adopters
                .push((adoption.name.into(), source[name.byte_range()].into()));
        }
    }
    (!classes.implemented.is_empty() || !classes.parents.is_empty() || !classes.adopters.is_empty())
        .then(|| Box::new(classes))
}
