//! C type heads: tagged records and typedef aliases.

use sloplint_core::facts::{TypeDef, Visibility};
use tree_sitter::Node;

use crate::hooks::{Cx, TypeHead, child_by_field, pos_of, text};
use crate::lang::c_family::{in_function, inner};

pub(super) fn tag_typedef<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> Option<TypeHead<'s>> {
    child_by_field(n, "body")?;
    let name_node = child_by_field(n, "name")?;
    let public = !in_function(cx);
    Some(TypeHead {
        def: Some(TypeDef {
            name: text(cx, name_node),
            pos: pos_of(name_node),
            visibility: if public {
                Visibility::Exported
            } else {
                Visibility::Private
            },
            abstraction: false,
        }),
        impls: Vec::new(),
        container: None,
    })
}
pub(super) fn alias_typedef<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> Option<TypeHead<'s>> {
    let mut current = child_by_field(n, "declarator")?;
    loop {
        if current.kind() == "type_identifier" || current.kind() == "identifier" {
            let public = !in_function(cx);
            return Some(TypeHead {
                def: Some(TypeDef {
                    name: text(cx, current),
                    pos: pos_of(current),
                    visibility: if public {
                        Visibility::Exported
                    } else {
                        Visibility::Private
                    },
                    abstraction: false,
                }),
                impls: Vec::new(),
                container: None,
            });
        }
        {
            let next = inner(current)?;
            current = next
        }
    }
}
