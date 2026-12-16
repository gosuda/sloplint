//! ObjC imports, type definitions, handlers, and ambient facts.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

use sloplint_core::facts::{
    AmbientKind, CallKind, ImplRef, Import, ImportKind, ImportScope, Pos, Stmt, TypeDef, Visibility,
};
use tree_sitter::Node;

use crate::hooks::{
    Cx, FileSetKind, TypeHead, child_by_field, find_named_child, first_named_child,
    first_named_child_matching, named_children, pos_of, text,
};
use crate::lang::c_family::{self, C_DECLARATORS, flat, in_function, inner, word};

use super::calls::first_selector;

pub(crate) fn push_include<'s>(cx: &Cx<'_, 's>, n: Node<'_>, out: &mut Vec<Import<'s>>) {
    let Some(path) = child_by_field(n, "path") else {
        return;
    };
    out.push(side_effect(n, c_family::include_module(cx, path), None));
}
pub(crate) fn push_module<'s>(cx: &Cx<'_, 's>, n: Node<'_>, out: &mut Vec<Import<'s>>) {
    let mut cursor = n.walk();
    let mut parts = n
        .children_by_field_name("path", &mut cursor)
        .filter(|part| part.kind() == "identifier");
    let Some(first) = parts.next() else {
        return;
    };
    let root = text(cx, first);
    let mut module = Cow::Borrowed(root);
    for part in parts {
        let path = module.to_mut();
        path.push('.');
        path.push_str(text(cx, part));
    }
    out.push(side_effect(n, module, Some(root)));
}

fn side_effect<'s>(
    n: Node<'_>,
    module: Cow<'s, str>,
    external_root: Option<&'s str>,
) -> Import<'s> {
    Import {
        pos: pos_of(n),
        module,
        name: "",
        alias: None,
        kind: ImportKind::SideEffect,
        scope: ImportScope::Module,
        in_test: false,
        is_reexport: false,
        external_root,
    }
}

pub(crate) fn tag_typedef<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> Option<TypeHead<'s>> {
    child_by_field(n, "body")?;
    let name_node = child_by_field(n, "name")?;
    Some(TypeHead {
        def: Some(TypeDef {
            name: text(cx, name_node),
            pos: pos_of(name_node),
            visibility: if !in_function(cx) {
                Visibility::Exported
            } else {
                Visibility::Private
            },
            abstraction: false,
        }),
        impls: Vec::new(),
        container: None,
    })
}
pub(crate) fn alias_typedef<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> Option<TypeHead<'s>> {
    let mut current = child_by_field(n, "declarator")?;
    loop {
        if current.kind() == "type_identifier" || current.kind() == "identifier" {
            return Some(TypeHead {
                def: Some(TypeDef {
                    name: text(cx, current),
                    pos: pos_of(current),
                    visibility: if !in_function(cx) {
                        Visibility::Exported
                    } else {
                        Visibility::Private
                    },
                    abstraction: false,
                }),
                impls: Vec::new(),
                container: None,
            });
        }
        {
            let next = inner(current)?;
            current = next
        }
    }
}
pub(crate) fn class_typedef<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> Option<TypeHead<'s>> {
    if child_by_field(n, "category").is_some() {
        return None;
    }
    let superclass = child_by_field(n, "superclass");
    let name_node = find_named_child(n, |c| c.kind() == "identifier" && Some(c) != superclass)?;
    let adoptions = interface_adoptions(cx, n);
    let impls = if adoptions.category || adoptions.poisoned {
        Vec::new()
    } else {
        adoptions
            .entries
            .into_iter()
            .filter(|entry| is_eligible_protocol(cx, entry.0))
            .map(|(name, pos)| ImplRef {
                name,
                pos,
                is_generic: false,
                child_is_abstract: false,
            })
            .collect()
    };
    Some(TypeHead {
        def: Some(TypeDef {
            name: text(cx, name_node),
            pos: pos_of(name_node),
            visibility: Visibility::Exported,
            abstraction: false,
        }),
        impls,
        container: None,
    })
}
pub(crate) fn protocol_typedef<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> Option<TypeHead<'s>> {
    let name_node = first_named_child_matching(n, &["identifier"])?;
    let name = text(cx, name_node);
    Some(TypeHead {
        def: Some(TypeDef {
            name,
            pos: pos_of(name_node),
            visibility: if is_eligible_protocol(cx, name) {
                Visibility::Private
            } else {
                Visibility::Exported
            },
            abstraction: true,
        }),
        impls: Vec::new(),
        container: None,
    })
}

#[derive(Default)]
struct ProtocolFacts<'s> {
    definitions: usize,
    adopters: usize,
    sole_adopter: Option<&'s str>,
    poisoned: bool,
}

struct InterfaceAdoptions<'s> {
    category: bool,
    entries: Vec<(&'s str, Pos)>,
    poisoned: bool,
}

fn interface_adoptions<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> InterfaceAdoptions<'s> {
    let superclass = child_by_field(n, "superclass");
    let category = child_by_field(n, "category");
    let mut cursor = n.walk();
    let last_close_paren = n
        .children(&mut cursor)
        .filter(|child| child.kind() == ")")
        .last();
    let is_category = category.is_some() || (superclass.is_none() && last_close_paren.is_some());
    let anchor = superclass
        .map(|node| node.end_byte())
        .or_else(|| category.map(|node| node.end_byte()))
        .or_else(|| last_close_paren.map(|node| node.end_byte()));
    let Some(anchor) = anchor else {
        return InterfaceAdoptions {
            category: is_category,
            entries: Vec::new(),
            poisoned: false,
        };
    };
    let generic_before_anchor = named_children(n).into_iter().any(|child| {
        matches!(
            child.kind(),
            "parameterized_arguments" | "generic_arguments"
        ) && child.start_byte() < anchor
    });
    let mut entries = Vec::new();
    let mut complex = false;
    let mut glued_type_arguments = false;
    let mut post_anchor_lists = 0usize;
    for child in named_children(n) {
        if !matches!(
            child.kind(),
            "parameterized_arguments" | "protocol_reference_list"
        ) {
            continue;
        }
        if child.start_byte() <= anchor {
            if child.start_byte() == anchor && superclass.is_some() {
                glued_type_arguments = true;
            }
            continue;
        }
        post_anchor_lists += 1;
        for entry in named_children(child) {
            match entry.kind() {
                "identifier" | "type_identifier" => entries.push((text(cx, entry), pos_of(entry))),
                "type_name" => {
                    let mut names = named_children(entry)
                        .into_iter()
                        .filter(|inner| matches!(inner.kind(), "identifier" | "type_identifier"));
                    match (names.next(), names.next()) {
                        (Some(only), None) => entries.push((text(cx, only), pos_of(only))),
                        _ => complex = true,
                    }
                }
                _ => complex = true,
            }
        }
    }
    let poisoned = complex
        || post_anchor_lists > 1
        || generic_before_anchor
        || (glued_type_arguments && !entries.is_empty());
    InterfaceAdoptions {
        category: is_category,
        entries,
        poisoned,
    }
}

fn eligible_protocols<'a, 's>(cx: &'a Cx<'_, 's>) -> &'a [&'s str] {
    if !(cx.path.ends_with(".m") || cx.path.ends_with(".mm")) {
        return &[];
    }
    let Some(root) = cx.root() else {
        return &[];
    };
    cx.file_names(FileSetKind::Protocol, || {
        let mut protocols: HashMap<&'s str, ProtocolFacts<'s>> = HashMap::new();
        let mut implementations: HashMap<&'s str, usize> = HashMap::new();
        let mut conditional_implementations: HashSet<&'s str> = HashSet::new();
        let mut pending: Vec<(Node<'_>, bool)> = named_children(root)
            .into_iter()
            .map(|n| (n, false))
            .collect();
        while let Some((node, conditional)) = pending.pop() {
            match node.kind() {
                "protocol_forward_declaration" => {
                    for name_node in named_children(node)
                        .into_iter()
                        .filter(|c| c.kind() == "identifier")
                    {
                        protocols.entry(text(cx, name_node)).or_default().poisoned = true;
                    }
                }
                "protocol_declaration" => {
                    record_protocol_definition(cx, &mut protocols, node, conditional);
                }
                "class_interface" => {
                    record_interface_adoption(cx, &mut protocols, node, conditional);
                }
                "class_implementation" => {
                    if child_by_field(node, "category").is_none()
                        && let Some(name_node) = first_named_child_matching(node, &["identifier"])
                    {
                        let class = text(cx, name_node);
                        if conditional {
                            conditional_implementations.insert(class);
                        } else {
                            *implementations.entry(class).or_insert(0) += 1;
                        }
                    }
                }
                "guarded_linkage" => {
                    pending.extend(
                        named_children(node)
                            .into_iter()
                            .map(|child| (child, conditional)),
                    );
                }
                "preproc_if" | "preproc_ifdef" | "preproc_ifndef" | "preproc_elif"
                | "preproc_elifdef" | "preproc_else" => {
                    pending.extend(named_children(node).into_iter().map(|child| (child, true)));
                }
                _ => {}
            }
        }
        let mut eligible: Vec<&'s str> = protocols
            .into_iter()
            .filter(|(name, info)| {
                !info.poisoned
                    && info.definitions == 1
                    && info.adopters == 1
                    && info.sole_adopter.is_some_and(|adopter| {
                        adopter != *name
                            && implementations.get(adopter).copied() == Some(1)
                            && !conditional_implementations.contains(adopter)
                    })
            })
            .map(|(name, _)| name)
            .collect();
        eligible.sort_unstable();
        eligible
    })
}

fn is_eligible_protocol(cx: &Cx<'_, '_>, name: &str) -> bool {
    eligible_protocols(cx).binary_search(&name).is_ok()
}

fn record_protocol_definition<'s>(
    cx: &Cx<'_, 's>,
    protocols: &mut HashMap<&'s str, ProtocolFacts<'s>>,
    node: Node<'_>,
    conditional: bool,
) {
    let Some(name_node) = first_named_child_matching(node, &["identifier"]) else {
        return;
    };
    let name = text(cx, name_node);
    {
        let info = protocols.entry(name).or_default();
        if conditional {
            info.poisoned = true;
        } else {
            info.definitions += 1;
        }
    }
    for child in named_children(node) {
        match child.kind() {
            "protocol_reference_list" => {
                protocols.entry(name).or_default().poisoned = true;
                for reference in named_children(child)
                    .into_iter()
                    .filter(|r| r.kind() == "identifier")
                {
                    protocols.entry(text(cx, reference)).or_default().poisoned = true;
                }
            }
            "parameterized_arguments" | "generic_arguments" => {
                protocols.entry(name).or_default().poisoned = true;
            }
            _ => {}
        }
    }
}

fn record_interface_adoption<'s>(
    cx: &Cx<'_, 's>,
    protocols: &mut HashMap<&'s str, ProtocolFacts<'s>>,
    node: Node<'_>,
    conditional: bool,
) {
    let adoptions = interface_adoptions(cx, node);
    if conditional || adoptions.category || adoptions.poisoned {
        for (protocol, _) in adoptions.entries {
            protocols.entry(protocol).or_default().poisoned = true;
        }
        return;
    }
    let superclass = child_by_field(node, "superclass");
    let adopter = find_named_child(node, |c| c.kind() == "identifier" && Some(c) != superclass)
        .map(|c| text(cx, c));
    for (protocol, _) in adoptions.entries {
        let info = protocols.entry(protocol).or_default();
        match adopter {
            Some(adopter) if adopter != protocol => {
                info.adopters += 1;
                info.sole_adopter = Some(adopter);
            }
            _ => info.poisoned = true,
        }
    }
}

pub(crate) fn catch_binding<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> Option<&'s str> {
    let type_name = first_named_child_matching(n, &["type_name"])?;
    let mut cursor = type_name.walk();
    let mut saw_type_specifier = false;
    let mut name_after_specifier = None;
    for child in type_name.named_children(&mut cursor) {
        match child.kind() {
            "identifier" => return Some(text(cx, child)),
            "pointer_declarator" => return first_ident(cx, child),
            "typedefed_specifier" => saw_type_specifier = true,
            "type_identifier" if saw_type_specifier => name_after_specifier = Some(text(cx, child)),
            _ => {}
        }
    }
    name_after_specifier
}
fn first_ident<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> Option<&'s str> {
    let mut stack = named_children(n);
    while let Some(next) = stack.pop() {
        if next.kind() == "identifier" {
            return Some(text(cx, next));
        }
        stack.extend(named_children(next));
    }
    None
}
pub(crate) fn catch_stmt<'s>(cx: &Cx<'_, 's>, stmt: Node<'_>, bound: Option<&'s str>) -> Stmt<'s> {
    if stmt.kind() == "expression_statement" {
        let expr = child_by_field(stmt, "expression").or_else(|| first_named_child(stmt));
        if expr.is_some_and(|e| e.kind() == "call_expression") {
            return call_stmt(cx, expr);
        }
        if expr.is_some_and(|e| e.kind() == "message_expression") {
            let callee = expr.and_then(|e| first_selector(cx, e)).unwrap_or("");
            return Stmt::Call {
                callee,
                kind: CallKind::Plain,
            };
        }
        return Stmt::Other;
    }
    if stmt.kind() == "message_expression" {
        return Stmt::Call {
            callee: first_selector(cx, stmt).unwrap_or(""),
            kind: CallKind::Plain,
        };
    }
    if stmt.kind() == "throw_statement" {
        let mut node = stmt;
        loop {
            let mut cursor = node.walk();
            let mut operands = node
                .named_children(&mut cursor)
                .filter(|child| child.kind() != "comment");
            let operand = match (operands.next(), operands.next()) {
                (None, _) if node == stmt => return Stmt::Rethrow,
                (Some(expr), None) => expr,
                _ => return Stmt::Other,
            };
            match operand.kind() {
                "parenthesized_expression" => node = operand,
                "identifier" if Some(text(cx, operand)) == bound => return Stmt::Rethrow,
                _ => return Stmt::Other,
            }
        }
    }
    Stmt::Other
}
fn call_stmt<'s>(cx: &Cx<'_, 's>, expr: Option<Node<'_>>) -> Stmt<'s> {
    let callee = expr
        .and_then(|e| child_by_field(e, "function"))
        .map(|f| text(cx, f))
        .unwrap_or("");
    Stmt::Call {
        callee,
        kind: CallKind::Plain,
    }
}
pub(super) fn mutable_names<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> Vec<(&'s str, Pos)> {
    if word(cx, n, &["type_qualifier"], &["const"])
        || word(cx, n, &["storage_class_specifier"], &["extern"])
    {
        return Vec::new();
    }
    c_family::decl_info(cx, n, C_DECLARATORS.wrap).0
}

pub(super) fn file_globals<'a, 's>(cx: &'a Cx<'_, 's>) -> &'a [&'s str] {
    let Some(root) = cx.root() else {
        return &[];
    };
    cx.file_names(FileSetKind::Scope, || {
        let mut names = Vec::new();
        let mut pending = named_children(root);
        while let Some(node) = pending.pop() {
            match node.kind() {
                "declaration" => {
                    names.extend(mutable_names(cx, node).into_iter().map(|(name, _)| name));
                }
                "class_implementation"
                | "implementation_definition"
                | "class_interface"
                | "protocol_declaration"
                | "qualified_protocol_interface_declaration"
                | "guarded_linkage"
                | "preproc_if"
                | "preproc_ifdef"
                | "preproc_elif"
                | "preproc_elifdef"
                | "preproc_else" => pending.extend(named_children(node)),
                _ => {}
            }
        }
        names.sort_unstable();
        names.dedup();
        names
    })
}

pub(crate) fn global_ambient<'s>(
    cx: &Cx<'_, 's>,
    n: Node<'_>,
    out: &mut Vec<(AmbientKind, &'s str, Pos)>,
) {
    for (name, pos) in mutable_names(cx, n) {
        out.push((AmbientKind::GlobalMutable, name, pos));
    }
}
pub(crate) fn dot_env<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> Option<(&'s str, Pos)> {
    let field = child_by_field(n, "field")?;
    if text(cx, field) != "environment" {
        return None;
    }
    let arg = child_by_field(n, "argument")?;
    let raw = flat(text(cx, arg));
    (raw == "NSProcessInfo.processInfo").then_some((text(cx, n), pos_of(n)))
}
pub(crate) fn msg_env<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> Option<(&'s str, Pos)> {
    let mut cursor = n.walk();
    let mut methods = n.children_by_field_name("method", &mut cursor);
    let only = methods.next()?;
    if methods.next().is_some() {
        return None;
    }
    if only.kind() != "identifier" || text(cx, only) != "environment" {
        return None;
    }
    let receiver = child_by_field(n, "receiver")?;
    let raw = flat(text(cx, receiver));
    (raw == "[NSProcessInfoprocessInfo]").then_some((text(cx, n), pos_of(n)))
}
