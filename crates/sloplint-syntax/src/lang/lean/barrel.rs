//! Lean modules as typed module facts keyed by their exact scan-root path.
//!
//! `export N (x)` inside namespace `C` adds alias `C.x` for `N.x`. A file
//! forwards only when it holds one plain import, its exports, and scope
//! commands; every alias then targets the import's exact module key, where
//! the world must find `N.x` declared. Any other file contributes its
//! non-private named declarations, qualified by the open namespaces.

use sloplint_core::facts::{TypeDeclaration, TypeModule, TypeSource, TypeTarget};
use tree_sitter::Node;

use super::{COMMENT_KINDS, FUNCTION_KINDS};
use crate::hooks::{Cx, child_by_field, has_child_kind, named_children, text};

pub(super) fn type_module(cx: &Cx<'_, '_>, root: Node<'_>) -> Option<TypeModule> {
    let package = cx.path.strip_suffix(".lean")?;
    let mut scopes = Scopes::default();
    let mut definitions = Vec::new();
    let mut aliases = Vec::new();
    let mut source = None;
    let mut forwarding = true;
    for command in named_children(root) {
        match command.kind() {
            "namespace" | "section" | "end" | "mutual" => {
                forwarding &= command.kind() != "mutual";
                scopes.update(cx, command)?;
            }
            "declaration" => {
                forwarding = false;
                definitions.extend(defined(cx, command).map(|name| scopes.qualify(name)));
            }
            "import" if forwarding => {
                let key = plain_import(cx, command);
                forwarding = key.is_some() && source.is_none();
                source = key;
            }
            "export" if forwarding => {
                let exported = exports(cx, command, &scopes, &mut aliases);
                forwarding = exported.is_some();
            }
            "import" | "export" | "prelude" | "moduleTk" => {}
            kind if COMMENT_KINDS.contains(&kind) => {}
            _ => forwarding = false,
        }
    }
    let package = package.into();
    match source {
        Some(source) if forwarding && !aliases.is_empty() => Some(TypeModule {
            package,
            declarations: aliases
                .into_iter()
                .map(|(name, target)| TypeDeclaration {
                    name,
                    target: Some(TypeTarget {
                        source: 0,
                        name: target,
                    }),
                })
                .collect(),
            sources: vec![TypeSource::Package(source)],
        }),
        _ if definitions.is_empty() => None,
        _ => Some(TypeModule {
            package,
            declarations: definitions
                .into_iter()
                .map(|name| TypeDeclaration { name, target: None })
                .collect(),
            sources: Vec::new(),
        }),
    }
}

/// `import A.B` names module key `A/B`; `public`, `meta`, `all`, leading
/// dots, and interleaved comments are other import forms.
fn plain_import(cx: &Cx<'_, '_>, import: Node<'_>) -> Option<Box<str>> {
    if import.child_count() != 2 {
        return None;
    }
    let name = child_by_field(import, "name").filter(|name| name.kind() == "identifier")?;
    let name = text(cx, name);
    plain(name).then(|| name.replace('.', "/").into_boxed_str())
}

fn exports(
    cx: &Cx<'_, '_>,
    export: Node<'_>,
    scopes: &Scopes<'_>,
    out: &mut Vec<(Box<str>, Box<str>)>,
) -> Option<()> {
    let namespace = text(cx, child_by_field(export, "namespace")?);
    let namespace = namespace.strip_prefix("_root_.").unwrap_or(namespace);
    if !plain(namespace) {
        return None;
    }
    let mut cursor = export.walk();
    for id in export.children_by_field_name("only", &mut cursor) {
        let id = text(cx, id);
        if !plain(id) {
            return None;
        }
        out.push((
            scopes.qualify(id),
            format!("{namespace}.{id}").into_boxed_str(),
        ));
    }
    Some(())
}

fn defined<'s>(cx: &Cx<'_, 's>, declaration: Node<'_>) -> Option<&'s str> {
    let mut private = false;
    for child in named_children(declaration) {
        match child.kind() {
            "decl_modifiers" => private |= has_child_kind(child, "private"),
            kind if FUNCTION_KINDS.contains(&kind) || matches!(kind, "structure" | "inductive") => {
                let name = text(cx, child_by_field(child, "name")?);
                let root = name.strip_prefix("_root_.").unwrap_or(name);
                return (!private && plain(root)).then_some(name);
            }
            _ => {}
        }
    }
    None
}

/// Dotted names with plain components; `«…»` escapes and `_root_` stay unmodeled.
fn plain(name: &str) -> bool {
    !name.contains('«')
        && name
            .split('.')
            .all(|part| !part.is_empty() && part != "_root_")
}

/// Lean's scope stack: one entry per name component of `namespace` or
/// `section`, one unnamed entry per unnamed `section` or `mutual` block.
#[derive(Default)]
pub(super) struct Scopes<'s> {
    open: Vec<(Option<&'s str>, bool)>,
}

impl<'s> Scopes<'s> {
    pub(super) fn update(&mut self, cx: &Cx<'_, 's>, command: Node<'_>) -> Option<()> {
        let name = || child_by_field(command, "name").map(|n| text(cx, n));
        match command.kind() {
            "namespace" => self.open(Some(name()?), true),
            "section" => self.open(name(), false),
            "end" => self.close(name()),
            "mutual" => self.open(None, false),
            _ => Some(()),
        }
    }

    fn open(&mut self, name: Option<&'s str>, namespace: bool) -> Option<()> {
        match name {
            None => self.open.push((None, namespace)),
            Some(name) if plain(name) => self
                .open
                .extend(name.split('.').map(|part| (Some(part), namespace))),
            Some(_) => return None,
        }
        Some(())
    }

    /// `end` closes an unnamed scope; `end A.B` closes the scopes headed `A`, `B`.
    fn close(&mut self, name: Option<&str>) -> Option<()> {
        let Some(name) = name else {
            return matches!(self.open.pop(), Some((None, _))).then_some(());
        };
        let start = self.open.len().checked_sub(name.split('.').count())?;
        let closed = self.open.drain(start..).map(|(header, _)| header);
        closed.eq(name.split('.').map(Some)).then_some(())
    }

    fn namespaces(&self) -> impl Iterator<Item = &str> {
        self.open
            .iter()
            .filter(|(_, namespace)| *namespace)
            .filter_map(|(header, _)| *header)
    }

    pub(super) fn matches(&self, name: &str, full: &str) -> bool {
        if let Some(root) = name.strip_prefix("_root_.") {
            return root == full;
        }
        self.namespaces().chain(name.split('.')).eq(full.split('.'))
    }

    pub(super) fn qualify(&self, name: &str) -> Box<str> {
        if let Some(root) = name.strip_prefix("_root_.") {
            return root.into();
        }
        let mut full = String::new();
        for part in self.namespaces() {
            full.extend([part, "."]);
        }
        full.push_str(name);
        full.into_boxed_str()
    }
}
