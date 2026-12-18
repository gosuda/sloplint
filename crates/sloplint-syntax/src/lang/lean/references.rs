use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use sloplint_core::facts::{Function, FunctionBinding, FunctionSymbols, Pos};
use tree_sitter::Node;

use super::FUNCTION_KINDS;
use super::funcs::{BINDER_KINDS, binder_names};
use super::items::components;
use super::normalize;
use super::scope::component;
use super::variables::Variables;
use crate::hooks::{Cx, child_by_field, named_children, narrow, text};

fn plausible(function: &Function<'_>) -> bool {
    function.sole_call.is_some() && !function.name.is_empty()
}

fn tail_offset(name: &str) -> Option<usize> {
    let mut quoted = false;
    let mut last = None;
    for (index, ch) in name.char_indices() {
        match ch {
            '«' => quoted = true,
            '»' => quoted = false,
            '.' if !quoted => last = Some(index),
            _ => {}
        }
    }
    last
}

fn spelling(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for part in components(name) {
        if !out.is_empty() {
            out.push('.');
        }
        out.push_str(part);
    }
    out
}

enum Frame<'s> {
    Namespace(&'s str),
    Section(&'s str),
    Anonymous,
    Mutual(u32),
    Open(&'s str),
}

enum Prefix {
    Opened(String),
    Path { path: Rc<str>, len: usize },
}

#[derive(Default)]
struct ScopeStack<'s> {
    frames: Vec<Frame<'s>>,
}

impl<'s> ScopeStack<'s> {
    fn update(&mut self, cx: &Cx<'_, 's>, command: Node<'_>) {
        let name = || child_by_field(command, "name").map(|node| text(cx, node));
        match command.kind() {
            "namespace" => self.push(name(), Frame::Namespace),
            "section" => self.push(name(), Frame::Section),
            "mutual" => self
                .frames
                .push(Frame::Mutual(narrow(command.start_byte()))),
            "end" => self.close(name()),
            "open" => self.opened(cx, command),
            _ => {}
        }
    }

    fn push(&mut self, name: Option<&'s str>, head: fn(&'s str) -> Frame<'s>) {
        match name {
            None => self.frames.push(Frame::Anonymous),
            Some(name) => self.frames.extend(components(name).map(head)),
        }
    }

    fn opened(&mut self, cx: &Cx<'_, 's>, command: Node<'_>) {
        let mut names = Vec::new();
        let mut ordinary = true;
        let mut cursor = command.walk();
        let mut more = cursor.goto_first_child();
        while more {
            match cursor.field_name() {
                Some("namespace") => names.push(text(cx, cursor.node())),
                Some("only" | "scoped" | "renaming") => ordinary = false,
                _ => {}
            }
            more = cursor.goto_next_sibling();
        }
        if ordinary {
            self.frames.extend(names.into_iter().map(Frame::Open));
        }
    }

    fn close(&mut self, name: Option<&str>) {
        let Some(name) = name else {
            let anonymous = self
                .frames
                .iter()
                .rposition(|frame| matches!(frame, Frame::Anonymous | Frame::Mutual(_)));
            if let Some(index) = anonymous {
                self.frames.truncate(index);
            }
            return;
        };
        let parts: Vec<&str> = components(name).collect();
        let mut window = Vec::with_capacity(parts.len());
        for (index, frame) in self.frames.iter().enumerate().rev() {
            if matches!(frame, Frame::Open(_)) {
                continue;
            }
            window.push(index);
            if window.len() == parts.len() {
                break;
            }
        }
        let header = |index: usize| match self.frames[index] {
            Frame::Namespace(header) | Frame::Section(header) => Some(header),
            _ => None,
        };
        let closed = window.len() == parts.len()
            && window
                .iter()
                .zip(parts.iter().rev())
                .all(|(index, part)| header(*index) == Some(*part));
        if closed && let Some(&cut) = window.last() {
            self.frames.truncate(cut);
        }
    }

    fn path(&self) -> String {
        let mut path = String::new();
        for frame in &self.frames {
            if let Frame::Namespace(header) = frame {
                path.push_str(header);
                path.push('.');
            }
        }
        path
    }

    fn mutual_start(&self) -> Option<u32> {
        self.frames.iter().rev().find_map(|frame| {
            if let Frame::Mutual(start) = frame {
                Some(*start)
            } else {
                None
            }
        })
    }

    fn prefixes(&self) -> Vec<Prefix> {
        let mut full = String::new();
        let mut lens = Vec::new();
        for frame in &self.frames {
            if let Frame::Namespace(header) = frame {
                full.push_str(header);
                full.push('.');
                lens.push(full.len());
            }
        }
        let path: Rc<str> = Rc::from(full);
        let mut out: Vec<Prefix> = lens
            .into_iter()
            .rev()
            .map(|len| Prefix::Path {
                path: Rc::clone(&path),
                len,
            })
            .collect();
        out.extend(self.frames.iter().rev().filter_map(|frame| {
            if let Frame::Open(name) = frame {
                Some(Prefix::Opened(format!("{}.", spelling(name))))
            } else {
                None
            }
        }));
        out
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Role {
    Pending,
    Value,
    Head,
    Dead,
}

fn role_of(cx: &Cx<'_, '_>, parent: Option<Node<'_>>, field: Option<&str>, role: Role) -> Role {
    if role == Role::Dead {
        return Role::Dead;
    }
    if matches!(
        field,
        Some(
            "type"
                | "name"
                | "pattern"
                | "namespace"
                | "only"
                | "renaming"
                | "scoped"
                | "arg_name"
                | "module"
                | "class"
                | "field"
                | "acc"
                | "discr_name"
                | "binder"
        )
    ) {
        return Role::Dead;
    }
    let Some(parent) = parent else {
        return role;
    };
    match parent.kind() {
        "field" if !matches!(field, Some("value" | "default")) => Role::Dead,
        "proj" | "dot_ident" => Role::Head,
        "app" if field == Some("fn") => Role::Head,
        "binary_op" => {
            let op = child_by_field(parent, "op").map(|op| text(cx, op));
            match (op, field) {
                (Some("<|"), Some("lhs")) | (Some("|>"), Some("rhs")) => Role::Head,
                _ => role,
            }
        }
        "app" if field == Some("arg") => Role::Value,
        "list_lit" | "array_lit" | "tuple" | "anon_ctor" => Role::Value,
        _ if matches!(
            field,
            Some("body" | "value" | "arg_value" | "then" | "else" | "stmt" | "inline" | "default")
        ) =>
        {
            Role::Value
        }
        _ => role,
    }
}

fn binding_site(node: Node<'_>, parent: Option<Node<'_>>) -> bool {
    node.kind() == "identifier"
        && parent.is_some_and(|parent| {
            matches!(
                parent.kind(),
                "binders" | "tuple_binder" | "anon_ctor_binder"
            )
        })
}

fn bind_pattern<'s>(cx: &Cx<'_, 's>, pattern: Node<'_>, out: &mut Vec<&'s str>) {
    if pattern.kind() == "identifier" {
        if !normalize::synthetic_name(cx, pattern) {
            out.push(text(cx, pattern));
        }
        return;
    }
    let mut cursor = pattern.walk();
    for child in pattern.named_children(&mut cursor) {
        bind_pattern(cx, child, out);
    }
}

fn bind_after<'s>(cx: &Cx<'_, 's>, node: Node<'_>, out: &mut Vec<&'s str>) {
    match node.kind() {
        kind if BINDER_KINDS.contains(&kind) => binder_names(cx, node, out),
        "binders" => {
            let mut cursor = node.walk();
            for child in node.named_children(&mut cursor) {
                if child.kind() == "identifier" {
                    out.push(text(cx, child));
                } else {
                    bind_after(cx, child, out);
                }
            }
        }
        "tuple_binder" | "anon_ctor_binder" => bind_pattern(cx, node, out),
        _ => {}
    }
}

fn bind_region<'s>(
    cx: &Cx<'_, 's>,
    parent: Option<Node<'_>>,
    field: Option<&str>,
    out: &mut Vec<&'s str>,
) {
    let Some(parent) = parent else {
        return;
    };
    let fields: &[&str] = match parent.kind() {
        "let" | "have" if field == Some("body") => &["name"],
        "match_alt" if field == Some("body") => &["pattern"],
        "for_loop" if !matches!(field, Some("range" | "name" | "acc")) => &["name", "acc"],
        _ => return,
    };
    if normalize::is_obtain(cx, parent) {
        for child in named_children(parent) {
            if child.kind() == "binders" {
                bind_after(cx, child, out);
            }
        }
    } else if matches!(parent.kind(), "let" | "have")
        && let Some(name) = normalize::anonymous_binding(cx, parent)
    {
        out.push(name);
    }
    for name in fields {
        let mut cursor = parent.walk();
        for pattern in parent.children_by_field_name(name, &mut cursor) {
            bind_pattern(cx, pattern, out);
        }
    }
}

fn walk<'s>(cx: &Cx<'_, 's>, command: Node<'_>, mut visit: impl FnMut(Node<'_>, Role, &[&'s str])) {
    let mut cursor = command.walk();
    let mut nodes: Vec<Node<'_>> = Vec::new();
    let mut roles: Vec<Role> = Vec::new();
    let mut marks: Vec<usize> = Vec::new();
    let mut shadows: Vec<&'s str> = Vec::new();
    let mut descending = true;
    loop {
        let node = cursor.node();
        if descending {
            let field = cursor.field_name();
            let parent = nodes.last().copied();
            let inherited = roles.last().copied().unwrap_or(Role::Pending);
            let role = if binding_site(node, parent) {
                Role::Dead
            } else {
                role_of(cx, parent, field, inherited)
            };
            bind_region(cx, parent, field, &mut shadows);
            nodes.push(node);
            roles.push(role);
            marks.push(shadows.len());
            if node.kind() == "identifier" {
                visit(node, role, &shadows);
            }
            if cursor.goto_first_child() {
                continue;
            }
        }
        nodes.pop();
        roles.pop();
        shadows.truncate(marks.pop().unwrap_or(0));
        bind_after(cx, node, &mut shadows);
        if cursor.goto_next_sibling() {
            descending = true;
            continue;
        }
        if !cursor.goto_parent() {
            break;
        }
        descending = false;
    }
}

fn declared_leader(
    path: &str,
    by_byte: &HashMap<u32, &Function<'_>>,
    declarations: &mut HashMap<Box<str>, (Pos, u32)>,
    child: Node<'_>,
    visible_from: u32,
) -> Option<(u32, Pos)> {
    if !FUNCTION_KINDS.contains(&child.kind()) {
        return None;
    }
    let name = child_by_field(child, "name")?;
    let &function = by_byte.get(&narrow(name.start_byte()))?;
    let declared = function
        .name
        .strip_prefix("_root_.")
        .unwrap_or(function.name);
    let mut key = String::from(path);
    key.push_str(&spelling(declared));
    let leader = declarations
        .entry(key.into_boxed_str())
        .or_insert((function.pos, visible_from))
        .0;
    Some((function.pos.byte, leader))
}

fn resolve(
    prefixes: &[Prefix],
    declarations: &HashMap<Box<str>, (Pos, u32)>,
    supplied: &str,
    key: &mut String,
    use_byte: u32,
) -> Option<Pos> {
    for prefix in prefixes {
        let Prefix::Path { path, len } = prefix else {
            continue;
        };
        key.clear();
        key.push_str(&path[..*len]);
        key.push_str(supplied);
        if let Some(&(pos, visible_from)) = declarations.get(key.as_str())
            && visible_from <= use_byte
        {
            return Some(pos);
        }
    }
    let mut opened = None;
    for prefix in prefixes {
        let Prefix::Opened(prefix) = prefix else {
            continue;
        };
        key.clear();
        key.push_str(prefix);
        key.push_str(supplied);
        if let Some(&(pos, visible_from)) = declarations.get(key.as_str())
            && visible_from <= use_byte
        {
            if opened.is_some_and(|other| other != pos) {
                return None;
            }
            opened = Some(pos);
        }
    }
    opened.or_else(|| {
        declarations
            .get(supplied)
            .copied()
            .and_then(|(pos, visible_from)| (visible_from <= use_byte).then_some(pos))
    })
}

pub(super) fn function_symbols<'s>(
    cx: &Cx<'_, 's>,
    root: Node<'_>,
    functions: &[Function<'s>],
) -> FunctionSymbols<'s> {
    let plausible_names: HashSet<&str> = functions
        .iter()
        .filter(|function| plausible(function))
        .map(|function| function.name)
        .collect();
    if plausible_names.is_empty() {
        return FunctionSymbols::Lexical;
    }
    let tails: HashSet<&str> = plausible_names
        .iter()
        .filter_map(|name| components(name).last())
        .collect();
    let by_byte: HashMap<u32, &Function<'s>> = functions
        .iter()
        .filter(|function| {
            !function.in_test
                && !function.name.is_empty()
                && plausible_names.contains(function.name)
        })
        .map(|function| (function.pos.byte, function))
        .collect();

    let mut declarations: HashMap<Box<str>, (Pos, u32)> = HashMap::new();
    let mut bindings: HashMap<u32, FunctionBinding> = HashMap::new();
    let mut scopes = ScopeStack::default();
    for command in named_children(root) {
        scopes.update(cx, command);
        if command.kind() != "declaration" {
            continue;
        }
        let visible_from = scopes
            .mutual_start()
            .unwrap_or_else(|| narrow(command.start_byte()));
        let path = scopes.path();
        for child in named_children(command) {
            let Some((byte, declaration)) =
                declared_leader(&path, &by_byte, &mut declarations, child, visible_from)
            else {
                continue;
            };
            bindings.insert(
                byte,
                FunctionBinding {
                    declaration,
                    qualified: false,
                },
            );
        }
    }

    let locals = Variables::collect(cx, root);
    let mut scopes = ScopeStack::default();
    let mut key = String::new();
    for command in named_children(root) {
        let depth = scopes.frames.len();
        scopes.update(cx, command);
        if matches!(command.kind(), "namespace" | "section" | "end" | "mutual") {
            continue;
        }
        let prefixes = scopes.prefixes();
        walk(cx, command, |node, role, shadows| {
            if role != Role::Value {
                return;
            }
            let raw = text(cx, node);
            let separator = tail_offset(raw);
            let dotted = separator.is_some();
            let tail = separator.map_or(raw, |index| &raw[index + 1..]);
            let wanted = if dotted {
                tails.contains(&component(tail))
            } else {
                plausible_names.contains(raw)
            };
            if !wanted {
                return;
            }
            let root_only = raw.starts_with("_root_.");
            let supplied = raw.strip_prefix("_root_.").unwrap_or(raw);
            let first = components(supplied).next().unwrap_or(supplied);
            let bound = !root_only
                && (shadows.iter().any(|name| component(name) == first)
                    || locals.binds(first, node.start_byte()));
            if bound {
                return;
            }
            let scoped: &[Prefix] = if root_only { &[] } else { &prefixes };
            let Some(declaration) = resolve(
                scoped,
                &declarations,
                &spelling(supplied),
                &mut key,
                narrow(node.start_byte()),
            ) else {
                return;
            };
            bindings
                .entry(narrow(node.start_byte()))
                .or_insert(FunctionBinding {
                    declaration,
                    qualified: dotted,
                });
            if let Some(index) = separator {
                bindings
                    .entry(narrow(node.start_byte() + index + 1))
                    .or_insert(FunctionBinding {
                        declaration,
                        qualified: true,
                    });
            }
        });
        if command.kind() == "open" && child_by_field(command, "body").is_some() {
            scopes.frames.truncate(depth);
        }
    }
    FunctionSymbols::Scoped(bindings)
}
