//! C++ namespace and class lookup for qualified definitions and visible names.

mod bindings;
mod visibility;

pub(in super::super) use bindings::function_bindings;

use std::cell::RefCell;
use std::collections::HashMap;

use tree_sitter::Node;

use super::{
    ClassMembers, QualifiedFunction, class_body, class_members, class_name_node, declarator_parts,
    signature,
};
use crate::hooks::{Cx, child_by_field, first_named_child_matching, has_child_kind, text};
use crate::lang::c_family;
use visibility::{BlockNames, VisibleNames};

#[derive(Default)]
struct Scope<'s> {
    parent: usize,
    name: &'s str,
    declared: usize,
    has_body: bool,
    implicit: bool,
    anonymous: bool,
}

#[derive(Clone, Copy)]
struct ImportedScope {
    target: usize,
    from: usize,
    ambiguous_from: usize,
}

#[derive(Default)]
pub(crate) struct ScopeMembers<'s> {
    scopes: HashMap<(usize, &'s str), usize>,
    paths: Vec<Scope<'s>>,
    declared_scopes: HashMap<usize, usize>,
    conditional_parents: HashMap<usize, Vec<usize>>,
    visible: HashMap<usize, VisibleNames<'s>>,
    blocks: RefCell<HashMap<usize, BlockNames<'s>>>,
    nominations: HashMap<usize, HashMap<usize, usize>>,
    implicit_imports: HashMap<(usize, &'s str), ImportedScope>,
    classes: HashMap<usize, ClassMembers<'s>>,
    templates: HashMap<usize, ClassMembers<'s>>,
    imports: HashMap<(usize, &'s str), ImportedScope>,
    /// Namespace-scope `static` function declarations by scope and name: the
    /// start byte and parameter signature of each.
    statics: HashMap<(usize, &'s str), Vec<(usize, u64)>>,
}

impl<'s> ScopeMembers<'s> {
    fn child(&mut self, parent: usize, name: &'s str, at: usize) -> usize {
        let id = *self.scopes.entry((parent, name)).or_insert_with(|| {
            self.paths.push(Scope {
                parent,
                name,
                declared: at,
                has_body: false,
                implicit: false,
                anonymous: name.is_empty() || self.paths[parent].anonymous,
            });
            self.paths.len() - 1
        });
        let path = &mut self.paths[id];
        path.declared = path.declared.min(at);
        id
    }

    fn namespace(&mut self, cx: &Cx<'_, 's>, node: Node<'_>, parent: usize) -> usize {
        let at = node.start_byte();
        let Some(name) = child_by_field(node, "name") else {
            return self.child(parent, "", at);
        };
        if !matches!(name.kind(), "preproc_if" | "preproc_ifdef") {
            return self.namespace_path(cx, name, parent, at);
        }
        let shared = self.child(parent, text(cx, name), at);
        for arm in std::iter::successors(Some(name), |arm| child_by_field(*arm, "alternative")) {
            let mut cursor = arm.walk();
            if let Some(path) = arm.children_by_field_name("name", &mut cursor).last() {
                let target = self.namespace_path(cx, path, parent, at);
                let parents = self.conditional_parents.entry(shared).or_default();
                parents.push(target);
                self.paths[target].implicit |=
                    path.kind() != "nested_namespace_specifier" && has_child_kind(arm, "inline");
                self.expose_shared_body(target, shared, at);
            }
        }
        shared
    }

    fn expose_shared_body(&mut self, mut scope: usize, shared: usize, at: usize) {
        loop {
            let first = self
                .nominations
                .entry(scope)
                .or_default()
                .entry(shared)
                .or_insert(at);
            *first = (*first).min(at);
            if !self.paths[scope].implicit {
                return;
            }
            scope = self.paths[scope].parent;
        }
    }

    fn namespace_path(
        &mut self,
        cx: &Cx<'_, 's>,
        mut name: Node<'_>,
        mut parent: usize,
        at: usize,
    ) -> usize {
        while name.kind() == "nested_namespace_specifier" {
            let mut cursor = name.walk();
            let mut parts = name.named_children(&mut cursor).filter(|n| !n.is_extra());
            let Some(first) = parts.next() else { break };
            parent = self.segment(cx, parent, first, at);
            let Some(next) = parts.next() else {
                return parent;
            };
            name = next;
        }
        self.segment(cx, parent, name, at)
    }

    /// One name of a namespace definition; `a::inline b` makes `b` inline.
    fn segment(&mut self, cx: &Cx<'_, 's>, parent: usize, name: Node<'_>, at: usize) -> usize {
        let id = self.child(parent, text(cx, name), at);
        self.paths[id].implicit |= name.prev_sibling().is_some_and(|p| p.kind() == "inline");
        id
    }

    fn lineage(&self, scope: usize) -> impl Iterator<Item = usize> + '_ {
        std::iter::successors(Some(scope), move |&id| {
            (id != 0).then_some(self.paths[id].parent)
        })
    }

    fn member_visible_from(&self, owner: usize, enclosing: usize) -> bool {
        enclosing == 0
            || self.lineage(owner).any(|id| {
                id == enclosing
                    || self.conditional_parents.get(&id).is_some_and(|arms| {
                        arms.iter()
                            .any(|&arm| self.lineage(arm).any(|scope| scope == enclosing))
                    })
            })
    }

    fn lookup(
        &self,
        scopes: impl Iterator<Item = usize>,
        name: &'s str,
        at: usize,
    ) -> Option<usize> {
        for scope in scopes {
            if let Some(&id) = self.scopes.get(&(scope, name))
                && self.paths[id].declared <= at
            {
                return Some(id);
            }
            let mut imports = self.imports_at(scope, name, at);
            if let Some(first) = imports.next() {
                let unique = at < first.ambiguous_from
                    && imports
                        .all(|other| other.target == first.target && at < other.ambiguous_from);
                return unique.then_some(first.target);
            }
        }
        None
    }

    fn resolve<'t>(
        &self,
        cx: &Cx<'_, 's>,
        enclosing: usize,
        path: Node<'t>,
    ) -> Option<(Option<usize>, Node<'t>)> {
        let at = path.start_byte();
        let mut scope = Some(enclosing);
        let mut first = true;
        let tail = qualified_tail(cx, path, |part| {
            scope = match (scope, part) {
                (_, None) => Some(0),
                (None, _) => None,
                (Some(id), Some(name)) if first => self.lookup(self.lineage(id), name, at),
                (Some(id), Some(name)) => self.lookup(std::iter::once(id), name, at),
            };
            first = false;
        })?;
        let tail = if tail.kind() == "operator_cast" {
            child_by_field(tail, "declarator")?
        } else {
            tail
        };
        Some((scope, tail))
    }

    fn import_target(&self, cx: &Cx<'_, 's>, scope: usize, node: Node<'_>) -> Option<usize> {
        let path = first_named_child_matching(node, &["identifier", "qualified_identifier"])?;
        let at = node.start_byte();
        if path.kind() == "identifier" {
            return self.lookup(self.lineage(scope), text(cx, path), at);
        }
        let (parent, tail) = self.resolve(cx, scope, path)?;
        self.lookup(std::iter::once(parent?), text(cx, tail), at)
    }

    fn index_class(&mut self, cx: &Cx<'_, 's>, node: Node<'_>, mut parent: usize) -> Option<usize> {
        let at = node.start_byte();
        let name = qualified_tail(cx, class_name_node(node)?, |part| {
            parent = part.map_or(0, |part| self.child(parent, part, at));
        })?;
        let id = self.child(parent, text(cx, name), at);
        let path = &mut self.paths[id];
        let members = self.classes.entry(id).or_default();
        if !path.has_body
            && let Some(body) = class_body(node)
        {
            let (fields, templates) = class_members(cx, node, body, path.anonymous);
            *members = fields;
            if !templates.is_empty() {
                self.templates.insert(id, templates);
            }
            path.has_body = true;
        }
        Some(id)
    }

    fn index_statics(&mut self, cx: &Cx<'_, 's>, node: Node<'_>, scope: usize) {
        let mut cursor = node.walk();
        for outer in node.children_by_field_name("declarator", &mut cursor) {
            if let Some((_, Some(fd))) = declarator_parts(outer)
                && let Some(name) = declarator_id(fd).filter(|id| id.kind() == "identifier")
            {
                self.statics
                    .entry((scope, text(cx, name)))
                    .or_default()
                    .push((node.start_byte(), signature(cx, fd)));
            }
        }
    }

    fn index_implicit_namespaces(&mut self) {
        for (&(mut parent, name), &target) in &self.scopes {
            while self.paths[parent].implicit {
                parent = self.paths[parent].parent;
                record_import(
                    &mut self.implicit_imports,
                    (parent, name),
                    target,
                    self.paths[target].declared,
                );
            }
        }
    }

    fn index_imports(&mut self, cx: &Cx<'_, 's>, mut usings: Vec<(usize, Node<'_>)>) {
        let mut nominations = std::mem::take(&mut self.nominations);
        for (scope, node) in usings.extract_if(.., |(_, node)| has_child_kind(*node, "namespace")) {
            let at = node.start_byte();
            if let Some(target) = directive_target(cx, node) {
                self.visible.entry(scope).or_default().directive(target, at);
            }
            if let Some(target) = self.import_target(cx, scope, node)
                && !self.classes.contains_key(&target)
            {
                let from = nominations
                    .entry(scope)
                    .or_default()
                    .entry(target)
                    .or_insert(at);
                *from = (*from).min(at);
            }
        }
        self.nominations = nominations;
        for (scope, node) in usings.into_iter().rev() {
            if let Some(target) = self.import_target(cx, scope, node)
                && self.classes.contains_key(&target)
            {
                let name = self.paths[target].name;
                record_import(&mut self.imports, (scope, name), target, node.start_byte());
            }
        }
    }

    fn imports_at(
        &self,
        scope: usize,
        name: &'s str,
        at: usize,
    ) -> impl Iterator<Item = ImportedScope> + '_ {
        let key = (scope, name);
        let local = self
            .imports
            .get(&key)
            .into_iter()
            .chain(self.implicit_imports.get(&key));
        let nominated = self
            .nominations
            .get(&scope)
            .into_iter()
            .flatten()
            .filter(move |&(_, &start)| start <= at)
            .flat_map(move |(&namespace, _)| {
                let key = (namespace, name);
                let direct = self.scopes.get(&key).map(|&target| ImportedScope {
                    target,
                    from: self.paths[target].declared,
                    ambiguous_from: usize::MAX,
                });
                direct
                    .into_iter()
                    .chain(self.implicit_imports.get(&key).copied())
            });
        local
            .copied()
            .chain(nominated)
            .filter(move |import| import.from <= at)
    }
}

fn record_import<'s>(
    imports: &mut HashMap<(usize, &'s str), ImportedScope>,
    key: (usize, &'s str),
    target: usize,
    from: usize,
) {
    let binding = imports.entry(key).or_insert(ImportedScope {
        target,
        from,
        ambiguous_from: usize::MAX,
    });
    if binding.target != target {
        binding.ambiguous_from = binding.ambiguous_from.min(from.max(binding.from));
    }
    if from < binding.from {
        binding.target = target;
        binding.from = from;
    }
}

fn qualified_tail<'t, 's>(
    cx: &Cx<'_, 's>,
    mut node: Node<'t>,
    mut visit: impl FnMut(Option<&'s str>),
) -> Option<Node<'t>> {
    while node.kind() == "qualified_identifier" {
        let scope = child_by_field(node, "scope").map(|part| {
            let id = child_by_field(part, "name").unwrap_or(part);
            text(cx, id)
        });
        visit(scope);
        node = child_by_field(node, "name")?;
    }
    Some(node)
}

fn scope_members<'s>(cx: &Cx<'_, 's>) -> ScopeMembers<'s> {
    let mut index = ScopeMembers::default();
    index.paths.push(Scope::default());
    let mut usings = Vec::new();
    let mut stack = Vec::new();
    if let Some(root) = cx.root() {
        stack.push((root, 0));
    }
    while let Some((node, mut scope)) = stack.pop() {
        for_alias_names(cx, node, |name| {
            index
                .visible
                .entry(scope)
                .or_default()
                .declare(name, node.start_byte());
        });
        match node.kind() {
            "namespace_definition" => {
                scope = index.namespace(cx, node, scope);
                let path = &mut index.paths[scope];
                path.implicit |= path.name.is_empty() || has_child_kind(node, "inline");
                index.declared_scopes.insert(node.id(), scope);
            }
            "class_specifier" | "struct_specifier" | "union_specifier" | "guarded_class" => {
                let Some(id) = index.index_class(cx, node, scope) else {
                    continue;
                };
                scope = id;
                index.declared_scopes.insert(node.id(), scope);
            }
            "declaration"
                if !index.classes.contains_key(&scope) && c_family::has_static(cx, node) =>
            {
                index.index_statics(cx, node, scope);
            }
            "using_declaration" => {
                if !index.classes.contains_key(&scope) && !has_child_kind(node, "enum") {
                    usings.push((scope, node));
                }
                continue;
            }
            "function_definition" | "lambda_expression" => continue,
            _ => {}
        }
        let mut cursor = node.walk();
        stack.extend(node.named_children(&mut cursor).map(|child| (child, scope)));
    }
    index.index_implicit_namespaces();
    index.index_imports(cx, usings);
    index
}

/// Names introduced by alias-like declarations: namespace and type aliases,
/// typedefs, and the tail of a non-directive using-declaration.
fn for_alias_names<'s>(cx: &Cx<'_, 's>, node: Node<'_>, mut each: impl FnMut(&'s str)) {
    match node.kind() {
        "namespace_alias_definition" | "alias_declaration" => {
            if let Some(name) = child_by_field(node, "name") {
                each(text(cx, name));
            }
        }
        "type_definition" => {
            let mut cursor = node.walk();
            for name in node.children_by_field_name("declarator", &mut cursor) {
                if name.kind() == "type_identifier" {
                    each(text(cx, name));
                }
            }
        }
        "using_declaration" if !has_child_kind(node, "namespace") => {
            if let Some(path) =
                first_named_child_matching(node, &["identifier", "qualified_identifier"])
                && let Some(tail) = qualified_tail(cx, path, |_| {})
            {
                each(text(cx, tail));
            }
        }
        _ => {}
    }
}

fn visible_scopes<'a, 's>(
    cx: &Cx<'_, 's>,
    index: &'a ScopeMembers<'s>,
) -> impl Iterator<Item = usize> + 'a {
    let mut scope = 0;
    let mut lexical = None;
    for node in cx.levels.iter().filter_map(|level| level.last().copied()) {
        if let Some(&id) = index.declared_scopes.get(&node.id()) {
            lexical = None;
            scope = id;
            continue;
        }
        if node.kind() != "function_definition" {
            continue;
        }
        if let Some(outer) = child_by_field(node, "declarator")
            && let Some((_, Some(fd))) = declarator_parts(outer)
            && let Some(path) = declarator_id(fd)
            && path.kind() == "qualified_identifier"
            && let Some((Some(owner), _)) = index.resolve(cx, scope, path)
        {
            lexical = (scope != 0
                && index.member_visible_from(owner, scope)
                && !index.lineage(owner).any(|id| id == scope))
            .then_some(scope);
            scope = owner;
        }
    }
    index
        .lineage(scope)
        .chain(lexical.into_iter().flat_map(|id| index.lineage(id)))
}

fn directive_target<'s>(cx: &Cx<'_, 's>, node: Node<'_>) -> Option<&'s str> {
    if node.kind() != "using_declaration" || !has_child_kind(node, "namespace") {
        return None;
    }
    first_named_child_matching(node, &["identifier", "qualified_identifier"])
        .map(|path| text(cx, path))
}

/// Whether a declaration visible at `at` may bind `name` to something other
/// than the global or `std`-nominated entity. Global-scope declarations of
/// the name would make such a lookup ambiguous, so only nested scopes count.
pub(in super::super) fn hides_global_name<'s>(cx: &Cx<'_, 's>, at: usize, name: &'s str) -> bool {
    let index = cx.cpp_scope_members(|| scope_members(cx));
    let nested = visible_scopes(cx, index).filter(|&id| id != 0).any(|id| {
        let before = if index.classes.contains_key(&id) {
            usize::MAX
        } else {
            at
        };
        index
            .scopes
            .get(&(id, name))
            .is_some_and(|&child| index.paths[child].declared <= before)
            || index
                .visible
                .get(&id)
                .is_some_and(|names| names.hides(name, before))
            || index.imports_at(id, name, before).next().is_some()
    });
    nested || index.visible_locally(cx, |names, count| names.hides(name, count))
}

/// Whether `using namespace std;` is visible at `at`.
pub(in super::super) fn std_directive_visible(cx: &Cx<'_, '_>, at: usize) -> bool {
    let index = cx.cpp_scope_members(|| scope_members(cx));
    visible_scopes(cx, index).any(|id| {
        index
            .visible
            .get(&id)
            .is_some_and(|names| names.nominates_std(at))
    }) || index.visible_locally(cx, VisibleNames::nominates_std)
}

fn is_member_template(cx: &Cx<'_, '_>, declarator: Node<'_>) -> bool {
    let headers = cx
        .ancestors()
        .take_while(|n| n.kind() == "template_declaration")
        .count();
    let owners = std::iter::successors(Some(declarator), |n| child_by_field(*n, "name"))
        .filter(|n| {
            child_by_field(*n, "scope").is_some_and(|scope| scope.kind() == "template_type")
        })
        .take(headers)
        .count();
    headers > owners
}

/// The declarator-id of a function declarator, under any declarator wrapping.
fn declarator_id(fd: Node<'_>) -> Option<Node<'_>> {
    if fd.kind() == "operator_cast"
        && let Some(path) = std::iter::successors(fd.parent(), Node::parent)
            .take_while(|p| p.kind() == "qualified_identifier")
            .last()
    {
        return Some(path);
    }
    child_by_field(fd, "declarator").map(|id| c_family::unwrap(id, c_family::CPP_DECLARATORS.wrap))
}

fn enclosing_namespace(cx: &Cx<'_, '_>, index: &ScopeMembers<'_>) -> usize {
    cx.ancestors()
        .filter(|node| node.kind() == "namespace_definition")
        .find_map(|node| index.declared_scopes.get(&node.id()))
        .copied()
        .unwrap_or_default()
}

/// Whether an earlier `static` declaration of the same overload in the same
/// namespace gives the namespace-scope function defined by `fd` internal
/// linkage: `static void f(); void f() {}` defines an internal `f`.
pub(super) fn declared_static(cx: &Cx<'_, '_>, fd: Node<'_>) -> bool {
    let index = cx.cpp_scope_members(|| scope_members(cx));
    let Some(declarator) = declarator_id(fd) else {
        return false;
    };
    let enclosing = enclosing_namespace(cx, index);
    let (scope, name) = match declarator.kind() {
        "identifier" => (enclosing, declarator),
        "qualified_identifier" => match index.resolve(cx, enclosing, declarator) {
            Some((Some(scope), name)) if name.kind() == "identifier" => (scope, name),
            _ => return false,
        },
        _ => return false,
    };
    index
        .statics
        .get(&(scope, text(cx, name)))
        .is_some_and(|prior| {
            let signature = signature(cx, fd);
            prior
                .iter()
                .any(|&(start, found)| start < fd.start_byte() && found == signature)
        })
}

pub(crate) fn qualified_function<'t, 's>(
    cx: &'t Cx<'_, 's>,
    fd: Node<'t>,
) -> Option<QualifiedFunction<'t, 's>> {
    let declarator = declarator_id(fd)?;
    if declarator.kind() != "qualified_identifier" {
        return None;
    }
    let index = cx.cpp_scope_members(|| scope_members(cx));
    let enclosing = enclosing_namespace(cx, index);
    let (scope, name) = index.resolve(cx, enclosing, declarator)?;
    Some(QualifiedFunction {
        name,
        class: scope
            .filter(|&id| index.member_visible_from(id, enclosing))
            .and_then(|id| {
                index
                    .templates
                    .get(&id)
                    .filter(|_| is_member_template(cx, declarator))
                    .or_else(|| index.classes.get(&id))
            }),
    })
}

#[cfg(test)]
pub(super) fn scope_member(cx: &Cx<'_, '_>, scope: &str, name: &str) -> Option<super::ScopeMember> {
    let index = cx.cpp_scope_members(|| scope_members(cx));
    let class = index.scopes.get(&(0, scope))?;
    super::merged(index.classes.get(class)?.get(name)?)
}
