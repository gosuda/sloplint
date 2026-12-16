use std::collections::HashMap;

use tree_sitter::Node;

use super::identifier;
use crate::hooks::{Cx, child_by_field, find_named_child, has_child_kind, rfind_named_child, text};
mod imports;
use imports::UseTree;

const MAX_DEPTH: usize = 48;
const MAX_LOOKUPS: usize = 256;
const FILE_ROOT: usize = 0;
const ABSOLUTE: &str = "";

#[derive(Clone, Copy, PartialEq, Eq)]
struct Alias {
    module: usize,
    start: usize,
    end: usize,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Item {
    Module(usize),
    Alias(Alias),
    Std,
    Core,
    Alloc,
    Anyhow,
    Eyre,
    ResultModule,
    ErrorModule,
    BoxModule,
    Result,
    DefaultResult,
    ErrorTrait,
    Box,
    Erased,
    Other,
}

fn external(name: &str) -> Option<Item> {
    match name {
        "std" => Some(Item::Std),
        "core" => Some(Item::Core),
        "alloc" => Some(Item::Alloc),
        "anyhow" => Some(Item::Anyhow),
        "eyre" => Some(Item::Eyre),
        _ => None,
    }
}

fn exported_item(source: Item, name: &str) -> Option<Item> {
    match (source, name) {
        (Item::Std | Item::Core, "result") => Some(Item::ResultModule),
        (Item::Std | Item::Core, "error") => Some(Item::ErrorModule),
        (Item::Std | Item::Alloc, "boxed") => Some(Item::BoxModule),
        (Item::ResultModule, "Result") => Some(Item::Result),
        (Item::ErrorModule, "Error") => Some(Item::ErrorTrait),
        (Item::BoxModule, "Box") => Some(Item::Box),
        (Item::Anyhow | Item::Eyre, "Result") => Some(Item::DefaultResult),
        (Item::Anyhow, "Error") | (Item::Eyre, "Report") => Some(Item::Erased),
        _ => None,
    }
}

enum Binding<'s> {
    Item(Item),
    Import(Box<[&'s str]>),
}

#[derive(Clone, Copy)]
struct AliasParam {
    index: usize,
    default: Option<(usize, usize)>,
}

#[derive(Default)]
struct Module<'s> {
    parent: Option<usize>,
    bytes: std::ops::Range<usize>,
    names: HashMap<&'s str, (bool, Binding<'s>)>,
    alias_params: HashMap<(usize, &'s str), AliasParam>,
    globs: Vec<(bool, Box<[&'s str]>)>,
}

pub(crate) struct Names<'s>(HashMap<usize, Module<'s>>);

fn visible_outside_module(n: Node<'_>) -> bool {
    find_named_child(n, |child| child.kind() == "visibility_modifier")
        .is_some_and(|visibility| !has_child_kind(visibility, "self"))
}

impl<'s> Names<'s> {
    fn collect(cx: &Cx<'_, 's>, root: Node<'_>) -> Self {
        let mut modules = HashMap::new();
        let mut pending = vec![(FILE_ROOT, None, root)];
        let mut path = Vec::new();
        while let Some((id, parent, body)) = pending.pop() {
            let mut module = Module {
                parent,
                bytes: id..body.end_byte(),
                ..Module::default()
            };
            let mut cursor = body.walk();
            for n in body.named_children(&mut cursor) {
                if n.kind() == "use_declaration"
                    && let Some(arg) = child_by_field(n, "argument")
                {
                    path.clear();
                    let public = visible_outside_module(n);
                    UseTree {
                        module: &mut module,
                        public,
                        path: &mut path,
                    }
                    .visit(cx, arg, 0);
                } else if let Some(inner) = module.declaration(cx, n) {
                    pending.push((inner.start_byte(), Some(id), inner));
                }
            }
            modules.insert(id, module);
        }
        Self(modules)
    }
}

impl<'s> Module<'s> {
    fn declaration<'t>(&mut self, cx: &Cx<'_, 's>, n: Node<'t>) -> Option<Node<'t>> {
        let name = child_by_field(n, "name")?;
        let mut body = None;
        let item = match n.kind() {
            "mod_item" => {
                body = child_by_field(n, "body");
                body.map_or(Item::Other, |b| Item::Module(b.start_byte()))
            }
            "type_item" => {
                let alias = Alias {
                    module: self.bytes.start,
                    start: n.start_byte(),
                    end: n.end_byte(),
                };
                self.index_alias(cx, n, alias.start);
                Item::Alias(alias)
            }
            "extern_crate_declaration" => {
                external(identifier(text(cx, name))).unwrap_or(Item::Other)
            }
            "struct_item" | "enum_item" | "union_item" | "trait_item" => Item::Other,
            _ => return None,
        };
        let local = child_by_field(n, "alias").unwrap_or(name);
        let public = visible_outside_module(n);
        self.names
            .insert(identifier(text(cx, local)), (public, Binding::Item(item)));
        body
    }

    fn index_alias(&mut self, cx: &Cx<'_, 's>, n: Node<'_>, start: usize) {
        let Some(params) = child_by_field(n, "type_parameters") else {
            return;
        };
        let mut cursor = params.walk();
        for (index, param) in params
            .named_children(&mut cursor)
            .filter(|p| matches!(p.kind(), "type_parameter" | "const_parameter"))
            .enumerate()
        {
            let Some(name) = child_by_field(param, "name") else {
                continue;
            };
            let default =
                child_by_field(param, "default_type").map(|d| (d.start_byte(), d.end_byte()));
            self.alias_params
                .entry((start, identifier(text(cx, name))))
                .or_insert(AliasParam { index, default });
        }
    }
}

fn append_path<'s>(cx: &Cx<'_, 's>, mut n: Node<'_>, path: &mut Vec<&'s str>) -> Option<()> {
    let start = path.len();
    loop {
        if path.len() >= MAX_DEPTH {
            return None;
        }
        match n.kind() {
            "scoped_identifier" | "scoped_type_identifier" => {
                path.push(identifier(text(cx, child_by_field(n, "name")?)));
                if let Some(left) = child_by_field(n, "path") {
                    n = left;
                    continue;
                }
                path.push(ABSOLUTE);
            }
            "identifier" | "type_identifier" | "crate" | "super" | "self" => {
                path.push(identifier(text(cx, n)));
            }
            _ => return None,
        }
        path[start..].reverse();
        return Some(());
    }
}

struct Lookup<'a, 's> {
    names: &'a Names<'s>,
    active: Vec<(usize, &'s str)>,
    remaining: usize,
}

impl<'s> Lookup<'_, 's> {
    fn path(&mut self, scope: usize, parts: &[&'s str]) -> Option<Item> {
        let mut parts = parts.iter().copied();
        let mut item = match parts.next()? {
            ABSOLUTE => external(parts.next()?)?,
            "crate" => Item::Module(FILE_ROOT),
            "self" => Item::Module(scope),
            "super" => Item::Module(self.names.0.get(&scope)?.parent?),
            name => self.member(scope, scope, name).or_else(|| external(name))?,
        };
        for name in parts {
            item = self.child(scope, item, name)?;
        }
        Some(item)
    }

    fn child(&mut self, from: usize, item: Item, name: &'s str) -> Option<Item> {
        match (item, name) {
            (Item::Module(id), "super") => Some(Item::Module(self.names.0.get(&id)?.parent?)),
            (Item::Module(id), _) => self.member(from, id, name),
            _ => exported_item(item, name),
        }
    }

    fn member(&mut self, from: usize, id: usize, name: &'s str) -> Option<Item> {
        let Names(modules) = self.names;
        let module = modules.get(&id)?;
        let binding = module.names.get(name);
        match binding {
            Some((false, _)) if !module.bytes.contains(&from) => return None,
            Some((_, Binding::Item(item))) => return Some(*item),
            None if module.globs.is_empty() || external(name).is_some() => return None,
            _ => {}
        }
        if self.active.len() >= MAX_DEPTH || self.active.contains(&(id, name)) {
            return binding.map(|_| Item::Other);
        }
        self.remaining = self.remaining.checked_sub(1)?;
        self.active.push((id, name));
        let found = match binding {
            Some((_, Binding::Import(path))) => Some(self.path(id, path).unwrap_or(Item::Other)),
            _ => self.glob(from, module, name),
        };
        self.active.pop();
        found
    }

    fn glob(&mut self, from: usize, module: &Module<'s>, name: &'s str) -> Option<Item> {
        let id = module.bytes.start;
        let local = module.bytes.contains(&from);
        let mut found = None;
        for (public, path) in &module.globs {
            self.remaining = self.remaining.checked_sub(1)?;
            if !local && !public {
                continue;
            }
            let Some(source) = self.path(id, path) else {
                continue;
            };
            let Some(item) = self.child(id, source, name) else {
                continue;
            };
            if found.is_some_and(|prev| prev != item) {
                return Some(Item::Other);
            }
            found = Some(item);
        }
        found
    }

    fn type_item(&mut self, scope: usize, path: &[&'s str]) -> Option<Item> {
        if let Some(item) = self.path(scope, path) {
            return Some(item);
        }
        match path {
            ["Result"] => Some(Item::Result),
            ["Box"] => Some(Item::Box),
            ["Error"] => Some(Item::ErrorTrait),
            _ => None,
        }
    }
}

fn parameter<'t>(cx: &Cx<'_, '_>, owner: Node<'t>, name: &str) -> Option<(usize, Node<'t>)> {
    let params = child_by_field(owner, "type_parameters")?;
    let mut cursor = params.walk();
    params
        .named_children(&mut cursor)
        .filter(|p| matches!(p.kind(), "type_parameter" | "const_parameter"))
        .enumerate()
        .find(|(_, p)| child_by_field(*p, "name").is_some_and(|n| identifier(text(cx, n)) == name))
}

fn argument(args: Node<'_>, index: usize) -> Option<Node<'_>> {
    let mut cursor = args.walk();
    args.named_children(&mut cursor)
        .filter(|arg| !arg.is_extra() && !matches!(arg.kind(), "lifetime" | "trait_bounds"))
        .nth(index)
}

struct Application<'t> {
    alias: Node<'t>,
    args: Option<Node<'t>>,
    caller: usize,
    module: usize,
}

struct TypeUse<'t> {
    function: Node<'t>,
    root: Node<'t>,
    ty: Node<'t>,
    module: usize,
    applications: Vec<Application<'t>>,
}

impl<'t> TypeUse<'t> {
    fn expand(&mut self, def: Alias, args: Option<Node<'t>>) -> Option<()> {
        let alias = self
            .root
            .named_descendant_for_byte_range(def.start, def.end)?;
        if self.applications.iter().any(|frame| frame.alias == alias) {
            return None;
        }
        self.applications.push(Application {
            alias,
            args,
            caller: self.module,
            module: def.module,
        });
        self.module = def.module;
        self.ty = child_by_field(alias, "type")?;
        Some(())
    }

    fn substitute(&mut self, cx: &Cx<'_, '_>, names: &Names<'_>, path: &[&str]) -> Option<bool> {
        let name = *path.first()?;
        let Some(frame) = self.applications.last() else {
            if parameter(cx, self.function, name).is_some()
                || cx
                    .ancestors()
                    .take_while(|n| n.kind() != "mod_item")
                    .any(|n| {
                        matches!(n.kind(), "impl_item" | "trait_item")
                            && parameter(cx, n, name).is_some()
                    })
            {
                return None;
            }
            return Some(false);
        };
        let Some(AliasParam { index, default }) = names
            .0
            .get(&frame.module)
            .and_then(|module| module.alias_params.get(&(frame.alias.start_byte(), name)))
            .copied()
        else {
            return Some(false);
        };
        if path.len() != 1 {
            return None;
        }
        if let Some(arg) = frame.args.and_then(|args| argument(args, index)) {
            self.ty = arg;
            self.module = frame.caller;
            self.applications.pop();
        } else {
            let (start, end) = default?;
            self.ty = self.root.named_descendant_for_byte_range(start, end)?;
        }
        Some(true)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Slot {
    Return,
    Error,
    Boxed,
    Boolean,
}

impl<'s> Lookup<'_, 's> {
    fn dynamic_error(
        &mut self,
        cx: &Cx<'_, 's>,
        at: &TypeUse<'_>,
        path: &mut Vec<&'s str>,
    ) -> Option<()> {
        let mut ty = at.ty;
        let mut dynamic = false;
        let mut error = false;
        for _ in 0..MAX_DEPTH {
            let bound = match ty.kind() {
                "bounded_type" => rfind_named_child(ty, |n| !n.is_extra())?,
                "dynamic_type" => {
                    dynamic = true;
                    ty = child_by_field(ty, "trait")?;
                    continue;
                }
                "tuple_type" if !has_child_kind(ty, ",") => {
                    ty = find_named_child(ty, |n| !n.is_extra())?;
                    continue;
                }
                _ => ty,
            };
            path.clear();
            error |= append_path(cx, bound, path).is_some()
                && self.type_item(at.module, path) == Some(Item::ErrorTrait);
            if ty == bound {
                return (dynamic && error).then_some(());
            }
            ty = find_named_child(ty, |n| !n.is_extra())?;
        }
        None
    }

    fn resolves(&mut self, cx: &Cx<'_, 's>, mut at: TypeUse<'_>, mut slot: Slot) -> Option<()> {
        let mut scratch = Vec::new();
        for _ in 0..MAX_DEPTH {
            let ty = at.ty;
            if slot == Slot::Boolean {
                match ty.kind() {
                    "primitive_type" => return (text(cx, ty) == "bool").then_some(()),
                    "reference_type" => {
                        at.ty = child_by_field(ty, "type")?;
                        continue;
                    }
                    _ => {}
                }
            }
            if ty.kind() == "tuple_type" && !has_child_kind(ty, ",") {
                at.ty = find_named_child(ty, |c| !c.is_extra())?;
                continue;
            }
            if slot == Slot::Boxed && matches!(ty.kind(), "bounded_type" | "dynamic_type") {
                return self.dynamic_error(cx, &at, &mut scratch);
            }
            let head = if ty.kind() == "generic_type" {
                child_by_field(ty, "type")?
            } else {
                ty
            };
            let single;
            let path = if head.kind() == "type_identifier" {
                single = [identifier(text(cx, head))];
                &single[..]
            } else {
                scratch.clear();
                append_path(cx, head, &mut scratch)?;
                scratch.as_slice()
            };
            if at.substitute(cx, self.names, path)? {
                continue;
            }
            let item = self.type_item(at.module, path)?;
            let args = child_by_field(ty, "type_arguments");
            if let Item::Alias(def) = item {
                at.expand(def, args)?;
                continue;
            }
            let Channel::Next(next, ty) = channel(slot, item, args)? else {
                return Some(());
            };
            slot = next;
            at.ty = ty;
        }
        None
    }
}

enum Channel<'t> {
    Erased,
    Next(Slot, Node<'t>),
}

fn channel(slot: Slot, item: Item, args: Option<Node<'_>>) -> Option<Channel<'_>> {
    match (slot, item, args) {
        (Slot::Return | Slot::Error, Item::Erased, None) => Some(Channel::Erased),
        (Slot::Return | Slot::Error, Item::Box, Some(args)) => {
            let mut cursor = args.walk();
            let mut arguments = args
                .named_children(&mut cursor)
                .filter(|arg| !arg.is_extra());
            let inner = arguments.next()?;
            arguments
                .next()
                .is_none()
                .then_some(Channel::Next(Slot::Boxed, inner))
        }
        (Slot::Return, Item::Result | Item::DefaultResult, Some(args)) => {
            let mut cursor = args.walk();
            let mut arguments = args
                .named_children(&mut cursor)
                .filter(|arg| !arg.is_extra());
            arguments.next()?;
            match (arguments.next(), arguments.next()) {
                (Some(error), None) => Some(Channel::Next(Slot::Error, error)),
                (None, None) if item == Item::DefaultResult => Some(Channel::Erased),
                _ => None,
            }
        }
        _ => None,
    }
}

fn resolves(cx: &Cx<'_, '_>, function: Node<'_>, ty: Node<'_>, slot: Slot) -> bool {
    let Some(root) = cx.root() else {
        return false;
    };
    let names = cx.rust_boundary_names(|| Names::collect(cx, root));
    let mut lookup = Lookup {
        names,
        active: Vec::new(),
        remaining: MAX_LOOKUPS,
    };
    let module = cx
        .ancestors()
        .find(|n| n.kind() == "mod_item")
        .and_then(|n| child_by_field(n, "body"))
        .map_or(FILE_ROOT, |body| body.start_byte());
    let at = TypeUse {
        function,
        root,
        ty,
        module,
        applications: Vec::new(),
    };
    lookup.resolves(cx, at, slot).is_some() && lookup.remaining != 0
}

pub(super) fn resolves_to_bool(cx: &Cx<'_, '_>, function: Node<'_>, ty: Node<'_>) -> bool {
    matches!(
        ty.kind(),
        "type_identifier" | "scoped_type_identifier" | "generic_type" | "reference_type"
    ) && !cx
        .ancestors()
        .any(|n| matches!(n.kind(), "function_item" | "closure_expression"))
        && resolves(cx, function, ty, Slot::Boolean)
}

pub(super) fn untyped_throws(n: Node<'_>, cx: &Cx<'_, '_>) -> bool {
    child_by_field(n, "return_type").is_some_and(|ty| resolves(cx, n, ty, Slot::Return))
}
