//! Literal `Kernel#require` calls that run while the file loads with `self`
//! bound to `main`. Ruby's default and bundled gems count as the standard
//! library; `require_relative` and path features name local files.

use std::borrow::Cow;

use sloplint_core::facts::{Import, ImportKind, ImportScope};
use tree_sitter::Node;

use super::field_text;
use crate::hooks::{Cx, FileSetKind, child_by_field, only_named_child_matching, pos_of, text};

pub(super) fn require_import<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> Option<Import<'s>> {
    let method @ ("require" | "require_relative") = field_text(cx, n, "method")? else {
        return None;
    };
    let scope = kernel_scope(field_text(cx, n, "receiver"))?;
    let program = main_load_root(cx)?;
    let module = literal_feature(cx, n)?;
    let shadows = cx.file_names(scope, || overrides(cx, program, scope));
    if shadows.iter().any(|name| {
        *name == method
            && cx
                .src
                .substr_range(name)
                .is_some_and(|range| range.start < n.start_byte())
    }) {
        return None;
    }
    Some(Import {
        pos: pos_of(n),
        module: Cow::Borrowed(module),
        name: "",
        alias: None,
        kind: ImportKind::SideEffect,
        scope: ImportScope::Module,
        in_test: false,
        is_reexport: false,
        external_root: if method == "require_relative" {
            None
        } else {
            external_root(module)
        },
    })
}

pub(super) fn literal_feature<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> Option<&'s str> {
    let args = child_by_field(n, "arguments")?;
    let arg = only_named_child_matching(args, |child| child.kind() != "comment")?;
    if arg.kind() != "string" || arg.named_child_count() != 1 {
        return None;
    }
    let content = arg
        .named_child(0)
        .filter(|c| c.kind() == "string_content")?;
    Some(text(cx, content))
}

/// Statements that run while the file loads with `self` bound to `main`.
const MAIN_STATEMENT_GROUPS: &[&str] = &[
    "begin",
    "case",
    "else",
    "elsif",
    "ensure",
    "if",
    "if_modifier",
    "parenthesized_statements",
    "rescue",
    "rescue_modifier",
    "then",
    "unless",
    "unless_modifier",
    "when",
];

fn main_load_root<'t>(cx: &Cx<'t, '_>) -> Option<Node<'t>> {
    cx.ancestors()
        .find(|node| !MAIN_STATEMENT_GROUPS.contains(&node.kind()))
        .filter(|node| node.kind() == "program")
}

fn kernel_scope(receiver: Option<&str>) -> Option<FileSetKind> {
    match receiver {
        None | Some("self") => Some(FileSetKind::Scope),
        Some("Kernel" | "::Kernel") => Some(FileSetKind::Module),
        _ => None,
    }
}

fn overrides<'s>(cx: &Cx<'_, 's>, program: Node<'_>, scope: FileSetKind) -> Vec<&'s str> {
    let mut names = Vec::new();
    let mut cursor = program.walk();
    for stmt in program.named_children(&mut cursor) {
        let target = match stmt.kind() {
            "method" | "alias" => Some(FileSetKind::Scope),
            "singleton_method" => kernel_scope(field_text(cx, stmt, "object")),
            _ => continue,
        };
        if target != Some(scope) {
            continue;
        }
        if let Some(name) = field_text(cx, stmt, "name") {
            let name = name.trim_start_matches(':');
            if matches!(name, "require" | "require_relative") && !names.contains(&name) {
                names.push(name);
            }
        }
    }
    names
}

fn external_root(module: &str) -> Option<&str> {
    let feature = module
        .strip_suffix(".rb")
        .or_else(|| module.strip_suffix(".so"))
        .unwrap_or(module);
    let mut parts = feature.split('/');
    let root = parts.next()?;
    if root.is_empty()
        || root.starts_with(['.', '~'])
        || feature.contains([':', '\\'])
        || STDLIB.contains(&root)
    {
        return None;
    }
    match (root, parts.next(), parts.next()) {
        ("net", Some("ftp" | "http" | "https" | "imap" | "pop" | "protocol" | "smtp"), None)
        | ("io", Some("console" | "nonblock" | "wait"), _)
        | ("test", Some("unit"), _) => None,
        _ => Some(root),
    }
}

const STDLIB: &[&str] = &[
    "English",
    "abbrev",
    "base64",
    "benchmark",
    "bigdecimal",
    "bundled_gems",
    "bundler",
    "cgi",
    "continuation",
    "coverage",
    "csv",
    "date",
    "date_core",
    "debug",
    "delegate",
    "did_you_mean",
    "digest",
    "drb",
    "enc",
    "erb",
    "error_highlight",
    "etc",
    "expect",
    "fcntl",
    "fiddle",
    "fileutils",
    "find",
    "forwardable",
    "getoptlong",
    "ipaddr",
    "irb",
    "json",
    "kconv",
    "logger",
    "matrix",
    "minitest",
    "mkmf",
    "monitor",
    "mutex_m",
    "nkf",
    "objspace",
    "observer",
    "open-uri",
    "open3",
    "openssl",
    "optionparser",
    "optparse",
    "ostruct",
    "pathname",
    "power_assert",
    "pp",
    "prettyprint",
    "prime",
    "prism",
    "pstore",
    "psych",
    "pty",
    "racc",
    "rake",
    "random",
    "rbconfig",
    "rbs",
    "rdoc",
    "readline",
    "reline",
    "repl_type_completor",
    "resolv",
    "resolv-replace",
    "rexml",
    "rinda",
    "ripper",
    "rss",
    "ruby2_keywords",
    "ruby_vm",
    "rubygems",
    "securerandom",
    "set",
    "shellwords",
    "singleton",
    "socket",
    "stringio",
    "strscan",
    "syntax_suggest",
    "syslog",
    "tempfile",
    "time",
    "timeout",
    "tmpdir",
    "tsort",
    "typeprof",
    "un",
    "unicode_normalize",
    "uri",
    "weakref",
    "win32ole",
    "yaml",
    "zlib",
];
