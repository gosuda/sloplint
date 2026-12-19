use std::borrow::Cow;

use sloplint_core::facts::{Barrel, Import, ImportKind, ImportScope};
use tree_sitter::Node;

use super::{COMMENT_KINDS, has_visibility_marker, last_segment};
use crate::hooks::{Cx, child_by_field, pos_of, rfind_named_child, text};

pub(super) fn module_path<'s>(cx: &Cx<'_, 's>, name: Node<'_>) -> Cow<'s, str> {
    let path = text(cx, name);
    if !path.contains(char::is_whitespace) && !path.contains("/*") {
        return Cow::Borrowed(path);
    }
    let mut cursor = name.walk();
    Cow::Owned(
        name.children(&mut cursor)
            .filter(|child| !child.is_extra())
            .map(|child| text(cx, child))
            .collect(),
    )
}

pub(super) fn imports<'s>(cx: &Cx<'_, 's>, open: Node<'_>, out: &mut Vec<Import<'s>>) {
    let Some(module) = child_by_field(open, "name") else {
        return;
    };
    let Some(name) = rfind_named_child(module, |child| child.kind() == "name") else {
        return;
    };
    let alias = child_by_field(open, "alias").map(|alias| text(cx, alias));
    out.push(Import {
        pos: pos_of(open),
        module: module_path(cx, module),
        name: text(cx, name),
        alias,
        // A plain Alloy `open` (parameterized or not) brings the module's
        // names into unqualified scope, so it is a wildcard import; aliased
        // opens are reached qualified (e.g. `ord/first`), so they are named.
        kind: if alias.is_some() {
            ImportKind::Named
        } else {
            ImportKind::Wildcard
        },
        scope: ImportScope::Module,
        in_test: false,
        is_reexport: false,
        external_root: Some(text(cx, module)),
    });
}

fn module_roots<'a>(mut file: &'a str, mut module: &'a str) -> Option<(&'a str, &'a str)> {
    while let Some((dir, _)) = file.rsplit_once('/')
        && let Some((namespace, _)) = module.rsplit_once('/')
    {
        if last_segment(dir) != last_segment(namespace) {
            return None;
        }
        file = dir;
        module = namespace;
    }
    Some((
        file.strip_suffix(last_segment(file))?,
        module.strip_suffix(last_segment(module))?,
    ))
}

pub(super) fn barrel(cx: &Cx<'_, '_>, root: Node<'_>) -> Option<Barrel> {
    let mut cursor = root.walk();
    let mut declaration = None;
    for child in root.named_children(&mut cursor) {
        match child.kind() {
            "module_decl" => declaration = Some(child_by_field(child, "name")?),
            "open_decl" => {}
            kind if COMMENT_KINDS.contains(&kind) => {}
            _ => return None,
        }
    }
    let module = declaration.map_or(Cow::Borrowed(""), |name| module_path(cx, name));
    let (base, prefix) = module_roots(cx.path, &module)?;
    let mut targets = Vec::new();
    for open in root.named_children(&mut cursor) {
        if open.kind() != "open_decl" || has_visibility_marker(open) {
            continue;
        }
        let path = module_path(cx, child_by_field(open, "name")?);
        if let Some(local) = path.strip_prefix(prefix) {
            targets.push(vec![format!("{base}{local}.als")]);
        }
    }
    (!targets.is_empty()).then_some(Barrel { targets })
}
