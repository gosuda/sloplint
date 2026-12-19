//! Lean module state: `initialize`-bound references, their writes inside
//! definitions, and `IO.getEnv` reads.

use sloplint_core::facts::{AmbientKind, Pos};
use tree_sitter::Node;

use super::{field_term, scope};
use crate::hooks::{Cx, FileSetKind, child_by_field, named_children, pos_of, text};

const REF_TYPES: &[&str] = &["IO.Ref", "ST.Ref"];

/// `ST.Ref` operations that replace or remove the stored value.
const REF_WRITES: &[&str] = &["set", "modify", "modifyGet", "swap", "take", "put"];

fn initialized_ref<'t>(cx: &Cx<'_, '_>, n: Node<'t>) -> Option<Node<'t>> {
    let name = child_by_field(n, "name").filter(|name| name.kind() == "identifier")?;
    let mut head = field_term(n, "type")?;
    while head.kind() == "app" {
        head = child_by_field(head, "fn")?;
    }
    REF_TYPES.contains(&text(cx, head)).then_some(name)
}

fn file_refs<'a, 's>(cx: &'a Cx<'_, 's>) -> &'a [&'s str] {
    cx.file_names(FileSetKind::Scope, || {
        cx.root().map_or_else(Vec::new, |root| {
            named_children(root)
                .into_iter()
                .filter(|command| command.kind() == "initialize")
                .filter_map(|command| initialized_ref(cx, command))
                .map(|name| text(cx, name))
                .collect()
        })
    })
}

pub(crate) fn ambient<'s>(
    cx: &Cx<'_, 's>,
    n: Node<'_>,
    in_function: bool,
    out: &mut Vec<(AmbientKind, &'s str, Pos)>,
) {
    if n.kind() == "initialize" {
        if let Some(name) = initialized_ref(cx, n) {
            out.push((AmbientKind::GlobalMutable, text(cx, name), pos_of(name)));
        }
        return;
    }
    if !in_function || n.kind() != "app" {
        return;
    }
    let Some(head) = child_by_field(n, "fn").filter(|head| head.kind() == "identifier") else {
        return;
    };
    let callee = text(cx, head);
    if callee == "_root_.IO.getEnv" || (callee == "IO.getEnv" && !scope::is_local(cx, "IO")) {
        out.push((AmbientKind::EnvRead, callee, pos_of(n)));
    } else if let Some((root, method)) = callee.split_once('.')
        && REF_WRITES.contains(&method)
        && file_refs(cx).contains(&root)
        && !scope::is_local(cx, root)
    {
        out.push((AmbientKind::GlobalWrite, root, pos_of(head)));
    }
}
