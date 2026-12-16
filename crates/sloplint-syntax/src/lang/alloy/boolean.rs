//! `util/boolean`'s `Bool` as the boolean primitive. A file reaches the
//! signature only through its own `open` of the module; a local `Bool`
//! declaration makes the bare name ambiguous, leaving only the open's
//! alias, and a parameter named `Bool` shadows the bare name for the
//! parameters after it.

use tree_sitter::Node;

use super::imports::module_path;
use crate::hooks::{
    Cx, FileSetKind, child_by_field, first_named_child_matching, named_children, rfind_named_child,
    text,
};

const BOOL: &str = "Bool";

/// Qualifiers that resolve `Bool` to `util/boolean`; `""` is the bare name.
fn qualifiers<'a, 's>(cx: &'a Cx<'_, 's>) -> &'a [&'s str] {
    cx.file_names(FileSetKind::Type, || {
        cx.root()
            .map_or_else(Vec::new, |root| file_qualifiers(cx, root))
    })
}

fn file_qualifiers<'s>(cx: &Cx<'_, 's>, root: Node<'_>) -> Vec<&'s str> {
    let mut qualifiers = Vec::new();
    let mut opened = false;
    let mut declared = false;
    for paragraph in named_children(root) {
        if paragraph.kind() != "open_decl" {
            declared |= declares_bool(cx, paragraph);
        } else if child_by_field(paragraph, "name")
            .is_some_and(|module| module_path(cx, module) == "util/boolean")
        {
            opened = true;
            qualifiers.extend(child_by_field(paragraph, "alias").map(|alias| text(cx, alias)));
        }
    }
    if opened && !declared {
        qualifiers.push("");
    }
    qualifiers
}

/// Signatures, fields, enum constants, predicates, functions and macros
/// share the namespace a bound's bare `Bool` resolves in.
fn declares_bool(cx: &Cx<'_, '_>, paragraph: Node<'_>) -> bool {
    let named =
        |field: &str| child_by_field(paragraph, field).is_some_and(|name| text(cx, name) == BOOL);
    let listed = |list: Node<'_>| {
        named_children(list)
            .into_iter()
            .any(|name| name.kind() == "name" && text(cx, name) == BOOL)
    };
    match paragraph.kind() {
        "pred_decl" | "fun_decl" | "let_decl" => named("name"),
        "enum_decl" => {
            named("name")
                || first_named_child_matching(paragraph, &["name_list"]).is_some_and(listed)
        }
        "sig_decl" => {
            child_by_field(paragraph, "names").is_some_and(listed)
                || first_named_child_matching(paragraph, &["sig_body"]).is_some_and(|body| {
                    named_children(body)
                        .into_iter()
                        .filter_map(|field| first_named_child_matching(field, &["name_list"]))
                        .any(listed)
                })
        }
        _ => false,
    }
}

/// `Bool`, `one Bool`, `B/Bool` and parenthesized spellings bind exactly
/// one atom; `lone`, `some`, `set` and `seq` bounds and relations do not.
pub(super) fn binds_one_bool(cx: &Cx<'_, '_>, bound: Node<'_>, bare_shadowed: bool) -> bool {
    let mut node = bound;
    let mut multiplied = false;
    loop {
        match node.kind() {
            "paren_expression" | "sig_ref" => {}
            "multiplicity_expression"
                if !multiplied
                    && child_by_field(node, "operator").is_some_and(|op| op.kind() == "one") =>
            {
                multiplied = true;
            }
            "qual_name" => return names_bool(cx, node, bare_shadowed),
            _ => return false,
        }
        let Some(inner) = rfind_named_child(node, |child| !child.is_extra()) else {
            return false;
        };
        node = inner;
    }
}

fn names_bool(cx: &Cx<'_, '_>, name: Node<'_>, bare_shadowed: bool) -> bool {
    let mut cursor = name.walk();
    let mut segments = name
        .children(&mut cursor)
        .filter(|part| !part.is_extra() && part.kind() != "/");
    let (Some(first), second, None) = (segments.next(), segments.next(), segments.next()) else {
        return false;
    };
    let (qualifier, last) = match second {
        Some(last) if first.kind() == "name" => (text(cx, first), last),
        Some(_) => return false,
        None if bare_shadowed => return false,
        None => ("", first),
    };
    text(cx, last) == BOOL && qualifiers(cx).contains(&qualifier)
}
