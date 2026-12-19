//! Module-level facts for the Dafny adapter: declarations, writes,
//! imports, type definitions, wildcard match arms, and assertions.

use std::borrow::Cow;
use std::collections::HashMap;

use sloplint_core::facts::{
    AssertShape, Assertion, Barrel, Import, ImportKind, ImportScope, Pos, ScrutineeKind, TypeDef,
    WildcardArm,
};
use tree_sitter::Node;

use super::funcs::{dafny_visibility, is_bool_literal};
use super::shapes::{
    COMMENT_KINDS, last_ident, leftmost_ident, pattern_names, scrutinee_kind, strip_string_quotes,
    unwrap_expr, wildcard_pattern,
};
use crate::hooks::{
    Cx, TypeHead, child_by_field, first_named_child_matching, has_child_kind, named_children,
    only_named_child_matching, pos_of, text, trimmed,
};

pub(crate) fn decl_names_for<'s>(cx: &Cx<'_, 's>, n: Node<'_>, out: &mut Vec<(&'s str, Pos)>) {
    match n.kind() {
        "local_var_decl" => {
            if let Some(name) = child_by_field(n, "name") {
                out.push((text(cx, name), pos_of(name)));
            }
        }
        "for_statement" => {
            if let Some(id) = first_named_child_matching(n, &["identifier"]) {
                out.push((text(cx, id), pos_of(id)));
            }
        }
        "var_decl_statement" => {
            // `local_var_decl` children declare themselves — only
            // `case_pattern` children (e.g. `var (a, b)`) need the
            // statement's help, else their names would register twice.
            for child in named_children(n) {
                if child.kind() == "case_pattern" {
                    pattern_names(cx, child, out);
                }
            }
        }
        "fn_let_expression" | "let_expression" | "let_or_fail_expression" => {
            for child in named_children(n) {
                if child.kind() == "case_pattern" {
                    pattern_names(cx, child, out);
                }
            }
        }
        _ => {}
    }
}

pub(crate) fn write_roots_for<'s>(cx: &Cx<'_, 's>, n: Node<'_>, out: &mut Vec<(&'s str, Pos)>) {
    if n.kind() != "assign_statement" {
        return;
    }
    for child in named_children(n) {
        if child.kind() == "rhs" {
            break;
        }
        if let Some(root) = leftmost_ident(cx, child) {
            out.push(root);
        }
    }
}

pub(crate) fn imports_for<'s>(cx: &Cx<'_, 's>, n: Node<'_>, out: &mut Vec<Import<'s>>) {
    match n.kind() {
        "include_directive" => {
            let Some(literal) = first_named_child_matching(n, &["string_literal"]) else {
                return;
            };
            out.push(Import {
                pos: pos_of(n),
                module: Cow::Borrowed(strip_string_quotes(trimmed(cx, literal))),
                name: "",
                alias: None,
                kind: ImportKind::SideEffect,
                scope: ImportScope::Module,
                in_test: false,
                is_reexport: false,
                external_root: None,
            });
        }
        "module_import" => out.extend(module_import(cx, n)),
        _ => {}
    }
}

fn module_import<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> Option<Import<'s>> {
    let path = first_named_child_matching(n, &["qualified_name"])?;
    let original = last_ident(cx, path)?;
    let local = child_by_field(n, "name").map(|name| text(cx, name));
    let (name, alias) = if has_child_kind(n, "=") {
        (original, local)
    } else {
        (local.unwrap_or(original), None)
    };
    let kind = if has_child_kind(n, "opened") {
        ImportKind::Wildcard
    } else if alias.is_some() {
        ImportKind::Named
    } else {
        ImportKind::Namespace
    };
    Some(Import {
        pos: pos_of(n),
        module: Cow::Borrowed(text(cx, path)),
        name,
        alias,
        kind,
        scope: ImportScope::Module,
        in_test: false,
        is_reexport: false,
        external_root: None,
    })
}

pub(super) fn barrel(cx: &Cx<'_, '_>, root: Node<'_>) -> Option<Barrel> {
    let (dir, file) = cx.path.rsplit_once('/').unwrap_or(("", cx.path));
    let module = only_named_child_matching(root, |n| {
        n.kind() != "include_directive" && !COMMENT_KINDS.contains(&n.kind())
    })?;
    if module.kind() != "module_definition"
        || text(cx, child_by_field(module, "name")?) != file.strip_suffix(".dfy")?
        || has_child_kind(module, "refines_clause")
        || has_child_kind(module, "replaces_clause")
    {
        return None;
    }
    let mut includes = HashMap::new();
    let mut cursor = root.walk();
    for include in root
        .named_children(&mut cursor)
        .filter(|n| n.kind() == "include_directive")
    {
        let literal = first_named_child_matching(include, &["string_literal"])?;
        let path = strip_string_quotes(text(cx, literal));
        let stem = path.rsplit('/').next()?.strip_suffix(".dfy")?;
        if path.starts_with('/') || path.contains('\\') || includes.insert(stem, path).is_some() {
            return None;
        }
    }
    if includes.is_empty() {
        return None;
    }
    let body = first_named_child_matching(module, &["module_body"])?;
    let mut imports = HashMap::new();
    let mut exports = Vec::new();
    for item in body.named_children(&mut cursor) {
        match item.kind() {
            "module_import" if !has_child_kind(item, ":") && !has_child_kind(item, "`") => {
                let import = module_import(cx, item)?;
                if import.name == import.module.as_ref() {
                    imports.insert(import.alias.unwrap_or(import.name), import.name);
                }
            }
            "module_export"
                if has_child_kind(item, "provides")
                    && !has_child_kind(item, "extends")
                    && !has_child_kind(item, "reveals")
                    && child_by_field(item, "name").is_none() =>
            {
                let mut ids = item.walk();
                exports.extend(
                    item.named_children(&mut ids)
                        .filter(|n| n.kind() == "export_id")
                        .map(|id| text(cx, id)),
                );
            }
            kind if COMMENT_KINDS.contains(&kind) => {}
            _ => return None,
        }
    }
    let mut targets = Vec::new();
    for alias in exports {
        let path = includes.get(imports.get(alias)?)?;
        let mut parts: Vec<_> = dir.split('/').filter(|s| !s.is_empty()).collect();
        for segment in path.split('/') {
            match segment {
                "" | "." => {}
                ".." => {
                    parts.pop()?;
                }
                _ => parts.push(segment),
            }
        }
        targets.push(vec![parts.join("/")]);
    }
    (!targets.is_empty()).then_some(Barrel { targets })
}

pub(crate) fn typedef_for<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> Option<TypeHead<'s>> {
    if !matches!(
        n.kind(),
        "class_decl" | "trait_decl" | "datatype_decl" | "newtype_decl" | "synonym_type_decl"
    ) {
        return None;
    }
    let name_node = child_by_field(n, "name")?;
    let name = trimmed(cx, name_node);
    Some(TypeHead {
        def: Some(TypeDef {
            name,
            pos: pos_of(name_node),
            visibility: dafny_visibility(cx, n, name),
            abstraction: n.kind() == "trait_decl",
        }),
        impls: Vec::new(),
        container: None,
    })
}

pub(crate) fn match_arm_for(cx: &Cx<'_, '_>, n: Node<'_>) -> Option<WildcardArm> {
    let pattern = named_children(n)
        .into_iter()
        .find(|child| child.kind() != "attribute")?;
    if !wildcard_pattern(cx, pattern) {
        return None;
    }
    let mut variant_count = 0u32;
    let mut scrutinee = None;
    let mut found = false;
    for ancestor in cx.ancestors() {
        if !matches!(
            ancestor.kind(),
            "match_statement" | "match_expression" | "fn_match_expression"
        ) {
            continue;
        }
        found = true;
        let mut cursor = ancestor.walk();
        for child in ancestor.children(&mut cursor) {
            if !child.is_named() {
                continue;
            }
            if child.kind() == "case_stmt_clause"
                || child.kind() == "case_expr_clause"
                || child.kind() == "fn_case_expr_clause"
            {
                variant_count += 1;
            } else if scrutinee.is_none() {
                scrutinee = Some(child);
            }
        }
        break;
    }
    if !found {
        return None;
    }
    Some(WildcardArm {
        pos: pos_of(n),
        enum_like: variant_count >= 2,
        scrutinee: scrutinee
            .map(|node| scrutinee_kind(cx, node))
            .unwrap_or(ScrutineeKind::Other),
        variant_count,
        has_nullable_ctor: false,
    })
}

pub(crate) fn assertion_for(cx: &Cx<'_, '_>, n: Node<'_>) -> Option<Assertion> {
    if matches!(
        n.kind(),
        "assert_statement" | "fn_assert_expression" | "assert_expression"
    ) {
        // Dafny `assert` takes no message by design; flagging it would
        // demand syntax the language has no form for.
        return Some(Assertion {
            pos: pos_of(n),
            has_message: false,
            comparison: false,
            shape: AssertShape::Other,
            in_typecheck: false,
            value_is_bool_literal: false,
        });
    }
    if !matches!(
        n.kind(),
        "expect_statement" | "fn_expect_expression" | "expect_expression"
    ) {
        return None;
    }
    // The message is the expression after `,`; anything after `;` is the
    // `fn_expect` continuation and does not count as a message.
    let mut tested = None;
    let mut message = false;
    let mut seen_comma = false;
    let mut cursor = n.walk();
    for child in n.children(&mut cursor) {
        if !child.is_named() {
            let token = text(cx, child);
            if token == "," {
                seen_comma = true;
            } else if token == ";" {
                break;
            }
            continue;
        }
        if child.kind() == "attribute" {
            continue;
        }
        if tested.is_none() {
            tested = Some(child);
        } else if seen_comma {
            message = true;
        }
    }
    let tested = tested?;
    let unwrapped = unwrap_expr(tested);
    let shape = match unwrapped.kind() {
        "identifier" | "name_segment" => AssertShape::BareName,
        "relational_expression" => {
            let mut cursor = unwrapped.walk();
            let top_eq = unwrapped.children(&mut cursor).any(|child| {
                !child.is_named() && matches!(text(cx, child), "==" | "!=" | "==#" | "!=#")
            });
            if top_eq {
                AssertShape::TopEqNe
            } else {
                AssertShape::Other
            }
        }
        _ => AssertShape::Other,
    };
    Some(Assertion {
        pos: pos_of(n),
        has_message: message,
        comparison: shape == AssertShape::TopEqNe,
        shape,
        in_typecheck: false,
        value_is_bool_literal: is_bool_literal(unwrapped),
    })
}
