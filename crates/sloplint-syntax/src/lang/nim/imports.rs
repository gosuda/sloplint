use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};

use sloplint_core::facts::{Barrel, Import, ImportKind, ImportScope, Pos};
use tree_sitter::Node;

use super::{COMMENT_KINDS, FUNCTION_KINDS, module_level};
use crate::hooks::{Cx, child_by_field, first_of_kind, named_children, pos_of, text};

const IMPORT_KINDS: &[&str] = &["import_statement", "import_from_statement"];

pub(crate) type Imports<'s> = HashMap<BindingKey<'s>, Vec<Spec<'s>>>;

#[derive(Clone, Copy, Eq)]
pub(crate) struct BindingKey<'s>(&'s str);

impl BindingKey<'_> {
    fn bytes(&self) -> impl Iterator<Item = u8> {
        let mut bytes = self.0.trim_matches('`').bytes();
        bytes.next().into_iter().chain(
            bytes
                .filter(|&byte| byte != b'_')
                .map(|byte| byte.to_ascii_lowercase()),
        )
    }
}

impl PartialEq for BindingKey<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.bytes().eq(other.bytes())
    }
}

impl Hash for BindingKey<'_> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        const UTF8_TERMINATOR: u8 = 0xff;
        for byte in self.bytes() {
            state.write_u8(byte);
        }
        state.write_u8(UTF8_TERMINATOR);
    }
}

pub(super) fn same_spelling(left: &str, right: &str) -> bool {
    BindingKey(left) == BindingKey(right)
}

#[derive(Clone)]
pub(crate) struct Spec<'s> {
    pos: Pos,
    module: Cow<'s, str>,
    name: &'s str,
    alias: Option<&'s str>,
    root: Option<&'s str>,
}

impl<'s> Spec<'s> {
    fn import(self, kind: ImportKind, scope: ImportScope, is_reexport: bool) -> Import<'s> {
        Import {
            pos: self.pos,
            module: self.module,
            name: self.name,
            alias: self.alias,
            kind,
            scope,
            in_test: false,
            is_reexport,
            external_root: self.root,
        }
    }

    fn binding(&self) -> BindingKey<'s> {
        BindingKey(self.alias.unwrap_or(self.name))
    }

    fn is_library(&self) -> bool {
        self.module.starts_with("std/") || self.module.starts_with("pkg/")
    }
}

pub(super) fn imports<'s>(cx: &Cx<'_, 's>, n: Node<'_>, out: &mut Vec<Import<'s>>) {
    if !matches!(
        n.kind(),
        "import_statement" | "include_statement" | "import_from_statement" | "export_statement"
    ) {
        return;
    }
    let scope = if cx
        .ancestors()
        .any(|ancestor| FUNCTION_KINDS.contains(&ancestor.kind()))
    {
        ImportScope::FunctionLocal
    } else {
        ImportScope::Module
    };
    match n.kind() {
        "import_statement" => {
            for item in items_of(n) {
                out.extend(
                    specs_of(cx, item)
                        .into_iter()
                        .map(|spec| spec.import(ImportKind::Wildcard, scope, false)),
                );
            }
        }
        "include_statement" => {
            for item in items_of(n) {
                out.extend(specs_of(cx, item).into_iter().map(|spec| {
                    Spec { name: "", ..spec }.import(ImportKind::Wildcard, scope, false)
                }));
            }
        }
        "import_from_statement" => {
            let Some(module) = child_by_field(n, "module") else {
                return;
            };
            let kind = if items_of(n).iter().any(|name| name.kind() == "nil_literal") {
                ImportKind::Namespace
            } else {
                ImportKind::Named
            };
            out.extend(
                specs_of(cx, module)
                    .into_iter()
                    .map(|spec| spec.import(kind, scope, false)),
            );
        }
        "export_statement" => {
            let Some(root) = cx.root() else {
                return;
            };
            out.extend(
                reexported(cx, n, root)
                    .into_iter()
                    .map(|spec| spec.import(ImportKind::Wildcard, scope, true)),
            );
        }
        _ => {}
    }
}

pub(super) fn items_of(n: Node<'_>) -> Vec<Node<'_>> {
    let mut items = Vec::new();
    for child in named_children(n) {
        match child.kind() {
            "expression_list" => items.extend(
                named_children(child)
                    .into_iter()
                    .filter(|node| !COMMENT_KINDS.contains(&node.kind())),
            ),
            "except_clause" => {}
            kind if COMMENT_KINDS.contains(&kind) => {}
            _ => items.push(child),
        }
    }
    items
}

fn specs_of<'s>(cx: &Cx<'_, 's>, item: Node<'_>) -> Vec<Spec<'s>> {
    let (path, alias) = split_alias(cx, item);
    let prefix = if path.kind() == "prefix_expression" {
        child_by_field(path, "operator")
    } else {
        child_by_field(path, "left")
    };
    if let Some(prefix) = prefix
        && let Some(group) = first_of_kind(path, &["array_construction"])
    {
        let raw_prefix = text(cx, prefix).trim_end_matches('/');
        let prefix = compact(raw_prefix);
        let root = package_root(raw_prefix);
        let mut cursor = group.walk();
        return group
            .named_children(&mut cursor)
            .filter(|member| !COMMENT_KINDS.contains(&member.kind()))
            .map(|member| {
                let (module, alias) = split_alias(cx, member);
                let raw = text(cx, module);
                Spec {
                    pos: pos_of(member),
                    module: Cow::Owned(format!("{prefix}/{}", compact(raw))),
                    name: last_segment(raw),
                    alias,
                    root: root.or_else(|| (prefix == "pkg").then(|| first_segment(raw))),
                }
            })
            .collect();
    }
    let raw = text(cx, path);
    vec![Spec {
        pos: pos_of(path),
        module: compact(raw),
        name: last_segment(raw),
        alias,
        root: package_root(raw),
    }]
}

pub(super) fn split_alias<'t, 's>(cx: &Cx<'_, 's>, item: Node<'t>) -> (Node<'t>, Option<&'s str>) {
    if child_by_field(item, "operator").is_some_and(|op| op.kind() == "as")
        && let Some(left) = child_by_field(item, "left")
        && let Some(right) = child_by_field(item, "right")
    {
        return (left, Some(text(cx, right)));
    }
    (item, None)
}

fn package_root(raw: &str) -> Option<&str> {
    let (prefix, path) = raw.trim_matches('"').split_once('/')?;
    (prefix.trim() == "pkg").then(|| first_segment(path))
}

fn first_segment(raw: &str) -> &str {
    raw.trim_start().split('/').next().unwrap_or(raw).trim()
}

fn last_segment(raw: &str) -> &str {
    let last = raw
        .rsplit('/')
        .next()
        .unwrap_or(raw)
        .trim()
        .trim_matches('"');
    last.strip_suffix(".nim").unwrap_or(last)
}

fn compact(raw: &str) -> Cow<'_, str> {
    if !raw.contains('"') && !raw.contains(char::is_whitespace) {
        return Cow::Borrowed(raw);
    }
    let mut quoted = false;
    Cow::Owned(
        raw.chars()
            .filter(|&ch| {
                if ch == '"' {
                    quoted = !quoted;
                    return false;
                }
                quoted || !ch.is_whitespace()
            })
            .collect(),
    )
}

/// Every import spec of the file in statement order, built once per file.
/// `root` is always the file root.
fn imported_specs<'a, 's>(cx: &'a Cx<'_, 's>, root: Node<'_>) -> &'a Imports<'s> {
    cx.nim_imports(|| {
        let mut statements = Vec::new();
        module_level(root, IMPORT_KINDS, &mut statements);
        let mut imported = Imports::new();
        for statement in statements {
            match statement.kind() {
                "import_statement" => {
                    for module in items_of(statement) {
                        for spec in specs_of(cx, module) {
                            imported.entry(spec.binding()).or_default().push(spec);
                        }
                    }
                }
                _ => {
                    let Some(module) = child_by_field(statement, "module") else {
                        continue;
                    };
                    let items = items_of(statement);
                    let symbols: Vec<&str> =
                        if items.iter().any(|item| item.kind() == "nil_literal") {
                            Vec::new()
                        } else {
                            items
                                .into_iter()
                                .filter(|item| {
                                    item.id() != module.id()
                                        && matches!(item.kind(), "identifier" | "accent_quoted")
                                })
                                .map(|item| text(cx, item))
                                .collect()
                        };
                    for spec in specs_of(cx, module) {
                        imported
                            .entry(spec.binding())
                            .or_default()
                            .push(spec.clone());
                        for &symbol in &symbols {
                            imported
                                .entry(BindingKey(symbol))
                                .or_default()
                                .push(spec.clone());
                        }
                    }
                }
            }
        }
        for matches in imported.values_mut() {
            matches.sort_unstable_by_key(|spec| spec.pos.byte);
        }
        imported
    })
}

fn export_binding(item: Node<'_>) -> Option<Node<'_>> {
    if item.kind() != "dot_expression" {
        return Some(item);
    }
    let module = child_by_field(item, "left")?;
    let member = child_by_field(item, "right")?;
    let symbol = |n: Node<'_>| matches!(n.kind(), "identifier" | "accent_quoted");
    (symbol(module) && symbol(member)).then_some(module)
}

fn reexported<'s>(cx: &Cx<'_, 's>, export: Node<'_>, root: Node<'_>) -> Vec<Spec<'s>> {
    let imported = imported_specs(cx, root);
    let mut used = HashSet::new();
    let mut specs = Vec::new();
    for item in items_of(export) {
        let Some(binding) = export_binding(item) else {
            continue;
        };
        let name = BindingKey(text(cx, binding));
        let Some(matches) = imported.get(&name) else {
            continue;
        };
        let pos = pos_of(item);
        let visible = matches.partition_point(|spec| spec.pos.byte < pos.byte);
        if let Some(found) = matches[..visible].last()
            && (item.kind() != "dot_expression" || found.binding() == name)
        {
            if !used.insert(name) {
                continue;
            }
            specs.push(Spec {
                pos,
                ..found.clone()
            });
        }
    }
    specs
}

pub(super) fn barrel(cx: &Cx<'_, '_>, root: Node<'_>) -> Option<Barrel> {
    let mut exports = Vec::new();
    for child in named_children(root) {
        match child.kind() {
            "export_statement" => exports.push(child),
            kind if IMPORT_KINDS.contains(&kind) || COMMENT_KINDS.contains(&kind) => {}
            _ => return None,
        }
    }
    let mut specs = exports
        .into_iter()
        .flat_map(|export| reexported(cx, export, root))
        .peekable();
    specs.peek()?;
    let dir = cx.path.rsplit_once('/').map_or("", |(dir, _)| dir);
    let mut target_order = HashMap::new();
    for spec in specs.filter(|spec| !spec.is_library()) {
        let Some(local) = joined(dir, &spec.module) else {
            continue;
        };
        let mut candidates = vec![local];
        if !spec.module.starts_with('.') && !dir.is_empty() {
            candidates.extend(joined("", &spec.module));
        }
        let next = target_order.len();
        target_order.entry(candidates).or_insert(next);
    }
    let mut targets = vec![Vec::new(); target_order.len()];
    for (candidates, index) in target_order {
        targets[index] = candidates;
    }
    Some(Barrel { targets })
}

fn joined(dir: &str, module: &str) -> Option<String> {
    let module = module.strip_suffix(".nim").unwrap_or(module);
    let mut parts: Vec<&str> = dir.split('/').filter(|part| !part.is_empty()).collect();
    for segment in module.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            _ => parts.push(segment),
        }
    }
    Some(format!("{}.nim", parts.join("/")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hooks::{ChainRoots, FileNameSets, MemberStates};
    use crate::{CustomRules, FileInput, Parsers, analyze};
    use sloplint_core::lang::Lang;
    use sloplint_core::role::CodeRole;

    fn barrel_targets(src: &str) -> Option<Vec<Vec<String>>> {
        let mut parser = tree_sitter::Parser::new();
        parser
            .set_language(&tree_sitter_nim::LANGUAGE.into())
            .expect("tree-sitter-nim grammar");
        let tree = parser.parse(src, None).expect("parse nim");
        let root = tree.root_node();
        let levels = vec![vec![root]];
        let members = MemberStates::default();
        let chains = ChainRoots::default();
        let file_names = FileNameSets::default();
        let cx = Cx::file(src, "facade.nim", Lang::Nim, &members, &chains, &file_names).scoped(
            &[],
            &[],
            &levels,
        );
        barrel(&cx, root).map(|b| b.targets)
    }

    #[test]
    fn barrel_lists_reexports_in_export_order() {
        let src = "import a\nimport b\nexport b\nexport a\nexport b\n";
        assert_eq!(
            barrel_targets(src),
            Some(vec![vec!["b.nim".to_string()], vec!["a.nim".to_string()]])
        );
    }

    #[test]
    fn barrel_reexports_an_import_at_most_once() {
        for src in [
            "import a\nexport a, a\n",
            "import a\nexport a\nexport a\n",
            "import a as first\nimport a as second\nexport first\nexport second\n",
            "import a\nimport ./a\nexport a, a\n",
        ] {
            assert_eq!(
                barrel_targets(src),
                Some(vec![vec!["a.nim".to_string()]]),
                "{src}"
            );
        }
    }

    #[test]
    fn barrel_resolves_each_export_against_the_visible_import() {
        for src in [
            "import left/a, right/a\nexport a\n",
            "import left/a, right/a\nexport a, a\n",
            "import left/a, right/a\nexport a\nexport a\n",
            "import right/a\nexport a\nimport left/a\n",
        ] {
            assert_eq!(
                barrel_targets(src),
                Some(vec![vec!["right/a.nim".to_string()]]),
                "{src}"
            );
        }
        assert_eq!(
            barrel_targets("import left/a\nexport a\nimport right/a\nexport a\n"),
            Some(vec![
                vec!["left/a.nim".to_string()],
                vec!["right/a.nim".to_string()]
            ])
        );
    }

    #[test]
    fn barrel_resolves_named_from_imports_once_in_source_order() {
        for src in [
            "from bridge import thing\nexport thing\nexport thing\n",
            "from bridge import thing\nexport thing, thing\n",
            "from bridge import `renderPage`\nexport render_page\n",
        ] {
            assert_eq!(
                barrel_targets(src),
                Some(vec![vec!["bridge.nim".to_string()]]),
                "{src}"
            );
        }
        for src in [
            "from left/a import thing\nfrom right/a import thing\nexport thing\n",
            "from left/a import thing\nfrom right/a import thing\nexport thing, thing\n",
            "from left/a import thing\nfrom right/a import thing\nexport thing\nexport thing\n",
            "from right/a import thing\nexport thing\nfrom left/a import thing\n",
            "from left/a import renderPage\nfrom right/a import render_page\nexport renderPage\n",
            "from right/a import renderPage\nexport render_page\nfrom left/a import render_page\n",
        ] {
            assert_eq!(
                barrel_targets(src),
                Some(vec![vec!["right/a.nim".to_string()]]),
                "{src}"
            );
        }
        assert_eq!(
            barrel_targets(
                "from left/a import thing\nexport thing\nfrom right/a import thing\nexport thing\n"
            ),
            Some(vec![
                vec!["left/a.nim".to_string()],
                vec!["right/a.nim".to_string()]
            ])
        );
        assert_eq!(
            barrel_targets("from helpers as h import render\nexport render\n"),
            Some(vec![vec!["helpers.nim".to_string()]])
        );
        for src in [
            "from std/os import sleep\nexport sleep\n",
            "from pkg/web import client\nexport client\n",
        ] {
            assert_eq!(barrel_targets(src), Some(vec![]), "{src}");
        }
        for src in [
            "from bridge import renderPage\nexport Render_page\n",
            "from bridge import thing as renamed\nexport renamed\n",
            "from bridge import thing as renamed\nexport thing\n",
        ] {
            assert_eq!(barrel_targets(src), None, "{src}");
        }
    }

    #[test]
    fn barrel_deduplicates_whole_candidate_groups_without_merging_export_sites() {
        let input = FileInput {
            lang: Lang::Nim,
            path: "src/facade.nim",
            source: "import ./a\nimport a as api\nimport std/os, pkg/web\nexport a, api\nexport api\nexport os, web\n",
            role: CodeRole::Library,
        };
        let rules = CustomRules::compile(&[]).expect("empty rule set");
        let analysis = analyze(&mut Parsers::new(), &input, &rules);
        assert_eq!(analysis.parse_error, None);
        let facts = analysis.facts;
        assert_eq!(
            facts.barrel.expect("barrel").targets,
            [vec!["src/a.nim"], vec!["src/a.nim", "a.nim"]]
        );
        assert_eq!(
            facts
                .imports
                .iter()
                .filter(|import| import.is_reexport)
                .map(|import| (import.module.as_ref(), import.pos.line))
                .collect::<Vec<_>>(),
            [
                ("./a", 4),
                ("a", 4),
                ("a", 5),
                ("std/os", 6),
                ("pkg/web", 6)
            ]
        );
    }

    #[test]
    fn barrel_targets_never_escape_the_scan_root() {
        let input = FileInput {
            lang: Lang::Nim,
            path: "src/facade.nim",
            source: "import ../../external, ../local\nexport external, local\n",
            role: CodeRole::Library,
        };
        let rules = CustomRules::compile(&[]).expect("empty rule set");
        let analysis = analyze(&mut Parsers::new(), &input, &rules);
        assert_eq!(analysis.parse_error, None);
        assert_eq!(
            analysis.facts.barrel.expect("barrel").targets,
            [vec!["local.nim"]]
        );
    }

    #[test]
    fn barrel_skips_unexported_imports() {
        let src = "import a\nimport c\nexport a\n";
        assert_eq!(barrel_targets(src), Some(vec![vec!["a.nim".to_string()]]));
    }

    #[test]
    fn barrel_absent_without_exports() {
        let src = "import a\n";
        assert_eq!(barrel_targets(src), None);
    }

    #[test]
    fn qualified_exports_share_one_module_target_across_statements() {
        let source =
            "import core/fields as keys\nexport keys.label\nexport keys.width, keys.label\n";
        assert_eq!(
            barrel_targets(source),
            Some(vec![vec!["core/fields.nim".into()]])
        );
        assert_eq!(
            barrel_targets("from fields import row\nexport row.width\n"),
            None
        );
    }
}
