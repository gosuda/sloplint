use sloplint_core::facts::{Param, Visibility};
use std::collections::HashMap;
use tree_sitter::Node;

use super::{
    C_DECLARATORS, defaulted_param, func_parts, has_static, inner, param, param_target,
    primitive_with_pointers, same_tokens, sole_call, span,
};
use crate::hooks::{
    Cx, FileSetKind, FunctionHead, any_named_child, child_by_field, find_named_child,
    named_children, only_named_child_matching, pos_of, preceding_comments, text,
};

pub(in crate::lang) fn head<'s>(cx: &Cx<'_, 's>, node: Node<'_>) -> Option<FunctionHead<'s>> {
    let body = child_by_field(node, "body")?;
    let mut cursor = node.walk();
    let mut headers = node
        .named_children(&mut cursor)
        .filter(|n| n.kind() == "guarded_function_header");
    let first = headers.next().unwrap_or(node);
    let (fd, id) = definition_parts(cx, first)?;
    let name = text(cx, id);
    let (doc, doc_pos) = preceding_comments(cx, node, &["comment"], &[]);
    let file_scope = file_scope(cx);
    let mut private =
        internal(cx, first) || (file_scope && internal_names(cx).binary_search(&name).is_ok());
    let (return_type, varied_type) = result_type(cx, first, fd);
    let mut arguments = Parameters::default();
    arguments.read(cx, fd, first);
    let mut forced = varied_type
        || arguments.varies
        || varies(cx, fd, "declarator", id)
        || any_named_child(first, storage_guard);
    for other in headers {
        private |= internal(cx, other);
        if !same_tokens(cx, first, other) {
            forced = true;
            let (declarator, _) = definition_parts(cx, other)?;
            arguments.alternatives(cx, child_by_field(declarator, "parameters")?);
        }
    }
    Some(FunctionHead {
        name,
        name_pos: pos_of(id),
        visibility: if private {
            Visibility::Private
        } else {
            Visibility::Exported
        },
        signature_forced: forced,
        entry_point: name == "main" && file_scope,
        in_test: false,
        is_overload: false,
        is_deprecated: false,
        is_decorated: false,
        is_trait_item: false,
        region: None,
        receiver: None,
        params: arguments.params,
        shadow_params: arguments.shadows,
        return_type,
        missing_annotations: Vec::new(),
        doc,
        doc_pos,
        sole_call: sole_call(body),
    })
}

fn definition_parts<'t>(cx: &Cx<'_, '_>, header: Node<'t>) -> Option<(Node<'t>, Node<'t>)> {
    let (fd, id) = func_parts(header)?;
    if let Some(outer) = fd.parent().filter(|p| p.kind() == "function_declarator") {
        return Some((outer, wrapped_name(cx, fd)?));
    }
    if child_by_field(fd, "declarator").is_some_and(|d| d.kind() == "parenthesized_declarator")
        && let Some(ty) = child_by_field(header, "type").filter(|n| n.kind() == "type_identifier")
        && macro_binding(cx, ty).is_some_and(|binding| binding.kind() == "preproc_function_def")
    {
        return None;
    }
    Some((fd, id))
}

fn wrapped_name<'t>(cx: &Cx<'_, '_>, inner: Node<'t>) -> Option<Node<'t>> {
    let id = child_by_field(inner, "declarator")?;
    let binding = macro_binding(cx, id)?;
    if binding.kind() != "preproc_def" || binding.parent() != cx.root() {
        return None;
    }
    parenthesized_name(cx, child_by_field(inner, "parameters")?)
}

fn parenthesized_name<'t>(cx: &Cx<'_, '_>, list: Node<'t>) -> Option<Node<'t>> {
    let child = only_named_child_matching(list, |c| !c.is_extra())?;
    let mut arm = if matches!(child.kind(), "preproc_if" | "preproc_ifdef") {
        child
    } else {
        list
    };
    let mut first = None;
    loop {
        let arg = only_named_child_matching(arm, |c| c.kind() == "parameter_declaration")?;
        let name = identity_operand(cx, arg)?;
        if first.is_some_and(|n| !same_tokens(cx, n, name)) {
            return None;
        }
        first.get_or_insert(name);
        if matches!(arm.kind(), "parameter_list" | "preproc_else") {
            return first;
        }
        arm = child_by_field(arm, "alternative")?;
    }
}

fn identity_operand<'t>(cx: &Cx<'_, '_>, mut arg: Node<'t>) -> Option<Node<'t>> {
    loop {
        let name = child_by_field(arg, "type").filter(|n| n.kind() == "type_identifier")?;
        if only_named_child_matching(arg, |n| !n.is_extra()).is_some() {
            return Some(name);
        }
        let wrapper = child_by_field(arg, "declarator")
            .filter(|n| n.kind() == "abstract_function_declarator")?;
        if arg.named_child_count() != 2 || wrapper.named_child_count() != 1 {
            return None;
        }
        let binding = macro_binding(cx, name)?;
        if !identity_macro(cx, binding) {
            return None;
        }
        let list = child_by_field(wrapper, "parameters")?;
        arg = only_named_child_matching(list, |n| !n.is_extra())
            .filter(|n| n.kind() == "parameter_declaration")?;
    }
}

fn identity_macro(cx: &Cx<'_, '_>, binding: Node<'_>) -> bool {
    if binding.kind() != "preproc_function_def" || binding.parent() != cx.root() {
        return false;
    }
    let Some(params) = child_by_field(binding, "parameters") else {
        return false;
    };
    let Some(parameter) = only_named_child_matching(params, |n| !n.is_extra()) else {
        return false;
    };
    parameter.kind() == "identifier"
        && params.child_count() == 3
        && child_by_field(binding, "value")
            .is_some_and(|v| text(cx, v).trim() == text(cx, parameter))
}

fn macro_binding<'t>(cx: &Cx<'t, '_>, id: Node<'_>) -> Option<Node<'t>> {
    let names = cx.file_names(FileSetKind::Type, || macro_names(cx));
    let name = text(cx, id);
    let cut = names.partition_point(|&key| {
        key < name
            || key == name
                && cx
                    .src
                    .substr_range(key)
                    .is_some_and(|r| r.end <= id.start_byte())
    });
    let binding = names[..cut].last().filter(|&&key| key == name)?;
    let span = cx.src.substr_range(binding)?;
    cx.root()?
        .named_descendant_for_byte_range(span.start, span.end)?
        .parent()
}

fn macro_names<'s>(cx: &Cx<'_, 's>) -> Vec<&'s str> {
    let mut names = Vec::new();
    let mut pending = cx.root().map(named_children).unwrap_or_default();
    while let Some(node) = pending.pop() {
        let key = match node.kind() {
            "preproc_def" | "preproc_function_def" => child_by_field(node, "name"),
            "preproc_call"
                if child_by_field(node, "directive")
                    .is_some_and(|d| text(cx, d).ends_with("undef")) =>
            {
                child_by_field(node, "argument")
            }
            "preproc_if" | "preproc_ifdef" | "preproc_elif" | "preproc_elifdef"
            | "preproc_else" => {
                pending.extend(named_children(node));
                continue;
            }
            _ => continue,
        };
        if let Some(key) = key {
            names.push(text(cx, key).trim());
        }
    }
    names.sort_unstable_by_key(|&name| (name, cx.src.substr_range(name).map(|r| r.start)));
    names
}

fn file_scope(cx: &Cx<'_, '_>) -> bool {
    !cx.ancestors().any(|n| {
        matches!(
            n.kind(),
            "function_definition" | "method_definition" | "block_literal"
        )
    })
}

fn result_type<'s>(cx: &Cx<'_, 's>, header: Node<'_>, fd: Node<'_>) -> (Option<&'s str>, bool) {
    if let Some(guard) = find_named_child(header, |n| n.kind() == "guarded_return_type") {
        let Some(ty) = child_by_field(guard, "type") else {
            return (None, true);
        };
        return (Some(text(cx, ty)), varies(cx, guard, "type", ty));
    }
    (
        child_by_field(header, "type").map(|ty| span(cx, ty, fd)),
        false,
    )
}

fn varies(cx: &Cx<'_, '_>, node: Node<'_>, field: &str, first: Node<'_>) -> bool {
    let mut cursor = node.walk();
    node.children_by_field_name(field, &mut cursor)
        .skip(1)
        .any(|other| !same_tokens(cx, first, other))
}

fn storage_guard(node: Node<'_>) -> bool {
    matches!(
        node.kind(),
        "guarded_storage" | "preproc_if" | "preproc_ifdef"
    )
}

fn internal(cx: &Cx<'_, '_>, node: Node<'_>) -> bool {
    if has_static(cx, node) {
        return true;
    }
    let mut cursor = node.walk();
    for guard in node
        .named_children(&mut cursor)
        .filter(|c| storage_guard(*c))
    {
        let mut arm = Some(guard);
        while let Some(branch) = arm {
            if has_static(cx, branch) {
                return true;
            }
            arm = child_by_field(branch, "alternative");
        }
    }
    false
}

/// A static prototype gives a subsequent file-scope definition internal linkage (C23 6.2.2p4-5).
fn internal_names<'a, 's>(cx: &'a Cx<'_, 's>) -> &'a [&'s str] {
    cx.file_names(FileSetKind::Module, || {
        let mut names = Vec::new();
        let mut pending = cx.root().map(named_children).unwrap_or_default();
        while let Some(node) = pending.pop() {
            match node.kind() {
                "declaration" if internal(cx, node) => {
                    let mut cursor = node.walk();
                    names.extend(
                        node.children_by_field_name("declarator", &mut cursor)
                            .filter_map(|d| declared_name(cx, d)),
                    );
                }
                "guarded_linkage"
                | "linkage_specification"
                | "declaration_list"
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

fn declared_name<'s>(cx: &Cx<'_, 's>, mut current: Node<'_>) -> Option<&'s str> {
    loop {
        match current.kind() {
            "identifier" => return Some(text(cx, current)),
            "function_declarator" => {
                if let Some(wrapper) = child_by_field(current, "declarator")
                    .filter(|d| d.kind() == "function_declarator")
                {
                    return wrapped_name(cx, wrapper).map(|name| text(cx, name));
                }
                if let Some(name) = before_trailing_modifier(cx, current) {
                    return Some(name);
                }
            }
            "macro_qualifier" => return qualified_name(cx, current),
            "init_declarator" => {}
            kind if !C_DECLARATORS.wrap.contains(&kind) => return None,
            _ => {}
        }
        current = inner(current)?;
    }
}

fn previous_syntax(mut node: Node<'_>) -> Option<Node<'_>> {
    loop {
        node = node.prev_named_sibling()?;
        if !node.is_extra() {
            return Some(node);
        }
    }
}

fn qualified_name<'s>(cx: &Cx<'_, 's>, node: Node<'_>) -> Option<&'s str> {
    let prefix = previous_syntax(node).filter(|n| n.kind() == "identifier")?;
    let binding = macro_binding(cx, prefix)?;
    if binding.kind() != "preproc_def"
        || binding.parent() != cx.root()
        || !any_named_child(node, |n| n.kind() == "macro_argument_list")
    {
        return None;
    }
    let id = find_named_child(node, |n| n.kind() == "identifier")?;
    macro_binding(cx, id).is_none().then(|| text(cx, id))
}

fn before_trailing_modifier<'s>(cx: &Cx<'_, 's>, fd: Node<'_>) -> Option<&'s str> {
    let previous = previous_syntax(fd)?;
    if previous.kind() != "macro_qualifier"
        || !any_named_child(previous, |n| n.kind() == "macro_argument_list")
    {
        return None;
    }
    let tail = child_by_field(fd, "declarator").filter(|n| n.kind() == "identifier")?;
    let binding = macro_binding(cx, tail)?;
    if binding.parent() != cx.root()
        || binding.kind() != "preproc_function_def"
        || child_by_field(binding, "value").is_some_and(|value| !annotation(text(cx, value)))
    {
        return None;
    }
    let name = find_named_child(previous, |n| n.kind() == "identifier")?;
    macro_binding(cx, name).is_none().then(|| text(cx, name))
}

fn annotation(value: &str) -> bool {
    let value = value.trim();
    (value.starts_with("[[") && value.ends_with("]]"))
        || ["__attribute__", "__attribute", "__declspec"]
            .iter()
            .any(|prefix| {
                value
                    .strip_prefix(prefix)
                    .is_some_and(|args| args.trim_start().starts_with('(') && args.ends_with(')'))
            })
}

fn primitive_pointer(base: &str, prefix: &str) -> Option<&'static str> {
    if prefix != "*" {
        return None;
    }
    Some(match base {
        "char" => "char *",
        "int" => "int *",
        "short" => "short *",
        "long" => "long *",
        "float" => "float *",
        "double" => "double *",
        "void" => "void *",
        "_Bool" => "_Bool *",
        _ => return None,
    })
}

#[derive(Default)]
struct Parameters<'s> {
    params: Vec<Param<'s>>,
    shadows: Vec<&'s str>,
    varies: bool,
}

impl<'s> Parameters<'s> {
    fn read(&mut self, cx: &Cx<'_, 's>, fd: Node<'_>, header: Node<'_>) {
        let Some(list) = child_by_field(fd, "parameters") else {
            return;
        };
        let mut positions = HashMap::new();
        let mut cursor = list.walk();
        for child in list.named_children(&mut cursor) {
            match child.kind() {
                "identifier" => {
                    let name = text(cx, child);
                    positions.insert(name, self.params.len());
                    self.params.push(defaulted_param(cx, child, name, None));
                    self.shadows.push(name);
                }
                "parameter_declaration" => self.push(cx, child),
                "guarded_parameter_tail" | "guarded_extra_parameters" => self.tail(cx, child),
                "preproc_if" | "preproc_ifdef" => {
                    self.varies = true;
                    self.alternatives(cx, child);
                }
                _ => {}
            }
        }
        if !positions.is_empty() {
            let mut cursor = header.walk();
            for decl in header
                .named_children(&mut cursor)
                .filter(|n| n.kind() == "declaration")
            {
                self.declared_types(cx, decl, &positions);
            }
        }
    }

    fn declared_types(
        &mut self,
        cx: &Cx<'_, 's>,
        decl: Node<'_>,
        positions: &HashMap<&str, usize>,
    ) {
        let Some(ty) = child_by_field(decl, "type") else {
            return;
        };
        let mut cursor = decl.walk();
        let mut first = None;
        for declarator in decl.children_by_field_name("declarator", &mut cursor) {
            let (Some(id), callable) = param_target(declarator, C_DECLARATORS.wrap) else {
                continue;
            };
            let name = text(cx, id);
            let Some(&index) = positions.get(name) else {
                continue;
            };
            let prefix = &cx.src[declarator.start_byte()..id.start_byte()];
            let (original, spelling) = *first.get_or_insert_with(|| (prefix, span(cx, ty, id)));
            let arg = &mut self.params[index];
            if callable {
                arg.ty = Some(text(cx, declarator));
                continue;
            }
            let base = text(cx, ty);
            arg.ty = if prefix.is_empty() {
                Some(base)
            } else if prefix.trim() == original.trim() {
                Some(spelling)
            } else {
                primitive_pointer(base, prefix.trim())
            };
            arg.primitive_kind =
                primitive_with_pointers(base, prefix.bytes().filter(|&b| b == b'*').count());
        }
    }

    fn push(&mut self, cx: &Cx<'_, 's>, node: Node<'_>) {
        if let Some(arg) = param(cx, node, &C_DECLARATORS) {
            if !arg.name.is_empty() {
                self.shadows.push(arg.name);
            }
            self.params.push(arg);
        }
    }

    fn tail(&mut self, cx: &Cx<'_, 's>, guard: Node<'_>) {
        let mut cursor = guard.walk();
        let mut arms = guard
            .named_children(&mut cursor)
            .filter(|n| matches!(n.kind(), "parameter_tail" | "extra_parameters"));
        let Some(first) = arms.next() else {
            self.varies = true;
            return;
        };
        for node in bindings(first) {
            self.push(cx, node);
        }
        for other in arms {
            if !same_tokens(cx, first, other) {
                self.varies = true;
                self.alternatives(cx, other);
            }
        }
    }

    fn alternatives(&mut self, cx: &Cx<'_, 's>, list: Node<'_>) {
        self.shadows
            .extend(bindings(list).filter_map(|p| parameter_name(cx, p)));
        let mut cursor = list.walk();
        self.shadows.extend(
            list.named_children(&mut cursor)
                .filter(|n| n.kind() == "identifier")
                .map(|id| text(cx, id)),
        );
    }
}

pub(in crate::lang) fn parameter_name<'s>(cx: &Cx<'_, 's>, node: Node<'_>) -> Option<&'s str> {
    let d = child_by_field(node, "declarator")?;
    super::param_target(d, C_DECLARATORS.wrap)
        .0
        .map(|name| text(cx, name))
}

pub(in crate::lang) fn bindings(list: Node<'_>) -> impl Iterator<Item = Node<'_>> {
    let mut cursor = list.walk();
    std::iter::successors(Some(list), move |node| {
        if matches!(
            node.kind(),
            "parameter_list"
                | "guarded_parameter_tail"
                | "guarded_extra_parameters"
                | "parameter_tail"
                | "extra_parameters"
                | "preproc_if"
                | "preproc_ifdef"
                | "preproc_elif"
                | "preproc_elifdef"
                | "preproc_else"
        ) && cursor.goto_first_child()
        {
            return Some(cursor.node());
        }
        while !cursor.goto_next_sibling() {
            if !cursor.goto_parent() {
                return None;
            }
        }
        Some(cursor.node())
    })
    .filter(|n| n.kind() == "parameter_declaration")
}
