use std::borrow::Cow;
use std::collections::HashMap;
use std::collections::hash_map::Entry;

use sloplint_core::facts::{Function, FunctionReference, FunctionSymbols, Pos, ResolvedFunctions};
use tree_sitter::Node;

use super::calls::is_call_kind;
use crate::hooks::{
    Callable, Cx, any_named_child, child_by_field, find_named_child, first_named_child_matching,
    narrow, pos_of, slice, text,
};

pub(super) fn is_callable(node: Node<'_>) -> bool {
    if !is_call_kind(node.kind()) || node.has_error() {
        return false;
    }
    let Some(args) = child_by_field(node, "arguments") else {
        return false;
    };
    let mut cursor = args.walk();
    let mut variadic = false;
    let mut partial = false;
    for child in args
        .named_children(&mut cursor)
        .filter(|child| child.kind() != "comment")
    {
        if variadic {
            return false;
        }
        match child.kind() {
            "variadic_placeholder" => variadic = true,
            "argument" => {
                partial |= any_named_child(child, |part| part.kind() == "argument_placeholder")
            }
            _ => return false,
        }
    }
    variadic || partial
}

pub(super) fn classify<'s>(cx: &Cx<'_, 's>, node: Node<'_>) -> Option<Callable<'s>> {
    if !is_callable(node) {
        return None;
    }
    let target = if node.kind() == "function_call_expression" {
        child_by_field(node, "function")
            .filter(|n| matches!(n.kind(), "name" | "qualified_name" | "relative_name"))
    } else {
        child_by_field(node, "name").filter(|n| {
            n.kind() == "name"
                && !node
                    .children(&mut node.walk())
                    .any(|part| part.kind() == "{")
        })
    };
    let Some(name) = target else {
        return Some(Callable::Indirect);
    };
    let spelling = text(cx, name);
    if spelling
        .strip_prefix('\\')
        .unwrap_or(spelling)
        .split('\\')
        .any(str::is_empty)
    {
        return None;
    }
    Some(Callable::Named(FunctionReference {
        name: spelling,
        pos: pos_of(name),
        declaration: None,
    }))
}

fn folded(name: &str) -> Cow<'_, str> {
    if name.bytes().any(|b| b.is_ascii_uppercase()) {
        Cow::Owned(name.to_ascii_lowercase())
    } else {
        Cow::Borrowed(name)
    }
}

const GLOBAL: usize = 0;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Owner {
    Namespace(usize),
    Class(usize),
    Anonymous(usize),
}

fn enclosing_class(mut node: Node<'_>) -> Option<Node<'_>> {
    loop {
        match node.kind() {
            "declaration_list" | "enum_declaration_list" => return node.parent(),
            "function_definition" => return None,
            _ => node = node.parent()?,
        }
    }
}

#[derive(Default)]
struct Namespaces<'s> {
    segments: HashMap<(usize, Cow<'s, str>), usize>,
}

impl<'s> Namespaces<'s> {
    fn resolve(&mut self, mut parent: usize, path: &'s str) -> usize {
        for part in path.split('\\').filter(|part| !part.is_empty()) {
            let next = self.segments.len() + 1;
            parent = *self.segments.entry((parent, folded(part))).or_insert(next);
        }
        parent
    }
}

#[derive(Default)]
struct Scope<'s> {
    start: u32,
    namespace: usize,
    functions: HashMap<Cow<'s, str>, (u32, usize, &'s str)>,
    prefixes: HashMap<Cow<'s, str>, (u32, usize)>,
}

impl<'s> Scope<'s> {
    fn import(&mut self, decl: Node<'_>, src: &'s str, namespaces: &mut Namespaces<'s>) {
        let spelling = |n: Node<'_>| slice(src, n.start_byte(), n.end_byte());
        let group = child_by_field(decl, "body");
        let shared_type = match group {
            Some(_) => child_by_field(decl, "type"),
            None => first_named_child_matching(decl, &["namespace_use_clause"])
                .and_then(|first| child_by_field(first, "type")),
        };
        let base = first_named_child_matching(decl, &["namespace_name"])
            .map_or(GLOBAL, |name| namespaces.resolve(GLOBAL, spelling(name)));
        let at = narrow(decl.end_byte());
        let mut cursor = group.unwrap_or(decl).walk();
        for clause in group.unwrap_or(decl).named_children(&mut cursor) {
            if clause.kind() != "namespace_use_clause" {
                continue;
            }
            let Some(path) = first_named_child_matching(clause, &["name", "qualified_name"]) else {
                continue;
            };
            let path = spelling(path).trim_start_matches('\\');
            let (prefix, name) = path.rsplit_once('\\').unwrap_or(("", path));
            let alias = folded(child_by_field(clause, "alias").map_or(name, spelling));
            let kind = shared_type.or_else(|| child_by_field(clause, "type"));
            match kind {
                Some(ty) if spelling(ty).eq_ignore_ascii_case("function") => {
                    let namespace = namespaces.resolve(base, prefix);
                    self.functions.insert(alias, (at, namespace, name));
                }
                None => {
                    self.prefixes
                        .insert(alias, (at, namespaces.resolve(base, path)));
                }
                _ => {}
            }
        }
    }

    fn target(
        &self,
        reference: &FunctionReference<'s>,
        namespaces: &mut Namespaces<'s>,
    ) -> (usize, &'s str, bool) {
        let path = reference.name;
        if !path.contains('\\') {
            if let Some(&(at, namespace, name)) = self.functions.get(&folded(path))
                && at <= reference.pos.byte
            {
                return (namespace, name, false);
            }
            return (self.namespace, path, self.namespace != GLOBAL);
        }
        let (base, tail) = self.qualified(path, reference.pos.byte);
        let (prefix, name) = tail.rsplit_once('\\').unwrap_or(("", tail));
        (namespaces.resolve(base, prefix), name, false)
    }

    fn qualified(&self, path: &'s str, byte: u32) -> (usize, &'s str) {
        let (first, rest) = path.split_once('\\').unwrap_or((path, ""));
        if first.is_empty() {
            (GLOBAL, rest)
        } else if first.eq_ignore_ascii_case("namespace") {
            (self.namespace, rest)
        } else if let Some(&(at, namespace)) = self.prefixes.get(&folded(first))
            && at <= byte
        {
            (namespace, rest)
        } else {
            (self.namespace, path)
        }
    }

    fn class_owner(&self, class: Node<'_>, src: &'s str, namespaces: &mut Namespaces<'s>) -> Owner {
        match child_by_field(class, "name") {
            Some(name) => Owner::Class(namespaces.resolve(
                self.namespace,
                slice(src, name.start_byte(), name.end_byte()),
            )),
            None => Owner::Anonymous(class.start_byte()),
        }
    }

    fn method_owner(
        &self,
        call: Node<'_>,
        src: &'s str,
        namespaces: &mut Namespaces<'s>,
    ) -> Option<Owner> {
        let mut receiver =
            child_by_field(call, "scope").or_else(|| child_by_field(call, "object"))?;
        while receiver.kind() == "parenthesized_expression" {
            receiver = find_named_child(receiver, |n| n.kind() != "comment")?;
        }
        if receiver.kind() == "object_creation_expression" {
            receiver = find_named_child(receiver, |n| n.kind() != "comment")?;
            if receiver.kind() == "anonymous_class" {
                return Some(Owner::Anonymous(receiver.start_byte()));
            }
        }
        let spelling = |n: Node<'_>| slice(src, n.start_byte(), n.end_byte());
        let path = spelling(receiver);
        if path == "$this"
            || path.eq_ignore_ascii_case("self")
            || path.eq_ignore_ascii_case("static")
        {
            return Some(self.class_owner(enclosing_class(call)?, src, namespaces));
        }
        if path.eq_ignore_ascii_case("parent") {
            let base = first_named_child_matching(enclosing_class(call)?, &["base_clause"])?;
            receiver =
                first_named_child_matching(base, &["name", "qualified_name", "relative_name"])?;
        }
        if !matches!(receiver.kind(), "name" | "qualified_name" | "relative_name") {
            return None;
        }
        let (base, tail) = self.qualified(spelling(receiver), narrow(receiver.start_byte()));
        Some(Owner::Class(namespaces.resolve(base, tail)))
    }
}

fn scopes<'s>(
    root: Node<'_>,
    src: &'s str,
    namespaces: &mut Namespaces<'s>,
    references: &[FunctionReference<'s>],
) -> Vec<Scope<'s>> {
    let needs_imports = !references.is_empty();
    let mut scopes = vec![Scope::default()];
    let mut cursor = root.walk();
    for item in root.named_children(&mut cursor) {
        if item.kind() == "namespace_definition" {
            let namespace = child_by_field(item, "name").map_or(GLOBAL, |name| {
                namespaces.resolve(GLOBAL, slice(src, name.start_byte(), name.end_byte()))
            });
            let mut scope = Scope {
                start: narrow(item.start_byte()),
                namespace,
                ..Scope::default()
            };
            if needs_imports && let Some(body) = child_by_field(item, "body") {
                let mut body_cursor = body.walk();
                for decl in body
                    .named_children(&mut body_cursor)
                    .filter(|n| n.kind() == "namespace_use_declaration")
                {
                    scope.import(decl, src, namespaces);
                }
            }
            scopes.push(scope);
        } else if needs_imports && item.kind() == "namespace_use_declaration" {
            scopes
                .last_mut()
                .expect("global scope")
                .import(item, src, namespaces);
        }
    }
    scopes
}

pub(super) fn resolve<'s>(
    root: Node<'_>,
    src: &'s str,
    functions: &[Function<'s>],
    mut references: Vec<FunctionReference<'s>>,
) -> FunctionSymbols<'s> {
    let mut redeclarations = Vec::new();
    if functions.is_empty() {
        return FunctionSymbols::Resolved(ResolvedFunctions {
            references,
            redeclarations,
        });
    }
    let mut namespaces = Namespaces::default();
    let scopes = scopes(root, src, &mut namespaces, &references);
    let scope_at = |pos: Pos| &scopes[scopes.partition_point(|scope| scope.start <= pos.byte) - 1];
    let mut declarations = HashMap::new();
    for function in functions
        .iter()
        .filter(|f| !f.in_test && !f.name.is_empty())
    {
        let start = function.pos.byte as usize;
        let scope = scope_at(function.pos);
        let owner = root
            .named_descendant_for_byte_range(start, start + function.name.len())
            .and_then(|name| name.parent())
            .filter(|decl| decl.kind() == "method_declaration")
            .and_then(enclosing_class)
            .map_or(Owner::Namespace(scope.namespace), |class| {
                scope.class_owner(class, src, &mut namespaces)
            });
        match declarations.entry((owner, folded(function.name))) {
            Entry::Vacant(entry) => {
                entry.insert(Some(function.pos));
            }
            Entry::Occupied(mut entry) => {
                redeclarations.extend(entry.get_mut().take());
                redeclarations.push(function.pos);
            }
        }
    }
    let mut unknown_receivers = HashMap::new();
    for reference in &mut references {
        let scope = scope_at(reference.pos);
        let start = reference.pos.byte as usize;
        let call = root
            .named_descendant_for_byte_range(start, start + reference.name.len())
            .and_then(|name| name.parent());
        if let Some(call) = call.filter(|call| {
            matches!(
                call.kind(),
                "scoped_call_expression"
                    | "member_call_expression"
                    | "nullsafe_member_call_expression"
            )
        }) {
            let name = folded(reference.name);
            if let Some(owner) = scope.method_owner(call, src, &mut namespaces) {
                reference.declaration = declarations.get(&(owner, name)).copied().flatten();
            } else {
                unknown_receivers
                    .entry(name)
                    .or_insert((reference.name, reference.pos));
            }
            continue;
        }
        let (namespace, name, fallback) = scope.target(reference, &mut namespaces);
        let mut key = (Owner::Namespace(namespace), folded(name));
        let mut target = declarations.get(&key);
        if fallback && target.is_none() {
            key.0 = Owner::Namespace(GLOBAL);
            target = declarations.get(&key);
        }
        reference.declaration = target.copied().flatten();
    }
    if !unknown_receivers.is_empty() {
        let first_candidate = references.len();
        for ((owner, method), declaration) in declarations {
            if matches!(owner, Owner::Namespace(_)) || declaration.is_none() {
                continue;
            }
            if let Some(&(name, pos)) = unknown_receivers.get(&method) {
                references.push(FunctionReference {
                    name,
                    pos,
                    declaration,
                });
            }
        }
        references[first_candidate..].sort_unstable_by_key(|r| (r.pos, r.declaration));
    }
    FunctionSymbols::Resolved(ResolvedFunctions {
        references,
        redeclarations,
    })
}
