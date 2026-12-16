use std::collections::{HashMap, HashSet};

use sloplint_core::facts::{Function, FunctionBinding, FunctionSymbols, Pos};
use tree_sitter::Node;

use crate::hooks::{Cx, child_by_field, first_named_child_matching, named_children, narrow, text};

mod uses;

use uses::{
    bare_value_use, chain_segments, ident_of, is_extension, is_scope_kind, list_count,
    local_decl_names, root_name, shadow_frame, value_use,
};

type Seg<'s> = (&'s str, u32);
type Registry<'s> = HashMap<Vec<Seg<'s>>, HashMap<&'s str, Pos>>;
type Declared<'s> = HashMap<u32, (Pos, &'s str)>;
type Bases<'s> = Vec<Vec<Seg<'s>>>;
type TypeIndex<'s> = HashMap<Vec<Seg<'s>>, (Bases<'s>, bool)>;
type Read<'s, 't> = (Node<'t>, Vec<Seg<'s>>, usize, bool);

struct Collected<'s, 't> {
    owners: HashMap<u32, Owner<'s>>,
    methods: Vec<(Vec<Seg<'s>>, &'s str, Pos)>,
    reads: Vec<Read<'s, 't>>,
    types: TypeIndex<'s>,
    locals: HashMap<(usize, &'s str), Pos>,
    bare: Vec<Read<'s, 't>>,
}

#[derive(Clone, PartialEq, Eq, Hash)]
enum Owner<'s> {
    Type(Vec<Seg<'s>>),
    Local(usize),
    SelfByte(u32),
    Extension(Vec<Seg<'s>>),
}

fn is_type_kind(kind: &str) -> bool {
    matches!(
        kind,
        "class_declaration"
            | "struct_declaration"
            | "record_declaration"
            | "interface_declaration"
            | "enum_declaration"
    )
}

fn lookup<'s>(registry: &Registry<'s>, path: &[Seg<'s>], leaf: &str) -> Option<Pos> {
    registry
        .get(path)
        .and_then(|methods| methods.get(leaf))
        .copied()
}

fn resolve_path<'s>(
    registry: &Registry<'s>,
    context: &[Seg<'s>],
    segs: &[Seg<'s>],
    leaf: &str,
) -> Option<Pos> {
    let mut wanted = Vec::with_capacity(context.len() + segs.len());
    for k in (0..=context.len()).rev() {
        wanted.clear();
        wanted.extend_from_slice(&context[..k]);
        wanted.extend_from_slice(segs);
        if let Some(pos) = lookup(registry, &wanted, leaf) {
            return Some(pos);
        }
    }
    None
}

fn base_segs_of<'s>(cx: &Cx<'_, 's>, node: Node<'_>) -> Bases<'s> {
    let Some(list) = first_named_child_matching(node, &["base_list"]) else {
        return Vec::new();
    };
    named_children(list)
        .into_iter()
        .filter_map(|base| chain_segments(cx, base))
        .collect()
}

fn resolve_type_path<'s>(
    index: &TypeIndex<'s>,
    context: &[Seg<'s>],
    segs: &[Seg<'s>],
) -> Option<Vec<Seg<'s>>> {
    let mut wanted = Vec::with_capacity(context.len() + segs.len());
    for k in (0..=context.len()).rev() {
        wanted.clear();
        wanted.extend_from_slice(&context[..k]);
        wanted.extend_from_slice(segs);
        if index.contains_key(wanted.as_slice()) {
            return Some(wanted);
        }
    }
    None
}

fn is_interface_path<'s>(index: &TypeIndex<'s>, path: &[Seg<'s>]) -> bool {
    index
        .get(path)
        .is_some_and(|(_, is_interface)| *is_interface)
}

fn inherited_base<'s>(
    index: &TypeIndex<'s>,
    current: &[Seg<'s>],
    bases: &Bases<'s>,
) -> Option<Vec<Seg<'s>>> {
    let mut classes = bases
        .iter()
        .filter_map(|segs| resolve_type_path(index, current, segs))
        .filter(|path| !is_interface_path(index, path));
    let class = classes.next();
    if classes.next().is_some() {
        return None;
    }
    if let Some(class) = class {
        return Some(class);
    }
    let mut interfaces = bases
        .iter()
        .filter_map(|segs| resolve_type_path(index, current, segs))
        .filter(|path| is_interface_path(index, path));
    let interface = interfaces.next();
    if interfaces.next().is_some() {
        return None;
    }
    interface
}

fn resolve_inherited<'s>(
    registry: &Registry<'s>,
    index: &TypeIndex<'s>,
    context: &[Seg<'s>],
    type_end: usize,
    leaf: &str,
) -> Option<Pos> {
    if type_end == 0 {
        return None;
    }
    let mut current = context[..type_end].to_vec();
    for _ in 0..=index.len() {
        if let Some(pos) = lookup(registry, current.as_slice(), leaf) {
            return Some(pos);
        }
        let (bases, _) = index.get(current.as_slice())?;
        current = inherited_base(index, &current, bases)?;
    }
    None
}

fn push_namespace<'s>(cx: &Cx<'_, 's>, node: Node<'_>, path: &mut Vec<Seg<'s>>) -> usize {
    let Some(name) = child_by_field(node, "name").filter(|n| n.kind() != "preproc_if") else {
        return 0;
    };
    let before = path.len();
    for seg in text(cx, name).split('.') {
        if !seg.is_empty() {
            path.push((seg, 0));
        }
    }
    path.len() - before
}

fn push_type<'s>(cx: &Cx<'_, 's>, node: Node<'_>, path: &mut Vec<Seg<'s>>) -> usize {
    let Some(name) = child_by_field(node, "name").filter(|n| n.kind() == "identifier") else {
        return 0;
    };
    path.push((
        text(cx, name),
        list_count(node, "type_parameter_list", "type_parameter"),
    ));
    1
}

fn container_of(node: Node<'_>, fallback: Option<usize>) -> usize {
    let mut current = node.parent();
    while let Some(ancestor) = current {
        if matches!(ancestor.kind(), "block" | "switch_section") {
            return ancestor.id();
        }
        current = ancestor.parent();
    }
    fallback.unwrap_or(0)
}

fn is_direct_member(node: Node<'_>) -> bool {
    node.parent().is_some_and(|parent| {
        parent.parent().is_some_and(|grand| {
            is_type_kind(grand.kind())
                && child_by_field(grand, "body").is_some_and(|body| body.id() == parent.id())
        })
    })
}

fn fact_of<'s>(by_byte: &Declared<'s>, node: Node<'_>) -> Option<(Pos, &'s str)> {
    let ident = child_by_field(node, "name").and_then(ident_of)?;
    by_byte.get(&narrow(ident.start_byte())).copied()
}

fn collect<'s, 't>(
    cx: &Cx<'_, 's>,
    root: Node<'t>,
    by_byte: &Declared<'s>,
    names: &HashSet<&'s str>,
) -> Collected<'s, 't> {
    let mut owners: HashMap<u32, Owner<'s>> = HashMap::new();
    let mut methods: Vec<(Vec<Seg<'s>>, &'s str, Pos)> = Vec::new();
    let mut reads: Vec<Read<'s, 't>> = Vec::new();
    let mut types: TypeIndex<'s> = HashMap::new();
    let mut locals: HashMap<(usize, &'s str), Pos> = HashMap::new();
    let mut bare: Vec<Read<'s, 't>> = Vec::new();
    let mut path: Vec<Seg<'s>> = Vec::new();
    let mut scopes: Vec<usize> = Vec::new();
    let mut shadow_frames: Vec<(bool, Vec<&'s str>)> = Vec::new();
    let mut type_end = 0usize;
    let mut stack: Vec<(Node<'_>, bool, usize, bool, usize, bool)> =
        vec![(root, false, 0, false, 0, false)];
    while let Some((node, exit, pop_segs, pop_scope, saved_type_end, pop_shadow)) = stack.pop() {
        if exit {
            path.truncate(path.len().saturating_sub(pop_segs));
            if pop_scope {
                scopes.pop();
            }
            if pop_shadow {
                shadow_frames.pop();
            }
            type_end = saved_type_end;
            continue;
        }
        let restore_type_end = type_end;
        let kind = node.kind();
        let pushed = if kind == "compilation_unit" {
            match named_children(node)
                .into_iter()
                .find(|child| child.kind() == "file_scoped_namespace_declaration")
            {
                Some(ns) => push_namespace(cx, ns, &mut path),
                None => 0,
            }
        } else if kind == "namespace_declaration" {
            push_namespace(cx, node, &mut path)
        } else if kind == "file_scoped_namespace_declaration"
            && node
                .parent()
                .is_none_or(|parent| parent.kind() != "compilation_unit")
        {
            push_namespace(cx, node, &mut path);
            0
        } else if is_type_kind(kind) {
            let count = push_type(cx, node, &mut path);
            if count > 0 {
                type_end = path.len();
            }
            count
        } else {
            0
        };
        if is_type_kind(kind) && pushed > 0 {
            let entry = types.entry(path.clone()).or_default();
            for base in base_segs_of(cx, node) {
                if !entry.0.contains(&base) {
                    entry.0.push(base);
                }
            }
            if kind == "interface_declaration" {
                entry.1 = true;
            }
        }
        let scope = is_scope_kind(kind);
        if kind == "local_function_statement"
            && let Some((pos, name)) = fact_of(by_byte, node)
        {
            let container = container_of(node, scopes.last().copied());
            owners.insert(pos.byte, Owner::Local(container));
            let slot = locals.entry((container, name)).or_insert(pos);
            if pos.byte < slot.byte {
                *slot = pos;
            }
        }
        if scope {
            scopes.push(node.id());
        }
        let initial_shadow = shadow_frame(cx, kind, node);
        let pop_shadow = initial_shadow.is_some();
        if let Some(frame) = initial_shadow {
            shadow_frames.push(frame);
        }
        if kind == "local_declaration_statement"
            && node
                .parent()
                .is_some_and(|parent| matches!(parent.kind(), "block" | "switch_section"))
            && let Some((_, frame_names)) = shadow_frames
                .iter_mut()
                .rev()
                .find(|(is_block, _)| *is_block)
        {
            frame_names.extend(local_decl_names(cx, node));
        }
        if matches!(
            kind,
            "declaration_pattern" | "var_pattern" | "recursive_pattern" | "declaration_expression"
        ) && let Some((_, frame_names)) = shadow_frames.last_mut()
        {
            super::shadow::shadow_decl_names(cx, node, frame_names);
        }
        if kind == "method_declaration"
            && is_direct_member(node)
            && let Some((pos, name)) = fact_of(by_byte, node)
        {
            let explicit =
                first_named_child_matching(node, &["explicit_interface_specifier"]).is_some();
            let extension = is_extension(cx, node);
            owners.insert(
                pos.byte,
                if explicit {
                    Owner::SelfByte(pos.byte)
                } else if extension {
                    Owner::Extension(path.clone())
                } else {
                    Owner::Type(path.clone())
                },
            );
            if !explicit {
                methods.push((path.clone(), name, pos));
            }
        }
        if kind == "member_access_expression"
            && let Some(ident) = child_by_field(node, "name").and_then(ident_of)
            && names.contains(text(cx, ident))
            && value_use(cx, node)
        {
            let shadowed = child_by_field(node, "expression")
                .and_then(|receiver| root_name(cx, receiver))
                .is_some_and(|target| {
                    shadow_frames
                        .iter()
                        .any(|(_, frame_names)| frame_names.contains(&target))
                });
            reads.push((node, path.clone(), type_end, shadowed));
        }
        if kind == "identifier"
            && names.contains(text(cx, node))
            && !by_byte.contains_key(&narrow(node.start_byte()))
            && bare_value_use(cx, node)
        {
            let shadowed = shadow_frames
                .iter()
                .any(|(_, frame_names)| frame_names.contains(&text(cx, node)));
            bare.push((node, path.clone(), type_end, shadowed));
        }
        stack.push((node, true, pushed, scope, restore_type_end, pop_shadow));
        for index in (0..node.named_child_count()).rev() {
            if let Some(child) = node.named_child(narrow(index)) {
                stack.push((child, false, 0, false, 0, false));
            }
        }
    }
    Collected {
        owners,
        methods,
        reads,
        types,
        locals,
        bare,
    }
}

fn build_registry<'s>(methods: &[(Vec<Seg<'s>>, &'s str, Pos)]) -> Registry<'s> {
    let mut registry: Registry<'s> = HashMap::new();
    for (owner, name, pos) in methods {
        let entry = registry
            .entry(owner.clone())
            .or_default()
            .entry(name)
            .or_insert(*pos);
        if pos.byte < entry.byte {
            *entry = *pos;
        }
    }
    registry
}

fn escape_for<'s>(
    cx: &Cx<'_, 's>,
    registry: &Registry<'s>,
    index: &TypeIndex<'s>,
    access: Node<'_>,
    context: &[Seg<'s>],
    type_end: usize,
    shadowed: bool,
) -> Option<(u32, Pos)> {
    if !value_use(cx, access) {
        return None;
    }
    let ident = child_by_field(access, "name").and_then(ident_of)?;
    let leaf = text(cx, ident);
    let receiver = child_by_field(access, "expression")?;
    let declaration = if receiver.kind() == "this" {
        resolve_inherited(registry, index, context, type_end, leaf)?
    } else {
        let segs = chain_segments(cx, receiver)?;
        if segs.is_empty() || shadowed {
            return None;
        }
        resolve_path(registry, context, &segs, leaf)?
    };
    Some((narrow(ident.start_byte()), declaration))
}

fn bare_declaration<'s>(
    cx: &Cx<'_, 's>,
    registry: &Registry<'s>,
    index: &TypeIndex<'s>,
    locals: &HashMap<(usize, &'s str), Pos>,
    ident: Node<'_>,
    context: &[Seg<'s>],
    type_end: usize,
) -> Option<Pos> {
    let leaf = text(cx, ident);
    let mut scope = ident.parent();
    while let Some(ancestor) = scope {
        if let Some(pos) = locals.get(&(ancestor.id(), leaf)) {
            return Some(*pos);
        }
        scope = ancestor.parent();
    }
    resolve_inherited(registry, index, context, type_end, leaf)
}

fn escapes_for<'s>(
    cx: &Cx<'_, 's>,
    registry: &Registry<'s>,
    index: &TypeIndex<'s>,
    locals: &HashMap<(usize, &'s str), Pos>,
    reads: &[Read<'s, '_>],
    bare: &[Read<'s, '_>],
) -> HashMap<u32, FunctionBinding> {
    let mut escapes = HashMap::new();
    for &(access, ref context, type_end, shadowed) in reads {
        if let Some((byte, declaration)) =
            escape_for(cx, registry, index, access, context, type_end, shadowed)
        {
            escapes.entry(byte).or_insert(FunctionBinding {
                declaration,
                qualified: true,
            });
        }
    }
    for &(ident, ref context, type_end, shadowed) in bare {
        if shadowed {
            continue;
        }
        let Some(declaration) =
            bare_declaration(cx, registry, index, locals, ident, context, type_end)
        else {
            continue;
        };
        escapes
            .entry(narrow(ident.start_byte()))
            .or_insert(FunctionBinding {
                declaration,
                qualified: true,
            });
    }
    escapes
}

fn has_repeated(functions: &[Function<'_>]) -> bool {
    let mut seen = HashSet::new();
    functions
        .iter()
        .filter(|f| !f.in_test && !f.name.is_empty())
        .any(|f| !seen.insert(f.name))
}

fn binding_declaration<'s>(
    owner: &Owner<'s>,
    first: &HashMap<(Owner<'s>, &'s str), Pos>,
    escaped: &HashSet<Pos>,
    function: &Function<'s>,
) -> Option<Pos> {
    let declared = first.get(&(owner.clone(), function.name)).copied()?;
    if matches!(owner, Owner::Extension(_)) && !escaped.contains(&declared) {
        return Some(function.pos);
    }
    Some(declared)
}

fn with_declarations<'s>(
    functions: &[Function<'s>],
    owners: &HashMap<u32, Owner<'s>>,
    escapes: HashMap<u32, FunctionBinding>,
) -> FunctionSymbols<'s> {
    let owner_of = |f: &Function<'s>| {
        owners
            .get(&f.pos.byte)
            .cloned()
            .unwrap_or(Owner::SelfByte(f.pos.byte))
    };
    let mut first: HashMap<(Owner<'s>, &'s str), Pos> = HashMap::new();
    for f in functions.iter().filter(|f| !f.name.is_empty()) {
        let entry = first.entry((owner_of(f), f.name)).or_insert(f.pos);
        if f.pos.byte < entry.byte {
            *entry = f.pos;
        }
    }
    let escaped: HashSet<Pos> = escapes.values().map(|bound| bound.declaration).collect();
    let mut bindings = escapes;
    for f in functions.iter().filter(|f| !f.name.is_empty()) {
        if let Some(declaration) = binding_declaration(&owner_of(f), &first, &escaped, f) {
            bindings.entry(f.pos.byte).or_insert(FunctionBinding {
                declaration,
                qualified: false,
            });
        }
    }
    FunctionSymbols::Scoped(bindings)
}

pub(crate) fn function_symbols<'s>(
    cx: &Cx<'_, 's>,
    root: Node<'_>,
    functions: &[Function<'s>],
) -> FunctionSymbols<'s> {
    let by_byte: Declared<'s> = functions
        .iter()
        .map(|f| (f.pos.byte, (f.pos, f.name)))
        .collect();
    let names: HashSet<&'s str> = functions
        .iter()
        .filter(|f| !f.name.is_empty())
        .map(|f| f.name)
        .collect();
    if names.is_empty() {
        return FunctionSymbols::Lexical;
    }
    let Collected {
        owners,
        methods,
        reads,
        types,
        locals,
        bare,
    } = collect(cx, root, &by_byte, &names);
    let registry = build_registry(&methods);
    let escapes = escapes_for(cx, &registry, &types, &locals, &reads, &bare);
    if escapes.is_empty() && !has_repeated(functions) {
        return FunctionSymbols::Lexical;
    }
    with_declarations(functions, &owners, escapes)
}
