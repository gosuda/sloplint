//! Lean declaration, import, structure-literal, type, and match-arm heads.

use std::borrow::Cow;

use sloplint_core::facts::{
    AssertShape, Assertion, CallKind, FieldCopy, Handler, Import, ImportKind, ImportScope, Pos,
    ScrutineeKind, Stmt, WildcardArm,
};
use tree_sitter::Node;

use super::funcs::BINDER_KINDS;
use super::normalize;
use super::{FUNCTION_KINDS, LEAN_STDLIB, classes, field_term, lean_visibility, scope};
use crate::hooks::{
    Cx, TypeHead, child_by_field, has_child_kind, named_children, narrow, pos_of, text, trimmed,
};

fn collect_pattern_names<'s>(cx: &Cx<'_, 's>, node: Node<'_>, out: &mut Vec<(&'s str, Pos)>) {
    if node.kind() == "identifier" {
        if !normalize::synthetic_name(cx, node) {
            out.push((text(cx, node), pos_of(node)));
        }
        return;
    }
    if BINDER_KINDS.contains(&node.kind()) {
        let mut cursor = node.walk();
        for name in node.children_by_field_name("name", &mut cursor) {
            collect_pattern_names(cx, name, out);
        }
        return;
    }
    let mut cursor = node.walk();
    for child in node.named_children(&mut cursor) {
        collect_pattern_names(cx, child, out);
    }
}

pub(crate) fn decl_names_head<'s>(cx: &Cx<'_, 's>, n: Node<'_>, out: &mut Vec<(&'s str, Pos)>) {
    if !matches!(n.kind(), "let" | "have") {
        return;
    }
    if let Some(name) = child_by_field(n, "name") {
        if normalize::synthetic_name(cx, name) {
            if let Some(binding) = normalize::anonymous_binding(cx, n) {
                out.push((binding, pos_of(name)));
            }
        } else {
            collect_pattern_names(cx, name, out);
        }
    }
    if normalize::is_obtain(cx, n) {
        let mut cursor = n.walk();
        for binders in n
            .named_children(&mut cursor)
            .filter(|child| child.kind() == "binders")
        {
            collect_pattern_names(cx, binders, out);
        }
    }
}

pub(crate) fn write_roots_head<'s>(cx: &Cx<'_, 's>, n: Node<'_>, out: &mut Vec<(&'s str, Pos)>) {
    if n.kind() != "block_assign" {
        return;
    }
    if let Some(name) = child_by_field(n, "name")
        && name.kind() == "identifier"
    {
        out.push((text(cx, name), pos_of(name)));
    }
}

fn lean_external_root(callee: &str) -> Option<&str> {
    let root = callee.split('.').next().unwrap_or("");
    (!root.is_empty() && !LEAN_STDLIB.contains(&root)).then_some(root)
}

pub(crate) fn imports_head<'s>(cx: &Cx<'_, 's>, n: Node<'_>, out: &mut Vec<Import<'s>>) {
    match n.kind() {
        "import" => {
            let Some(name) = field_term(n, "name") else {
                return;
            };
            let raw = trimmed(cx, name);
            out.push(Import {
                pos: pos_of(n),
                module: Cow::Owned(raw.replace('.', "/")),
                name: raw.rsplit('.').next().unwrap_or(""),
                alias: None,
                kind: ImportKind::Namespace,
                scope: ImportScope::Module,
                in_test: false,
                is_reexport: false,
                external_root: lean_external_root(raw),
            });
        }
        "open" | "export" => {
            let mut cursor = n.walk();
            if let Some(field) = ["only", "renaming"]
                .into_iter()
                .find(|field| child_by_field(n, field).is_some())
            {
                let Some(ns) = child_by_field(n, "namespace") else {
                    return;
                };
                let module = trimmed(cx, ns);
                for item in n.children_by_field_name(field, &mut cursor) {
                    let Some((name, alias)) = opened_symbol(item) else {
                        continue;
                    };
                    out.push(Import {
                        pos: pos_of(alias.unwrap_or(name)),
                        module: Cow::Borrowed(module),
                        name: trimmed(cx, name),
                        alias: alias.map(|node| trimmed(cx, node)),
                        kind: ImportKind::Named,
                        scope: ImportScope::Module,
                        in_test: false,
                        is_reexport: n.kind() == "export",
                        external_root: None,
                    });
                }
                return;
            }
            let (field, kind) = if child_by_field(n, "scoped").is_some() {
                ("scoped", ImportKind::SideEffect)
            } else {
                ("namespace", ImportKind::Wildcard)
            };
            for (index, ns) in n.children_by_field_name(field, &mut cursor).enumerate() {
                let raw = trimmed(cx, ns);
                if kind == ImportKind::Wildcard && index == 1 && raw == "hiding" {
                    break;
                }
                out.push(Import {
                    pos: pos_of(ns),
                    module: Cow::Borrowed(raw),
                    name: "",
                    alias: None,
                    kind,
                    scope: ImportScope::Module,
                    in_test: false,
                    is_reexport: false,
                    external_root: None,
                });
            }
        }
        _ => {}
    }
}

fn opened_symbol(item: Node<'_>) -> Option<(Node<'_>, Option<Node<'_>>)> {
    if item.kind() == "identifier" {
        return Some((item, None));
    }
    let mut cursor = item.walk();
    let mut identifiers = item
        .named_children(&mut cursor)
        .filter(|node| node.kind() == "identifier");
    Some((identifiers.next()?, Some(identifiers.next()?)))
}

pub(super) fn components(mut path: &str) -> impl Iterator<Item = &str> {
    std::iter::from_fn(move || {
        if path.is_empty() {
            return None;
        }
        let end = if path.starts_with('«') {
            path.find('»')? + '»'.len_utf8()
        } else {
            path.find('.').unwrap_or(path.len())
        };
        let (head, rest) = path.split_at(end);
        path = rest.strip_prefix('.').unwrap_or(rest);
        Some(scope::component(head))
    })
}

fn same_receiver(left: &str, right: &str) -> bool {
    left == right || components(left).eq(components(right))
}

fn copied_from<'s>(cx: &Cx<'_, 's>, field: Node<'_>) -> Option<&'s str> {
    let value = child_by_field(field, "value").filter(|value| value.kind() == "identifier")?;
    if has_child_kind(field, "binders") {
        return None;
    }
    let name = scope::component(text(cx, child_by_field(field, "name")?));
    let path = text(cx, value);
    let split = if path.ends_with('»') {
        path.rfind(".«")?
    } else {
        path.rfind('.')?
    };
    (scope::component(&path[split + 1..]) == name).then_some(&path[..split])
}

/// `{ name := user.name, … }`: the source counts only when every field
/// copies from the same locally bound value. `{ src with … }` updates and
/// element-style set literals have none.
pub(crate) fn struct_lit<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> Option<FieldCopy<'s>> {
    if n.kind() != "struct_lit" {
        return None;
    }
    let mut fields = 0u32;
    let mut source: Option<&'s str> = None;
    let mut poisoned = child_by_field(n, "source").is_some();
    for field in named_children(n) {
        if field.kind() != "struct_field" {
            continue;
        }
        fields += 1;
        match (source, copied_from(cx, field)) {
            (None, Some(from)) => source = Some(from),
            (Some(seen), Some(from)) if same_receiver(seen, from) => {}
            _ => poisoned = true,
        }
    }
    if fields == 0 {
        return None;
    }
    Some(FieldCopy {
        pos: pos_of(n),
        fields,
        source: source.filter(|&from| {
            !poisoned
                && components(from)
                    .next()
                    .is_some_and(|name| scope::is_local(cx, name))
        }),
    })
}

pub(crate) fn typedef_head<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> Option<TypeHead<'s>> {
    if !matches!(n.kind(), "inductive" | "structure") {
        return None;
    }
    let name_node = child_by_field(n, "name")?;
    Some(TypeHead {
        def: Some(classes::type_def(cx, n, name_node, lean_visibility(cx, n))),
        impls: Vec::new(),
        container: None,
    })
}

fn pattern_binds_none_some<'s>(cx: &Cx<'_, 's>, pattern: Node<'_>) -> bool {
    let mut stack = vec![pattern];
    while let Some(node) = stack.pop() {
        if node.kind() == "identifier" {
            let name = text(cx, node);
            if name == "none" || name == "some" {
                return true;
            }
        }
        stack.extend(named_children(node));
    }
    false
}

pub(crate) fn match_arm_head(n: Node<'_>, cx: &Cx<'_, '_>) -> Option<WildcardArm> {
    if n.kind() != "match_alt" {
        return None;
    }
    let pattern = child_by_field(n, "pattern")?;
    if pattern.kind() != "hole" {
        return None;
    }
    let parent = cx.parent()?;
    let mut variants = 0;
    let mut nullable = false;
    for sibling in named_children(parent) {
        if sibling.kind() != "match_alt" || sibling.id() == n.id() {
            continue;
        }
        if let Some(pat) = child_by_field(sibling, "pattern") {
            variants += 1;
            nullable = nullable || pattern_binds_none_some(cx, pat);
        }
    }
    variants += 1;
    let scrutinee = if parent.kind() == "match" {
        match child_by_field(parent, "scrutinee").map(|s| s.kind()) {
            Some("identifier") => ScrutineeKind::Ident,
            Some("proj" | "dot_ident" | "field") => ScrutineeKind::Field,
            _ => ScrutineeKind::Other,
        }
    } else if FUNCTION_KINDS.contains(&parent.kind()) {
        // Equation-compiler fallback arms match on the function arguments.
        ScrutineeKind::Ident
    } else {
        // Tactic `induction ... with` arms: the target above decides.
        ScrutineeKind::Other
    };
    Some(WildcardArm {
        pos: pos_of(n),
        enum_like: variants >= 2,
        scrutinee,
        variant_count: narrow(variants),
        has_nullable_ctor: nullable,
    })
}

pub(crate) fn handler<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> Option<Handler<'s>> {
    if n.kind() != "do_try" {
        return None;
    }
    let binding = child_by_field(n, "name").map_or("_", |b| trimmed(cx, b));
    let mut cursor = n.walk();
    let body = n.children_by_field_name("body", &mut cursor).last()?;
    let has_else = n
        .children_by_field_name("pattern", &mut cursor)
        .any(|pattern| pattern.kind() == "hole");
    Some(Handler {
        pos: pos_of(n),
        stmts: body_stmts(cx, body, binding),
        has_else,
        try_imports_only: false,
        in_cleanup: false,
    })
}

fn body_stmts<'s>(cx: &Cx<'_, 's>, body: Node<'_>, binding: &str) -> Vec<Stmt<'s>> {
    if body.kind() == "do_block" {
        let mut cursor = body.walk();
        return body
            .children_by_field_name("stmt", &mut cursor)
            .flat_map(|stmt| body_stmts(cx, stmt, binding))
            .collect();
    }
    let term = if body.kind() == "block_assign" {
        child_by_field(body, "value")
    } else {
        Some(body)
    };
    term.map_or_else(Vec::new, |term| vec![stmt(cx, term, binding)])
}

fn stmt<'s>(cx: &Cx<'_, 's>, term: Node<'_>, binding: &str) -> Stmt<'s> {
    let mut head = term;
    while head.kind() == "app" {
        let (Some(fun), Some(arg)) = (child_by_field(head, "fn"), child_by_field(head, "arg"))
        else {
            return Stmt::Other;
        };
        let thrown = arg.kind() == "identifier" && text(cx, arg) == binding;
        head = fun;
        if thrown && head.kind() == "identifier" && text(cx, head) == "throw" {
            return Stmt::Rethrow;
        }
    }
    if head.kind() == "identifier" {
        Stmt::Call {
            callee: text(cx, head),
            kind: CallKind::Plain,
        }
    } else {
        Stmt::Other
    }
}

/// `#guard e` takes one condition and no failure message.
pub(crate) fn assertion(cx: &Cx<'_, '_>, n: Node<'_>) -> Option<Assertion> {
    if n.kind() != "hash_cmd" || trimmed(cx, child_by_field(n, "command")?) != "#guard" {
        return None;
    }
    let mut cursor = n.walk();
    let condition = n.children_by_field_name("arg", &mut cursor).next()?;
    let text = trimmed(cx, condition);
    let comparison = text.contains(" = ") || text.contains(" == ");
    Some(Assertion {
        pos: pos_of(n),
        has_message: false,
        comparison,
        shape: if comparison {
            AssertShape::TopEqNe
        } else {
            AssertShape::BareName
        },
        in_typecheck: false,
        value_is_bool_literal: false,
    })
}
