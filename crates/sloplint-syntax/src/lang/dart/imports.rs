use std::borrow::Cow;

use sloplint_core::facts::{Import, ImportKind, ImportScope, Pos};
use tree_sitter::Node;

use crate::hooks::{
    Cx, any_named_child, child_by_field, first_named_child_matching, has_child_kind,
    named_children, pos_of, strip_quotes, text,
};

fn export_uri<'s>(cx: &Cx<'_, 's>, c: Node<'_>) -> Option<&'s str> {
    let u = child_by_field(c, "uri")?;
    let inner = if u.kind() == "configurable_uri" {
        first_named_child_matching(u, &["uri"])?
    } else {
        u
    };
    uri_literal(cx, inner)
}

fn uri_literal<'s>(cx: &Cx<'_, 's>, inner: Node<'_>) -> Option<&'s str> {
    let lit = first_named_child_matching(inner, &["string_literal"])?;
    let literal = text(cx, lit);
    Some(strip_quotes(literal.strip_prefix('r').unwrap_or(literal)))
}

fn has_show(spec: Node<'_>) -> bool {
    any_named_child(spec, |c| {
        c.kind() == "combinator" && has_child_kind(c, "show")
    })
}

pub(crate) fn sdk_prefixes<'s>(cx: &Cx<'_, 's>, library: &str, member: &str) -> Vec<&'s str> {
    let Some(root) = cx.root() else {
        return Vec::new();
    };
    let mut prefixes = Vec::new();
    let mut competing = Vec::new();
    let mut implicit_core = library == "dart:core";
    let mut cursor = root.walk();
    for directive in root.named_children(&mut cursor) {
        let Some(import) = first_named_child_matching(directive, &["library_import"]) else {
            continue;
        };
        let Some(spec) = first_named_child_matching(import, &["import_specification"]) else {
            continue;
        };
        let Some(uri) = export_uri(cx, spec) else {
            continue;
        };
        if uri == library {
            implicit_core = false;
        }
        let prefix = child_by_field(spec, "alias").map_or("", |alias| text(cx, alias));
        if prefix == member {
            competing.push("");
        }
        if prefix == "_" || !exposes(cx, spec, member) {
            continue;
        }
        let conditional =
            child_by_field(spec, "uri").is_some_and(|u| has_child_kind(u, "configuration_uri"));
        if uri == library && !conditional {
            prefixes.push(prefix);
        } else if conditional || !prefix.is_empty() || has_show(spec) {
            competing.push(prefix);
        }
    }
    if implicit_core {
        prefixes.push("");
    }
    prefixes.retain(|prefix| !competing.contains(prefix));
    prefixes
}

fn exposes(cx: &Cx<'_, '_>, spec: Node<'_>, member: &str) -> bool {
    !any_named_child(spec, |comb| {
        if comb.kind() != "combinator" {
            return false;
        }
        let listed = any_named_child(comb, |id| {
            id.kind() == "identifier" && text(cx, id) == member
        });
        has_child_kind(comb, "show") != listed
    })
}

fn join_rel(dir: &str, uri: &str) -> Option<String> {
    let mut parts: Vec<&str> = if dir.is_empty() {
        Vec::new()
    } else {
        dir.split('/').collect()
    };
    for seg in uri.split('/') {
        if seg == "." || seg.is_empty() {
            continue;
        } else if seg == ".." {
            parts.pop()?;
        } else {
            parts.push(seg);
        }
    }
    Some(parts.join("/"))
}

fn is_barrel_edge(kind: &str) -> bool {
    kind == "library_import"
        || kind == "library_name"
        || kind == "part_directive"
        || kind == "part_of_directive"
        || kind == "script_tag"
        || kind == "comment"
        || kind == "block_comment"
        || kind == "documentation_block_comment"
        || kind == "documentation_comment"
}

fn dart_external_root(module: &str) -> Option<&str> {
    if module.starts_with("dart:") {
        return None;
    }
    let rest = module.strip_prefix("package:")?;
    let end = rest.find('/').unwrap_or(rest.len());
    let pkg = &rest[..end];
    (!pkg.is_empty()).then_some(pkg)
}

struct ImportEmit<'a, 's> {
    module: &'s str,
    root: Option<&'s str>,
    pos: Pos,
    reexport: bool,
    out: &'a mut Vec<Import<'s>>,
}

impl<'a, 's> ImportEmit<'a, 's> {
    fn namespace(&mut self, name: &'s str, alias: Option<&'s str>) {
        self.out.push(Import {
            pos: self.pos,
            module: Cow::Borrowed(self.module),
            name,
            alias,
            kind: ImportKind::Namespace,
            scope: ImportScope::Module,
            in_test: false,
            is_reexport: self.reexport,
            external_root: self.root,
        });
    }
    fn named(&mut self, name: &'s str) {
        self.out.push(Import {
            pos: self.pos,
            module: Cow::Borrowed(self.module),
            name,
            alias: None,
            kind: ImportKind::Named,
            scope: ImportScope::Module,
            in_test: false,
            is_reexport: self.reexport,
            external_root: self.root,
        });
    }
    fn show_one(&mut self, cx: &Cx<'_, 's>, comb: Node<'_>) {
        for id in named_children(comb) {
            if id.kind() == "identifier" {
                self.named(text(cx, id));
            }
        }
    }
    fn show_all(&mut self, cx: &Cx<'_, 's>, spec: Node<'_>) {
        for c in named_children(spec) {
            if c.kind() == "combinator" && has_child_kind(c, "show") {
                self.show_one(cx, c);
            }
        }
    }
}

pub(crate) fn imports<'s>(cx: &Cx<'_, 's>, n: Node<'_>, out: &mut Vec<Import<'s>>) {
    let kind = n.kind();
    if kind != "library_import" && kind != "library_export" {
        return;
    }
    let spec = if kind == "library_import" {
        match first_named_child_matching(n, &["import_specification"]) {
            Some(s) => s,
            None => return,
        }
    } else {
        n
    };
    let Some(module) = export_uri(cx, spec) else {
        return;
    };
    let mut emit = ImportEmit {
        module,
        root: dart_external_root(module),
        pos: pos_of(n),
        reexport: kind == "library_export",
        out,
    };
    if has_show(spec) {
        emit.show_all(cx, spec);
        return;
    }
    let alias = child_by_field(spec, "alias").map(|a| text(cx, a));
    let mut segs = module;
    if let Some(at) = module.rfind('/') {
        segs = &module[at + 1..];
    } else if let Some(at) = module.rfind(':') {
        segs = &module[at + 1..];
    }
    let stem = segs
        .strip_suffix(".dart")
        .filter(|stem| !stem.is_empty())
        .unwrap_or(segs);
    emit.namespace(stem, alias);
}

fn export_paths(cx: &Cx<'_, '_>, directive: Node<'_>, dir: &str) -> Option<Vec<String>> {
    let spec = child_by_field(directive, "uri")?;
    let mut paths = Vec::new();
    for child in named_children(spec) {
        let uri = match child.kind() {
            "uri" => child,
            "configuration_uri" => first_named_child_matching(child, &["uri"])?,
            _ => continue,
        };
        let name = uri_literal(cx, uri)?;
        if name.starts_with("package:") {
            paths.push(name.to_owned());
        } else if name.contains(':') || name.starts_with('/') {
            return None;
        } else {
            paths.push(join_rel(dir, name)?);
        }
    }
    (!paths.is_empty()).then_some(paths)
}

pub(crate) fn barrel(cx: &Cx<'_, '_>, root: Node<'_>) -> Option<sloplint_core::facts::Barrel> {
    if root.kind() != "source_file" {
        return None;
    }
    let dir = cx.path.rsplit_once('/').map_or("", |(dir, _)| dir);
    let mut targets = Vec::new();
    for c in named_children(root) {
        let directive = if c.kind() == "import_or_export" {
            first_named_child_matching(c, &["library_export", "library_import"]).unwrap_or(c)
        } else {
            c
        };
        if directive.kind() == "library_export" {
            if let Some(paths) = export_paths(cx, directive, dir) {
                targets.push(paths);
            }
        } else if !is_barrel_edge(directive.kind()) {
            return None;
        }
    }
    (!targets.is_empty()).then_some(sloplint_core::facts::Barrel { targets })
}
