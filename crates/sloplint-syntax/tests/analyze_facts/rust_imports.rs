//! Rust import lowering: comment-insensitive leaves, absolute lists, and
//! current-module children resolved from the importing scope.

use sloplint_core::facts::ImportKind;
use sloplint_core::lang::Lang;

use super::support::run_clean;

fn imports(source: &str) -> Vec<(ImportKind, Option<&str>, String)> {
    let analysis = run_clean(Lang::Rust, "case.rs", source);
    analysis
        .facts
        .imports
        .iter()
        .map(|import| (import.kind, import.external_root, import.module.to_string()))
        .collect()
}

#[test]
fn comments_between_standard_modules_are_not_packages() {
    let mods = [
        "mem",
        "io",
        "fmt",
        "fs",
        "path",
        "env",
        "process",
        "time",
        "thread",
        "sync",
        "collections",
        "cmp",
        "ops",
        "ptr",
        "str",
    ];
    let mut source = String::from("use {\n");
    for name in mods {
        source.push_str(&format!("    // {name}\n    std::{name},\n"));
    }
    source.push_str("};\n");
    let found = imports(&source);
    assert_eq!(found.len(), mods.len(), "one import per module: {found:?}");
    assert!(
        found
            .iter()
            .all(|(kind, root, _)| *kind == ImportKind::Named && root.is_none()),
        "comments must not become roots: {found:?}"
    );
}

#[test]
fn a_comment_inside_a_scoped_list_is_not_a_leaf() {
    let found = imports("use { /* memory */ std::mem, };\n");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].1, None);
}

#[test]
fn absolute_lists_keep_wildcards_and_named_leaves() {
    let found = imports("use ::{std::io::*, std::fmt::Display};\n");
    assert_eq!(found.len(), 2, "{found:?}");
    assert!(
        found.iter().any(|(kind, root, module)| *kind == ImportKind::Wildcard
            && root.is_none()
            && module.as_str() == "std::io"),
        "the absolute std wildcard must survive: {found:?}"
    );
    assert!(
        found
            .iter()
            .any(|(kind, root, _)| *kind == ImportKind::Named && root.is_none()),
        "the absolute named leaf must survive: {found:?}"
    );
}

#[test]
fn external_wildcards_survive_absolute_and_nested_lists() {
    let found = imports("use ext::*;\nuse ::{ext::*};\nuse ext::{a::{b::*, c}};\n");
    let wildcards: Vec<_> = found
        .iter()
        .filter(|(kind, _, _)| *kind == ImportKind::Wildcard)
        .collect();
    assert_eq!(wildcards.len(), 3, "{found:?}");
    assert!(
        wildcards.iter().all(|(_, root, _)| *root == Some("ext")),
        "every external wildcard must keep its root: {found:?}"
    );
}

#[test]
fn current_module_children_resolve_from_the_importing_scope() {
    let source =
        "mod outer {\n    mod inner {}\n    use inner::*;\n    use self::inner::*;\n    use ext::*;\n}\n";
    let found = imports(source);
    assert_eq!(found.len(), 3, "{found:?}");
    let local = found.iter().filter(|(_, root, _)| root.is_none()).count();
    let external = found
        .iter()
        .filter(|(_, root, _)| *root == Some("ext"))
        .count();
    assert_eq!((local, external), (2, 1), "{found:?}");
}

#[test]
fn sibling_modules_do_not_lend_their_children() {
    let source =
        "mod left {\n    mod inner {}\n    use ext::*;\n}\nmod right {\n    use inner::*;\n}\n";
    let found = imports(source);
    let right = found
        .iter()
        .find(|(_, _, module)| module.as_str() == "inner")
        .unwrap_or_else(|| panic!("no right-hand import in {found:?}"));
    assert_eq!(
        right.1,
        Some("inner"),
        "a sibling's module must not become a local child: {found:?}"
    );
}

#[test]
fn crate_prefixed_paths_resolve_at_the_root() {
    let found = imports(
        "mod shared {\n    pub struct Item;\n}\nmod client {\n    use crate::shared::*;\n}\n",
    );
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(
        found[0],
        (ImportKind::Named, None, "crate::shared".to_string()),
        "crate::shared is the root module, not a child of client: {found:?}"
    );
}

#[test]
fn absolute_external_wildcards_do_not_match_local_modules() {
    let direct = imports("mod client {\n    mod ext {}\n    use ::ext::*;\n    use ::ext::Thing;\n}\n");
    assert_eq!(direct.len(), 2, "{direct:?}");
    assert!(
        direct
            .iter()
            .any(|(kind, root, _)| *kind == ImportKind::Wildcard && *root == Some("ext")),
        "the leading-colon wildcard names the external crate: {direct:?}"
    );
    assert!(
        direct
            .iter()
            .any(|(kind, root, _)| *kind == ImportKind::Named && *root == Some("ext")),
        "the leading-colon named leaf keeps the external fan-out root: {direct:?}"
    );

    let grouped = imports("mod client {\n    mod ext {}\n    use ::{ext::*};\n}\n");
    assert_eq!(grouped.len(), 1, "{grouped:?}");
    assert_eq!(
        (grouped[0].0, grouped[0].1),
        (ImportKind::Wildcard, Some("ext")),
        "an absolute list keeps the same external meaning: {grouped:?}"
    );
}


#[test]
fn modules_inside_blocks_are_indexed_without_becoming_siblings() {
    let found = imports(
        "const _: () = {
    mod outer {
        mod inner {}
        use inner::*;
    }
};
",
    );
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(
        (found[0].0, found[0].1),
        (ImportKind::Named, None),
        "inner is a child of the block module even though outer is block-local: {found:?}"
    );
}

#[test]
fn repeated_super_segments_resolve_in_their_parent_scope() {
    let found = imports(
        "mod shared {}\nmod outer {\n    mod inner {\n        use super::super::shared::*;\n    }\n}\n",
    );
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(
        (found[0].0, found[0].1),
        (ImportKind::Named, None),
        "super::super reaches the root scope that declares shared: {found:?}"
    );
}
