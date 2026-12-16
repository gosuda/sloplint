//! Standard wall-clock sleeps: `Thread.sleep(forTimeInterval:)` and the C
//! `usleep` / `sleep` functions that Darwin and Glibc export.

use sloplint_core::facts::{ImportKind, Pos};
use tree_sitter::Node;

use super::{items, syntax::COMMENT_KINDS};
use crate::hooks::{
    Cx, DeclPieces, FileSetKind, child_by_field, count_named_child, first_named_child_matching,
    has_child_kind, narrow, only_named_child_matching, pos_of, slice, text, trimmed,
};

const FOUNDATION_ROOTS: &[&str] = &["Foundation", "AppKit", "UIKit"];
const C_ROOTS: &[&str] = &["Darwin", "Glibc", "Foundation"];
const SLEEP_ROOTS: &[&str] = &["Thread", "Foundation", "sleep", "usleep", "Darwin", "Glibc"];

pub(crate) fn blocking_sleep(n: Node<'_>, cx: &Cx<'_, '_>) -> Option<Pos> {
    if n.kind() != "call_expression" {
        return None;
    }
    let callee = super::calls::call_target(n)?;
    let (key, label) = sleep_api(callee, cx)?;
    let suffix = first_named_child_matching(n, &["call_suffix"])?;
    let list = only_named_child_matching(suffix, |c| !COMMENT_KINDS.contains(&c.kind()))?;
    if list.kind() != "value_arguments" || list.child(0)?.kind() != "(" {
        return None;
    }
    let argument = only_named_child_matching(list, |c| c.kind() == "value_argument")?;
    if child_by_field(argument, "name").map(|l| trimmed(cx, l)) != label
        || nonpositive_literal(child_by_field(argument, "value")?, cx)
    {
        return None;
    }
    let root = cx.root()?;
    let imports = cx.file_names(FileSetKind::SleepFunctions, || sleep_names(root, cx));
    let receiver = child_by_field(callee, "target").unwrap_or(callee);
    let explicit = child_by_field(receiver, "module").is_some();
    (imports.contains(&key) && (explicit || !shadowed(n, cx, binding_root(key)))).then(|| pos_of(n))
}

fn sleep_api<'s>(callee: Node<'_>, cx: &Cx<'_, 's>) -> Option<(&'s str, Option<&'static str>)> {
    match callee.kind() {
        "simple_identifier" => match text(cx, callee) {
            name @ ("sleep" | "usleep") => Some((name, None)),
            name => {
                let (module, function) = name.split_once("::")?;
                Some((qualified_c(module, function)?, None))
            }
        },
        "navigation_expression" => {
            let target = child_by_field(callee, "target")?;
            let member = member_name(callee, cx)?;
            if let Some(key) = qualified_c(text(cx, target), member) {
                return Some((key, None));
            }
            if member != "sleep" {
                return None;
            }
            Some((thread_root(target, cx)?, Some("forTimeInterval")))
        }
        _ => None,
    }
}

fn member_name<'s>(n: Node<'_>, cx: &Cx<'_, 's>) -> Option<&'s str> {
    let suffix = child_by_field(n, "suffix")?;
    Some(text(cx, child_by_field(suffix, "suffix")?))
}

fn thread_root(target: Node<'_>, cx: &Cx<'_, '_>) -> Option<&'static str> {
    match target.kind() {
        "simple_identifier" | "user_type" if text(cx, target) == "Thread" => Some("Thread"),
        "simple_identifier" | "user_type" if text(cx, target) == "Foundation::Thread" => {
            Some("Foundation")
        }
        "navigation_expression" if member_name(target, cx)? == "Thread" => {
            let root = child_by_field(target, "target")?;
            (matches!(root.kind(), "simple_identifier" | "user_type")
                && text(cx, root) == "Foundation")
                .then_some("Foundation")
        }
        "user_type" => {
            let mut cursor = target.walk();
            target
                .named_children(&mut cursor)
                .filter(|child| !COMMENT_KINDS.contains(&child.kind()))
                .map(|child| (child.kind(), text(cx, child)))
                .eq([
                    ("type_identifier", "Foundation"),
                    ("type_identifier", "Thread"),
                ])
                .then_some("Foundation")
        }
        _ => None,
    }
}

fn qualified_c(module: &str, function: &str) -> Option<&'static str> {
    match (module, function) {
        ("Darwin", "sleep") => Some("Darwin.sleep"),
        ("Darwin", "usleep") => Some("Darwin.usleep"),
        ("Glibc", "sleep") => Some("Glibc.sleep"),
        ("Glibc", "usleep") => Some("Glibc.usleep"),
        _ => None,
    }
}

fn binding_root(key: &str) -> &str {
    key.split_once('.').map_or(key, |(module, _)| module)
}

fn standard_selector(node: Node<'_>, module: &str, name: &str) -> bool {
    let Some(path) = first_named_child_matching(node, &["identifier"]) else {
        return false;
    };
    if count_named_child(path, |part| part.kind() == "simple_identifier") != 2 {
        return false;
    }
    match (module, name) {
        ("Foundation", "Thread") => has_child_kind(node, "class"),
        (_, "sleep" | "usleep") => C_ROOTS.contains(&module) && has_child_kind(node, "func"),
        _ => false,
    }
}

fn expose_import(names: &mut Vec<&'static str>, module: &str, selector: Option<&str>) {
    let mut expose = |name: &'static str| {
        if !names.contains(&name) {
            names.push(name);
        }
    };
    for (name, roots) in [
        ("Thread", FOUNDATION_ROOTS),
        ("sleep", C_ROOTS),
        ("usleep", C_ROOTS),
    ] {
        if !roots.contains(&module) || selector.is_some_and(|wanted| wanted != name) {
            continue;
        }
        expose(name);
        if name == "Thread" {
            expose("Foundation");
        } else if let Some(key) = qualified_c(module, name) {
            expose(key);
        }
    }
}

fn sleep_names<'s>(root: Node<'_>, cx: &Cx<'_, 's>) -> Vec<&'s str> {
    let mut names = Vec::new();
    let mut hidden = Vec::new();
    let mut cursor = root.walk();
    for node in root.named_children(&mut cursor) {
        let Some(import) = items::import(cx, node) else {
            continue;
        };
        let Some(module) = import.external_root else {
            continue;
        };
        let selector = match import.kind {
            ImportKind::Namespace if import.module == module => None,
            ImportKind::Named if standard_selector(node, module, import.name) => Some(import.name),
            ImportKind::Named => {
                if SLEEP_ROOTS.contains(&import.name) && !hidden.contains(&import.name) {
                    hidden.push(import.name);
                }
                continue;
            }
            _ => continue,
        };
        expose_import(&mut names, module, selector);
    }
    names.retain(|key| !hidden.contains(&binding_root(key)));
    names
}

fn bindings_visible_in(scope: Node<'_>, inside: Node<'_>) -> bool {
    match scope.kind() {
        "source_file"
        | "statements"
        | "class_body"
        | "enum_class_body"
        | "protocol_body"
        | "class_declaration"
        | "protocol_declaration" => true,
        "function_declaration"
        | "protocol_function_declaration"
        | "init_declaration"
        | "subscript_declaration" => matches!(inside.kind(), "function_body" | "computed_property"),
        "lambda_literal" | "computed_setter" | "willset_clause" | "didset_clause"
        | "while_statement" => inside.kind() == "statements",
        "if_statement" => {
            inside.kind() == "statements"
                && first_named_child_matching(scope, &["statements", "else"]) == Some(inside)
        }
        "switch_entry" | "catch_block" | "for_statement" => {
            matches!(inside.kind(), "statements" | "where_clause")
        }
        _ => false,
    }
}

// Only the root of a qualified name participates in lexical lookup. A local
// Thread or sleep cannot redirect Foundation.Thread.sleep or Glibc.sleep.
fn shadowed(call: Node<'_>, cx: &Cx<'_, '_>, name: &str) -> bool {
    let mut child = call;
    for scope in cx.ancestors() {
        let inside = child;
        child = scope;
        if !bindings_visible_in(scope, inside) {
            continue;
        }
        let before = narrow(inside.start_byte());
        if cx.members.decl_pieces(
            scope,
            || scope_bindings(scope, cx),
            |bindings| {
                bindings.names.iter().any(|&(start, len, visible)| {
                    visible.byte <= before && slice(cx.src, start, start + len) == name
                })
            },
        ) {
            return true;
        }
    }
    false
}

// Descend through binding syntax only, never through an initializer or a
// nested scope. Cache the earliest visibility point for each possible root.
fn scope_bindings(scope: Node<'_>, cx: &Cx<'_, '_>) -> DeclPieces {
    let mut bindings = DeclPieces {
        skipped: false,
        names: Vec::new(),
    };
    let mut cursor = scope.walk();
    if !cursor.goto_first_child() {
        return bindings;
    }
    loop {
        let node = cursor.node();
        let id = match node.kind() {
            "class_declaration"
            | "protocol_declaration"
            | "typealias_declaration"
            | "associatedtype_declaration"
            | "function_declaration"
            | "protocol_function_declaration"
            | "parameter"
            | "lambda_parameter"
            | "capture_list_item" => child_by_field(node, "name"),
            "type_parameter" => first_named_child_matching(node, &["type_identifier"]),
            "simple_identifier"
                if cursor.field_name() == Some("bound_identifier")
                    || matches!(
                        scope.kind(),
                        "computed_setter" | "willset_clause" | "didset_clause"
                    ) =>
            {
                Some(node)
            }
            "pattern"
                if node.child_count() == 1
                    && node
                        .child(0)
                        .is_some_and(|id| id.kind() == "simple_identifier") =>
            {
                node.child(0)
            }
            "property_declaration"
            | "protocol_property_declaration"
            | "guard_statement"
            | "pattern"
            | "switch_pattern"
            | "type_parameters"
            | "capture_list"
            | "lambda_function_type"
            | "lambda_function_type_parameters"
                if cursor.goto_first_child() =>
            {
                continue;
            }
            _ => None,
        };
        if let Some(id) = id {
            let local = scope.kind() == "statements"
                && matches!(node.kind(), "simple_identifier" | "pattern");
            let visible = pos_of(if local { id } else { scope });
            record_binding(&mut bindings, cx, id, visible);
        }
        while !cursor.goto_next_sibling() {
            if !cursor.goto_parent() {
                return bindings;
            }
        }
    }
}

fn record_binding(bindings: &mut DeclPieces, cx: &Cx<'_, '_>, id: Node<'_>, visible: Pos) {
    let name = text(cx, id);
    if !matches!(id.kind(), "simple_identifier" | "type_identifier") || !SLEEP_ROOTS.contains(&name)
    {
        return;
    }
    if let Some(entry) = bindings
        .names
        .iter_mut()
        .find(|entry| slice(cx.src, entry.0, entry.0 + entry.1) == name)
    {
        if visible.byte < entry.2.byte {
            entry.2 = visible;
        }
    } else {
        bindings
            .names
            .push((id.start_byte(), id.byte_range().len(), visible));
    }
}

fn nonpositive_literal(mut n: Node<'_>, cx: &Cx<'_, '_>) -> bool {
    let mut negative = false;
    loop {
        let inner = match n.kind() {
            "tuple_expression" => {
                only_named_child_matching(n, |c| !COMMENT_KINDS.contains(&c.kind()))
            }
            "prefix_expression" => {
                match child_by_field(n, "operation").map(|op| text(cx, op)) {
                    Some("-") => negative = !negative,
                    Some("+") => {}
                    _ => return false,
                }
                child_by_field(n, "target")
            }
            "integer_literal" | "hex_literal" | "bin_literal" | "oct_literal" | "real_literal" => {
                return negative || zero_literal(text(cx, n));
            }
            _ => return false,
        };
        let Some(inner) = inner else {
            return false;
        };
        n = inner;
    }
}

fn zero_literal(raw: &str) -> bool {
    let (digits, exponent) = match raw.as_bytes() {
        [b'0', b'x' | b'X', rest @ ..] => (rest, b'p'),
        [b'0', b'b' | b'B' | b'o' | b'O', rest @ ..] => (rest, b'e'),
        digits => (digits, b'e'),
    };
    digits
        .iter()
        .take_while(|&&byte| byte.to_ascii_lowercase() != exponent)
        .all(|&byte| matches!(byte, b'0' | b'_' | b'.'))
}

#[cfg(test)]
mod tests {
    use sloplint_core::lang::Lang;
    use sloplint_core::role::CodeRole;

    use crate::{CustomRules, FileInput, Parsers, analyze};

    #[test]
    fn qualified_sleep_resolves_the_module_not_a_local_thread() {
        let mut parsers = Parsers::new();
        let rules = CustomRules::compile(&[]).expect("empty rule set");
        for (prefix, expected_line) in [
            ("import Foundation\nstruct Thread {}", Some(4)),
            ("import Foundation\nstruct Foundation {}", None),
            ("import XCTest", None),
        ] {
            let source = format!(
                "{prefix}\nfunc testPause() {{\n\
                 Foundation /* module */\n  .Thread.sleep(forTimeInterval: 0.25)\n\
                 Other.Thread.sleep(forTimeInterval: 1)\n\
                 Foundation.Thread.sleep(until: deadline)\n\
                 Foundation.Thread.sleep(forTimeInterval: 0)\n\
                 Foundation.Thread.sleep(forTimeInterval: -1)\n}}"
            );
            let input = FileInput {
                lang: Lang::Swift,
                path: "Tests/ClockTests.swift",
                source: &source,
                role: CodeRole::Library,
            };
            let analysis = analyze(&mut parsers, &input, &rules);
            assert_eq!(analysis.parse_error, None, "{source}");
            let mut sleeps = analysis.facts.blocking_sleeps.iter();
            assert_eq!(sleeps.next().map(|pos| pos.line), expected_line, "{source}");
            assert_eq!(sleeps.next(), None, "{source}");
        }
    }
}
