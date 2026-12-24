use std::borrow::Cow;
use std::collections::HashMap;

use sloplint_core::facts::{Import, ImportKind, ImportScope};
use tree_sitter::Node;

use super::attrs::{has_bench_attr, has_test_attr, mod_is_test};
use crate::hooks::{Cx, child_by_field, has_child_kind, named_children, pos_of, text};

pub(super) struct UseFacts {
    pub scope: ImportScope,
    pub in_test: bool,
    pub is_reexport: bool,
}

fn encloses_fn(cx: &Cx<'_, '_>) -> bool {
    for ancestor in cx.ancestors() {
        match ancestor.kind() {
            "function_item" | "closure_expression" => return true,
            "source_file" => return false,
            _ => {}
        }
    }
    false
}

fn test_attr_on_ancestor(cx: &Cx<'_, '_>) -> bool {
    for ancestor in cx.ancestors() {
        match ancestor.kind() {
            "mod_item" => {
                if mod_is_test(cx, ancestor) {
                    return true;
                }
            }
            "function_item" => {
                if has_test_attr(cx, ancestor) || has_bench_attr(cx, ancestor) {
                    return true;
                }
            }
            "source_file" => return false,
            _ => {}
        }
    }
    false
}

pub(crate) struct ModuleChildren<'s> {
    children: HashMap<usize, Vec<&'s str>>,
    parents: HashMap<usize, usize>,
}

impl<'s> ModuleChildren<'s> {
    pub(crate) fn collect(cx: &Cx<'_, 's>, root: Node<'_>) -> Self {
        let mut out = Self {
            children: HashMap::new(),
            parents: HashMap::new(),
        };
        let mut pending = vec![(root, 0)];
        while let Some((node, scope)) = pending.pop() {
            let mut cursor = node.walk();
            for child in node.named_children(&mut cursor) {
                if child.kind() != "mod_item" {
                    pending.push((child, scope));
                    continue;
                }
                if matches!(node.kind(), "source_file" | "declaration_list")
                    && let Some(name) = child_by_field(child, "name")
                {
                    out.children.entry(scope).or_default().push(text(cx, name));
                }
                if let Some(body) = child_by_field(child, "body") {
                    let inner = body.start_byte();
                    out.parents.insert(inner, scope);
                    pending.push((body, inner));
                }
            }
        }
        out
    }

    fn children(&self, scope: usize) -> &[&'s str] {
        self.children.get(&scope).map_or(&[], Vec::as_slice)
    }

    fn parent(&self, scope: usize) -> Option<usize> {
        self.parents.get(&scope).copied()
    }
}

fn scope_key(cx: &Cx<'_, '_>) -> usize {
    cx.ancestors()
        .find(|n| n.kind() == "mod_item")
        .and_then(|n| child_by_field(n, "body"))
        .map_or(0, |body| body.start_byte())
}

pub(super) fn use_facts<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> UseFacts {
    UseFacts {
        scope: if encloses_fn(cx) {
            ImportScope::FunctionLocal
        } else {
            ImportScope::Module
        },
        in_test: test_attr_on_ancestor(cx),
        is_reexport: has_child_kind(n, "visibility_modifier"),
    }
}

fn first_segment_of(path: &str) -> &str {
    path.trim_start_matches(':')
        .split("::")
        .next()
        .unwrap_or("")
}

fn external_root_of(first: &str) -> Option<&str> {
    match first {
        "" | "std" | "core" | "alloc" | "crate" | "super" | "self" => None,
        root => Some(root),
    }
}

fn enclosing_mod_public(cx: &Cx<'_, '_>) -> bool {
    for ancestor in cx.ancestors() {
        if ancestor.kind() == "mod_item" {
            return has_child_kind(ancestor, "visibility_modifier");
        }
        if ancestor.kind() == "source_file" {
            return false;
        }
    }
    false
}

fn path_segments<'s>(parts: &[&'s str], path: &'s str) -> Vec<&'s str> {
    parts
        .iter()
        .flat_map(|p| p.split("::"))
        .chain(path.split("::"))
        .filter(|s| !s.is_empty())
        .collect()
}

fn same_file_child<'s>(cx: &Cx<'_, 's>, parts: &[&'s str], path: &'s str, absolute: bool) -> bool {
    if absolute {
        return false;
    }
    let segments = path_segments(parts, path);
    let Some(first) = segments.first().copied() else {
        return false;
    };
    let Some(root) = cx.root() else {
        return false;
    };
    let modules = cx.rust_module_children(|| ModuleChildren::collect(cx, root));
    let mut scope = scope_key(cx);
    let mut index = 0;
    match first {
        "crate" => {
            scope = 0;
            index = 1;
        }
        "self" => index = 1,
        "super" => {
            while segments.get(index) == Some(&"super") {
                let Some(parent) = modules.parent(scope) else {
                    return false;
                };
                scope = parent;
                index += 1;
            }
        }
        _ => {}
    }
    segments
        .get(index)
        .is_some_and(|name| modules.children(scope).contains(name))
}

fn starts_with_super(parts: &[&str], path: &str) -> bool {
    if let Some(first) = parts.first() {
        return first_segment_of(first) == "super";
    }
    first_segment_of(path) == "super"
}

fn root_first<'s>(parts: &[&'s str], path: &'s str) -> &'s str {
    if let Some(first) = parts.first() {
        return first_segment_of(first);
    }
    first_segment_of(path)
}

fn wildcard_kind<'s>(
    cx: &Cx<'_, 's>,
    parts: &[&'s str],
    path: &'s str,
    facts: &UseFacts,
    absolute: bool,
) -> (ImportKind, bool, Option<&'s str>) {
    let root = external_root_of(root_first(parts, path));
    if same_file_child(cx, parts, path, absolute) {
        return (ImportKind::Named, false, None);
    }
    if starts_with_super(parts, path) && !enclosing_mod_public(cx) {
        return (ImportKind::Named, false, None);
    }
    (ImportKind::Wildcard, facts.in_test, root)
}

fn joined_module<'s>(parts: &[&str], head: &'s str, fallback: &'s str) -> Cow<'s, str> {
    let joined = if parts.is_empty() {
        Cow::Borrowed(head.trim_end_matches(':'))
    } else {
        Cow::Owned(parts.join("::") + "::" + head)
    };
    let trimmed = joined.trim_end_matches(':');
    if trimmed.is_empty() {
        Cow::Borrowed(fallback)
    } else if trimmed.len() == joined.len() {
        joined
    } else {
        Cow::Owned(trimmed.to_owned())
    }
}

fn last_segment(value: &str) -> &str {
    value.rsplit("::").next().unwrap_or("")
}

fn leaf_parts<'s>(
    cx: &Cx<'_, 's>,
    n: Node<'_>,
    parts: &[&'s str],
) -> Option<(&'s str, Option<&'s str>, Vec<&'s str>)> {
    let (path, alias) = if n.kind() == "use_as_clause" {
        let alias = child_by_field(n, "alias").map_or("", |a| text(cx, a));
        (
            child_by_field(n, "path").map_or("", |p| text(cx, p)),
            Some(alias),
        )
    } else {
        (text(cx, n), None)
    };
    let own = parts.last().copied().unwrap_or("");
    if path == "self" && !own.is_empty() {
        let mut base = parts.to_vec();
        if base.last().is_some_and(|last| *last == own) {
            base.pop();
        }
        Some((own, alias, base))
    } else {
        Some((path, alias, parts.to_vec()))
    }
}

fn push_leaf<'s>(
    cx: &Cx<'_, 's>,
    n: Node<'_>,
    parts: &[&'s str],
    facts: &UseFacts,
    absolute: bool,
    out: &mut Vec<Import<'s>>,
) {
    let Some((path, alias, base)) = leaf_parts(cx, n, parts) else {
        return;
    };
    let name = last_segment(path);
    let head = path[..path.len() - name.len()].trim_end_matches(':');
    let module = joined_module(&base, head, name);
    let external_root = if same_file_child(cx, &base, path, absolute) {
        None
    } else {
        external_root_of(root_first(&base, path))
    };
    out.push(Import {
        pos: pos_of(n),
        module,
        name,
        alias,
        kind: ImportKind::Named,
        scope: facts.scope,
        in_test: facts.in_test,
        is_reexport: facts.is_reexport,
        external_root,
    });
}

fn push_wildcard<'s>(
    cx: &Cx<'_, 's>,
    n: Node<'_>,
    parts: &[&'s str],
    facts: &UseFacts,
    absolute: bool,
    out: &mut Vec<Import<'s>>,
) {
    let path = n.named_child(0).map_or("", |c| text(cx, c));
    let module = joined_module(parts, path, "*");
    let (kind, in_test, external_root) = wildcard_kind(cx, parts, path, facts, absolute);
    out.push(Import {
        pos: pos_of(n),
        module,
        name: "*",
        alias: None,
        kind,
        scope: facts.scope,
        in_test,
        is_reexport: facts.is_reexport,
        external_root,
    });
}

enum UseStep<'t> {
    Visit(Node<'t>),
    Restore(usize),
}

pub(super) fn push_use<'s>(
    cx: &Cx<'_, 's>,
    n: Node<'_>,
    parts: &mut Vec<&'s str>,
    facts: &UseFacts,
    out: &mut Vec<Import<'s>>,
) {
    let absolute = text(cx, n).starts_with("::");
    let mut steps = vec![UseStep::Visit(n)];
    while let Some(step) = steps.pop() {
        match step {
            UseStep::Restore(len) => parts.truncate(len),
            UseStep::Visit(node) => visit_use(cx, node, parts, facts, absolute, out, &mut steps),
        }
    }
}

fn visit_use<'s, 't>(
    cx: &Cx<'_, 's>,
    n: Node<'t>,
    parts: &mut Vec<&'s str>,
    facts: &UseFacts,
    absolute: bool,
    out: &mut Vec<Import<'s>>,
    steps: &mut Vec<UseStep<'t>>,
) {
    match n.kind() {
        "scoped_use_list" => {
            if let Some(path) = child_by_field(n, "path") {
                let base = parts.len();
                parts.push(text(cx, path));
                steps.push(UseStep::Restore(base));
            }
            steps.extend(child_by_field(n, "list").map(UseStep::Visit));
        }
        "use_list" => steps.extend(named_children(n).into_iter().rev().map(UseStep::Visit)),
        "use_wildcard" => push_wildcard(cx, n, parts, facts, absolute, out),
        "identifier" | "scoped_identifier" | "use_as_clause" | "self" | "crate" | "super" => {
            push_leaf(cx, n, parts, facts, absolute, out)
        }
        _ => {}
    }
}
