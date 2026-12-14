use tree_sitter::Node;

use crate::hooks::{Cx, any_named_child, child_by_field, first_of_kind, has_child_kind, text};

fn identifier<'s>(cx: &Cx<'_, 's>, node: Node<'_>) -> &'s str {
    text(cx, node).trim_matches('`')
}

#[derive(Clone, Copy)]
struct Path<'s> {
    last: &'s str,
    standard_prefix: bool,
}

impl<'s> Path<'s> {
    const ROOT: Self = Self {
        last: "",
        standard_prefix: true,
    };

    fn member(self, last: &'s str) -> Self {
        let standard_prefix = self.standard_prefix
            && matches!(
                (self.last, last),
                ("", "java") | ("java", "lang") | ("lang", "Thread")
            );
        Self {
            last,
            standard_prefix,
        }
    }

    fn rebinds(self, name: &str, alias: Option<&str>) -> bool {
        alias.unwrap_or(self.last) == name && (!self.standard_prefix || self.last != name)
    }
}

fn kotlin_rebinds(cx: &Cx<'_, '_>, import: Node<'_>, name: &str) -> bool {
    let Some(qualified) = first_of_kind(import, &["qualified_identifier"]) else {
        return false;
    };
    if has_child_kind(import, "*") {
        return false;
    }
    let alias = first_of_kind(import, &["identifier"]).map(|id| identifier(cx, id));
    let mut cursor = qualified.walk();
    let path = qualified
        .named_children(&mut cursor)
        .filter(|part| part.kind() == "identifier")
        .fold(Path::ROOT, |path, part| path.member(identifier(cx, part)));
    path.rebinds(name, alias)
}

fn selector_rebinds(cx: &Cx<'_, '_>, path: Path<'_>, selector: Node<'_>, name: &str) -> bool {
    match selector.kind() {
        "identifier" => path.member(identifier(cx, selector)).rebinds(name, None),
        "as_renamed_identifier" | "arrow_renamed_identifier" => {
            let (Some(member), Some(alias)) = (
                child_by_field(selector, "name"),
                child_by_field(selector, "alias"),
            ) else {
                return false;
            };
            path.member(identifier(cx, member))
                .rebinds(name, Some(identifier(cx, alias)))
        }
        _ => false,
    }
}

pub(super) fn rebinds(cx: &Cx<'_, '_>, import: Node<'_>, name: &str) -> bool {
    if import.kind() == "import" {
        return kotlin_rebinds(cx, import, name);
    }

    let mut scala_path = Path::ROOT;
    let mut at_path_start = true;
    let mut cursor = import.walk();
    for child in import.children(&mut cursor) {
        let found = match child.kind() {
            "identifier" | "operator_identifier" => {
                let segment = text(cx, child);
                if !at_path_start || segment != "_root_" {
                    scala_path = scala_path.member(segment.trim_matches('`'));
                }
                at_path_start = false;
                continue;
            }
            "," => scala_path.rebinds(name, None),
            "namespace_selectors" => {
                any_named_child(child, |sel| selector_rebinds(cx, scala_path, sel, name))
            }
            "as_renamed_identifier" => selector_rebinds(cx, scala_path, child, name),
            "namespace_wildcard" | "given" => false,
            _ => continue,
        };
        if found {
            return true;
        }
        scala_path = Path::ROOT;
        at_path_start = true;
    }
    scala_path.rebinds(name, None)
}
