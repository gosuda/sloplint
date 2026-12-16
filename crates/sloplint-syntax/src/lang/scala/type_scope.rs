use tree_sitter::Node;

use super::items::unquote;
use super::patterns::{names_type_parameter, rename_parts};
use crate::hooks::{Cx, child_by_field, text};

pub(super) fn type_name_shadowed(node: Node<'_>, cx: &Cx<'_, '_>, name: &str) -> bool {
    if names_type_parameter(node, cx, name) {
        return true;
    }
    let mut scope = node.parent();
    while let Some(s) = scope {
        scope = s.parent();
        let sequential = s.kind() == "block";
        let mut explicit_standard = false;
        let mut imported = false;
        let mut cursor = s.walk();
        for c in s.named_children(&mut cursor) {
            if matches!(
                c.kind(),
                "type_definition"
                    | "class_definition"
                    | "trait_definition"
                    | "enum_definition"
                    | "object_definition"
            ) && child_by_field(c, "name").is_some_and(|n| unquote(text(cx, n)) == name)
            {
                return true;
            }
            if c.kind() == "package_clause"
                && c.start_byte() <= node.start_byte()
                && child_by_field(c, "name").is_some_and(|path| {
                    text(cx, path).split('.').any(|p| unquote(p.trim()) == name)
                })
            {
                return true;
            }
            if c.kind() == "import_declaration"
                && (!sequential || c.end_byte() <= node.start_byte())
            {
                imported |= import_binds_name(cx, c, name);
                explicit_standard |= directly_imports_standard(cx, c, name);
            }
        }
        if explicit_standard || imported {
            return !explicit_standard;
        }
    }
    false
}

#[derive(Clone, Copy)]
struct ImportPrefix<'s> {
    segments: [&'s str; 4],
    count: usize,
    last: &'s str,
}

impl<'s> ImportPrefix<'s> {
    fn push(&mut self, segment: &'s str) {
        if self.count < self.segments.len() {
            self.segments[self.count] = segment;
        }
        self.count += 1;
        self.last = segment;
    }

    fn clear(&mut self) {
        self.count = 0;
        self.last = "";
    }

    fn slice(&self) -> Option<&[&'s str]> {
        self.segments.get(..self.count)
    }

    fn with_extra(&self, extra: &'s str) -> Option<([&'s str; 4], usize)> {
        let total = self.count + 1;
        if total > self.segments.len() {
            return None;
        }
        let mut full = ["", "", "", ""];
        full[..self.count].copy_from_slice(&self.segments[..self.count]);
        full[self.count] = extra;
        Some((full, total))
    }
}

fn directly_imports_standard(cx: &Cx<'_, '_>, node: Node<'_>, name: &str) -> bool {
    let mut path = ImportPrefix {
        segments: [""; 4],
        count: 0,
        last: "",
    };
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        match child.kind() {
            "identifier" | "operator_identifier" => path.push(unquote(text(cx, child))),
            "import" | "." => {}
            "," => {
                if path
                    .slice()
                    .is_some_and(|parts| standard_member_path(name, parts))
                {
                    return true;
                }
                path.clear();
            }
            "namespace_wildcard" => {
                path.clear();
            }
            "namespace_selectors" => {
                if selectors_import_standard(cx, &path, child, name) {
                    return true;
                }
                path.clear();
            }
            "as_renamed_identifier" | "arrow_renamed_identifier" => {
                if rename_parts(cx, child).is_some_and(|(original, alias)| {
                    alias == name
                        && path
                            .with_extra(original)
                            .is_some_and(|(full, total)| standard_member_path(name, &full[..total]))
                }) {
                    return true;
                }
                path.clear();
            }
            _ if child.is_extra() => {}
            _ => return false,
        }
    }
    path.slice()
        .is_some_and(|parts| standard_member_path(name, parts))
}

fn selectors_import_standard(
    cx: &Cx<'_, '_>,
    prefix: &ImportPrefix<'_>,
    node: Node<'_>,
    name: &str,
) -> bool {
    let mut cursor = node.walk();
    node.named_children(&mut cursor).any(|selector| {
        let member = match selector.kind() {
            "identifier" | "operator_identifier" => unquote(text(cx, selector)),
            "as_renamed_identifier" | "arrow_renamed_identifier" => {
                let Some((original, alias)) = rename_parts(cx, selector) else {
                    return false;
                };
                if alias != name {
                    return false;
                }
                original
            }
            _ => return false,
        };
        member == name
            && prefix
                .with_extra(member)
                .is_some_and(|(path, len)| standard_member_path(name, &path[..len]))
    })
}

fn standard_member_path(name: &str, path: &[&str]) -> bool {
    match name {
        "Either" => matches!(
            path,
            ["scala", "Either"]
                | ["scala", "util", "Either"]
                | ["_root_", "scala", "Either"]
                | ["_root_", "scala", "util", "Either"]
        ),
        "Throwable" | "Exception" => {
            matches!(path, ["java", "lang", last] | ["_root_", "java", "lang", last] if *last == name)
        }
        "scala" | "java" => matches!(path, [only] | ["_root_", only] if *only == name),
        _ => false,
    }
}

fn standard_wildcard_prefix(prefix: &ImportPrefix<'_>) -> bool {
    let offset = usize::from(prefix.count > 0 && prefix.segments[0] == "_root_");
    let effective = prefix.count - offset;
    (effective == 0 && prefix.count > 0)
        || prefix
            .segments
            .get(offset)
            .is_some_and(|first| *first == "scala" || *first == "java")
}

fn declarator_binds_name(prefix: &ImportPrefix<'_>, name: &str) -> bool {
    prefix.last == name
        && prefix
            .slice()
            .is_none_or(|path| !standard_member_path(name, path))
}

fn member_binds_name(prefix: &ImportPrefix<'_>, member: &str, name: &str) -> bool {
    member == name
        && prefix
            .with_extra(member)
            .is_none_or(|(full, total)| !standard_member_path(name, &full[..total]))
}

fn renamed_binds_name(prefix: &ImportPrefix<'_>, original: &str, alias: &str, name: &str) -> bool {
    alias == name
        && prefix
            .with_extra(original)
            .is_none_or(|(full, total)| !standard_member_path(name, &full[..total]))
}

fn wildcard_binds_name(prefix: &ImportPrefix<'_>, name: &str) -> bool {
    prefix.last != name && !standard_wildcard_prefix(prefix)
}

fn selectors_bind_name(
    cx: &Cx<'_, '_>,
    prefix: &ImportPrefix<'_>,
    node: Node<'_>,
    name: &str,
) -> bool {
    let mut wildcard = false;
    let mut hidden = false;
    let mut cursor = node.walk();
    for selector in node.named_children(&mut cursor) {
        match selector.kind() {
            "identifier" | "operator_identifier" => {
                if member_binds_name(prefix, unquote(text(cx, selector)), name) {
                    return true;
                }
            }
            "namespace_wildcard" => {
                wildcard |= text(cx, selector) != "given";
            }
            "as_renamed_identifier" | "arrow_renamed_identifier" => {
                if let Some((original, alias)) = rename_parts(cx, selector) {
                    if renamed_binds_name(prefix, original, alias, name) {
                        return true;
                    }
                    if original == name && alias != name {
                        hidden = true;
                    }
                }
            }
            _ => {}
        }
    }
    wildcard && !hidden && wildcard_binds_name(prefix, name)
}

fn import_binds_name(cx: &Cx<'_, '_>, import: Node<'_>, name: &str) -> bool {
    let mut prefix = ImportPrefix {
        segments: ["", "", "", ""],
        count: 0,
        last: "",
    };
    let mut cursor = import.walk();
    for child in import.children(&mut cursor) {
        match child.kind() {
            "identifier" | "operator_identifier" => prefix.push(unquote(text(cx, child))),
            "," => {
                if declarator_binds_name(&prefix, name) {
                    return true;
                }
                prefix.clear();
            }
            "namespace_wildcard" => {
                if text(cx, child) != "given" && wildcard_binds_name(&prefix, name) {
                    return true;
                }
                prefix.clear();
            }
            "namespace_selectors" => {
                if selectors_bind_name(cx, &prefix, child, name) {
                    return true;
                }
                prefix.clear();
            }
            "as_renamed_identifier" | "arrow_renamed_identifier" => {
                if rename_parts(cx, child).is_some_and(|(original, alias)| {
                    renamed_binds_name(&prefix, original, alias, name)
                }) {
                    return true;
                }
                prefix.clear();
            }
            _ => {}
        }
    }
    declarator_binds_name(&prefix, name)
}
