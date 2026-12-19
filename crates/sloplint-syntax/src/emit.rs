use std::collections::{HashMap, HashSet};

use sloplint_core::facts::{
    Ambient, AmbientKind, BodyComment, Call, ClosureScope, DynamicSymbol, Function, Pos,
};
use sloplint_core::lang::Lang;
use sloplint_core::role::{CodeRole, RoleRegion};

use crate::hooks::{
    Container, FunctionHead, ShadowKind, is_directive_segment, narrow, pos_of, slice,
};
use crate::shadow::{FnFrame, Mark, ScopedShadow};
use crate::spec::Role;
use crate::walk::WalkState;

impl<'s, 'a> WalkState<'s, 'a, '_> {
    pub(crate) fn enter_typedef(&mut self, node: tree_sitter::Node<'_>) {
        let hooks = self.hooks;
        let head = {
            let cx = self.make_cx();
            hooks.typedef(node, &cx)
        };
        let Some(head) = head else {
            return;
        };
        if let Some(def) = head.def {
            self.facts.types.push(def);
        }
        self.facts.impls.extend(head.impls);
        if let Some(container) = head.container {
            self.push_container(node.id(), container);
        }
    }

    pub(crate) fn enter_impl(&mut self, node: tree_sitter::Node<'_>) {
        let hooks = self.hooks;
        let head = {
            let cx = self.make_cx();
            hooks.typedef(node, &cx)
        };
        let mut contained = false;
        if let Some(head) = head {
            self.facts.impls.extend(head.impls);
            if let Some(container) = head.container {
                self.push_container(node.id(), container);
                contained = true;
            }
        }
        if !contained {
            let container = {
                let cx = self.make_cx();
                hooks.container(node, &cx)
            };
            if let Some(container) = container {
                self.push_container(node.id(), container);
            }
        }
    }

    pub(crate) fn enter_module(&mut self, node: tree_sitter::Node<'_>) {
        let hooks = self.hooks;
        let (container, region, leading) = {
            let cx = self.make_cx();
            (
                hooks.container(node, &cx),
                hooks.module_region(node, &cx),
                hooks.module_leading(node, &cx),
            )
        };
        if let Some(container) = container {
            self.push_container(node.id(), container);
        }
        if let Some(role) = region {
            self.push_region(attributed_region(node, leading, role));
        }
    }

    pub(crate) fn enter_match_arm(&mut self, node: tree_sitter::Node<'_>) {
        let hooks = self.hooks;
        let arm = {
            let cx = self.make_cx();
            hooks.match_arm(node, &cx)
        };
        if let Some(arm) = arm {
            self.facts.wildcard_arms.push(arm);
        }
        self.push_handler(node);
    }

    fn push_function(
        &mut self,
        node: tree_sitter::Node<'_>,
        head: FunctionHead<'s>,
        body: Option<tree_sitter::Node<'_>>,
        role: Role,
    ) {
        let body_start = body
            .or_else(|| {
                node.named_children(&mut node.walk()).find(|child| {
                    matches!(
                        child.kind(),
                        "script_block"
                            | "compound_statement"
                            | "block_statement"
                            | "block"
                            | "block_expression"
                    )
                })
            })
            .map(
                |body| match Self::first_named_of_kind(body, "param_block") {
                    // A PowerShell `param()` block sits inside the script block.
                    Some(params) => params.end_byte(),
                    // Python puts a comment above the first statement outside the block.
                    None => Self::head_end(node, body),
                },
            )
            .or_else(|| {
                // Kotlin and Swift lambdas have no body node.
                (role == Role::Closure).then(|| {
                    node.children(&mut node.walk())
                        .find(|child| matches!(child.kind(), "->" | "=>" | "in"))
                        .map_or(node.start_byte(), |arrow| arrow.end_byte())
                })
            });
        let untyped_throws = {
            let cx = self.make_cx();
            self.hooks.untyped_throws(node, &cx)
        };
        let index = self.facts.functions.len();
        let mut params: HashSet<&'s str> = head
            .params
            .iter()
            .map(|param| param.name)
            .filter(|name| !name.is_empty())
            .collect();
        params.extend(
            head.shadow_params
                .iter()
                .copied()
                .filter(|name| !name.is_empty()),
        );
        let is_method = self.method_depth > 0 || {
            let cx = self.make_cx();
            matches!(
                self.hooks.container(node, &cx),
                Some(Container::Impl { .. } | Container::Trait { .. } | Container::Class { .. })
            )
        };
        let in_test = head.in_test
            || matches!(head.region, Some(region) if matches!(region.role, CodeRole::Test | CodeRole::Bench));
        self.facts.functions.push(Function {
            name: head.name,
            body_start_byte: body.map_or(head.name_pos.byte, |body| narrow(body.start_byte())),
            end_byte: narrow(node.end_byte()),
            shadow_params: head.shadow_params,
            pos: head.name_pos,
            end_line: narrow(node.end_position().row) + 1,
            doc: head.doc,
            doc_pos: head.doc_pos,
            visibility: head.visibility,
            signature_forced: head.signature_forced,
            entry_point: head.entry_point,
            in_test,
            is_overload: head.is_overload,
            is_deprecated: head.is_deprecated,
            is_decorated: head.is_decorated,
            is_trait_item: head.is_trait_item,
            is_method,
            receiver: head.receiver,
            params: head.params,
            return_type: head.return_type,
            untyped_throws,
            missing_annotations: head.missing_annotations,
            cognitive: 0,
            max_depth: 0,
            deepest_line: 0,
            has_value_return: false,
            sole_call: None,
        });
        if let Some(region) = head.region {
            self.push_region(region);
        }
        self.fn_stack.push(FnFrame {
            index,
            nest: 0,
            depth: 0,
            frames: 0,
            decls: HashMap::new(),
            decl_scope_count: HashMap::new(),
            shadow: ScopedShadow::new(),
            only: ScopedShadow::new(),
            top: self.depth.saturating_add(2),
            closure_base: self.closure_depth,
            forked_base: self.forked_depth,
            rebound: Default::default(),
            params,
            sole_call: head.sole_call,
            scored: vec![false],
            block_scoped: self.hooks.block_scoped_decls(),
            body_start,
        });
        self.assert_mark_entered(node.id());
        self.marks.push((node.id(), Mark::Fn));
    }

    pub(crate) fn forked_in_frame(&self) -> u32 {
        let base = self.fn_stack.last().map_or(0, |frame| frame.forked_base);
        self.forked_depth.saturating_sub(base)
    }

    pub(crate) fn push_call(&mut self, node: tree_sitter::Node<'_>) {
        let hooks = self.hooks;
        let head = {
            let cx = self.make_cx();
            hooks.call(node, &cx)
        };
        let Some(head) = head else {
            return;
        };
        let index = self.facts.calls.len();
        if let Some((frame, outer)) = self.fn_stack.split_last()
            && frame.sole_call == Some(node.id())
        {
            let function = &mut self.facts.functions[frame.index];
            function.sole_call = Some(narrow(index));
            if let Some(root) = head.callee_root
                && !matches!(
                    self.lang,
                    Lang::Rust | Lang::Ruby | Lang::Php | Lang::Odin | Lang::Zig
                )
                && outer
                    .iter()
                    .rev()
                    .any(|parent| parent.params.contains(root))
                && !frame.params.contains(root)
            {
                function.shadow_params.push(root);
            }
        }
        self.facts.calls.push(Call {
            pos: pos_of(node),
            callee: head.callee,
            kind: head.kind,
            callee_root: head.callee_root,
            is_simple_path: head.is_simple_path,
            initializes_binding: head.initializes_binding,
            args: head.args,
        });
    }

    pub(crate) fn push_imports(&mut self, node: tree_sitter::Node<'_>) {
        let hooks = self.hooks;
        let mut imports = Vec::new();
        {
            let cx = self.make_cx();
            hooks.imports(node, &cx, &mut imports);
        }
        self.facts.imports.extend(imports);
    }

    pub(crate) fn push_assertion(&mut self, node: tree_sitter::Node<'_>) {
        let hooks = self.hooks;
        let assertion = {
            let cx = self.make_cx();
            hooks.assertion(node, &cx)
        };
        if let Some(assertion) = assertion {
            self.facts.assertions.push(assertion);
        }
    }

    pub(crate) fn push_dynamic(&mut self, node: tree_sitter::Node<'_>) {
        let hooks = self.hooks;
        let what = {
            let cx = self.make_cx();
            hooks.dynamic(node, &cx)
        };
        if let Some(what) = what {
            self.facts.dynamic_symbols.push(DynamicSymbol {
                pos: pos_of(node),
                what,
            });
        }
    }

    pub(crate) fn push_struct_lit(&mut self, node: tree_sitter::Node<'_>) {
        let hooks = self.hooks;
        let copy = {
            let cx = self.make_cx();
            hooks.struct_lit(node, &cx)
        };
        if let Some(copy) = copy {
            self.facts.field_copies.push(copy);
        }
    }

    pub(crate) fn push_handler(&mut self, node: tree_sitter::Node<'_>) {
        let hooks = self.hooks;
        let handler = {
            let cx = self.make_cx();
            hooks.handler(node, &cx)
        };
        if let Some(handler) = handler {
            self.facts.handlers.push(handler);
        }
    }

    pub(crate) fn collect_ambient(&mut self, node: tree_sitter::Node<'_>) {
        let hooks = self.hooks;
        let owner = self.fn_stack.last().map(|frame| narrow(frame.index));
        let mut found = Vec::new();
        {
            let cx = self.make_cx();
            hooks.ambient(node, &cx, owner.is_some(), &mut found);
        }
        self.record_rebinding(node, &found);
        for (kind, name, pos) in found {
            if kind == AmbientKind::GlobalWrite
                && owner.is_some()
                && hooks.shadow_filter() != ShadowKind::None
                && !name.contains('.')
                && self.is_shadowed(name, hooks.shadow_filter())
            {
                continue;
            }
            self.facts.ambient.push(Ambient {
                pos,
                kind,
                name,
                in_function: owner,
            });
        }
    }

    fn record_rebinding(
        &mut self,
        node: tree_sitter::Node<'_>,
        found: &[(AmbientKind, &'s str, Pos)],
    ) {
        if !matches!(
            node.kind(),
            "global_statement" | "nonlocal_statement" | "global_declaration"
        ) {
            return;
        }
        let Some(frame) = self.fn_stack.last_mut() else {
            return;
        };
        for (kind, name, _) in found {
            if *kind == AmbientKind::GlobalWrite {
                frame.rebound.insert(*name);
            }
        }
    }

    fn is_shadowed(&self, name: &str, mode: ShadowKind) -> bool {
        let mut declared = false;
        for frame in &self.fn_stack {
            if frame.rebound.contains(name) {
                return false;
            }
            let live = match mode {
                ShadowKind::None => false,
                _ => frame.shadow.contains(name),
            };
            if live || frame.params.contains(name) {
                declared = true;
            }
        }
        declared
    }

    fn push_container(&mut self, mark: usize, container: Container) {
        if matches!(
            container,
            Container::Impl { .. } | Container::Trait { .. } | Container::Class { .. }
        ) {
            self.method_depth += 1;
        }
        self.containers.push(container);
        self.assert_mark_entered(mark);
        self.marks.push((mark, Mark::Container));
    }

    pub(crate) fn on_comment(&mut self, node: tree_sitter::Node<'_>) {
        self.push_body_comment(node);
        let comments = {
            let cx = self.make_cx();
            self.hooks.comment_texts(node, &cx)
        };
        for comment in comments {
            if is_directive_segment(comment.text, comment.enclosing) {
                self.comments.push(comment);
            }
        }
    }

    fn in_nested_signature(&self, body_start: usize) -> bool {
        self.make_cx()
            .ancestors()
            .take_while(|ancestor| ancestor.start_byte() >= body_start)
            .any(|ancestor| {
                matches!(
                    ancestor.kind(),
                    "formal_parameters"
                        | "parameters"
                        | "parameter_list"
                        | "type_parameters"
                        | "type_parameter_list"
                        | "function_value_parameters"
                        | "lambda_parameters"
                        | "function_type"
                        | "function_signature"
                        | "method_signature"
                        | "call_signature"
                        | "construct_signature"
                )
            })
    }

    fn push_body_comment(&mut self, node: tree_sitter::Node<'_>) {
        let Some(frame) = self.fn_stack.last().filter(|_| self.collect_facts) else {
            return;
        };
        let Some(body_start) = frame.body_start else {
            return;
        };
        let start = node.start_byte();
        if start < body_start || self.in_nested_signature(body_start) {
            return;
        }
        let line_start = slice(self.src, 0, start).rfind('\n').map_or(0, |i| i + 1);
        if !slice(self.src, line_start, start).trim().is_empty() {
            return;
        }
        let end = node.end_position();
        self.facts.body_comments.push(BodyComment {
            pos: pos_of(node),
            end_line: narrow(end.row) + u32::from(end.column > 0),
            text: slice(self.src, start, node.end_byte()),
            function: narrow(frame.index),
        });
    }

    /// Emits directive comments inside a skipped subtree: `skip_subtree`
    /// keeps the cursor from descending, but suppression markers buried
    /// there must still register.
    pub(crate) fn emit_comments_in(&mut self, node: tree_sitter::Node<'_>) {
        let mut stack = vec![node];
        while let Some(n) = stack.pop() {
            if self.spec.role_for(n.kind_id()) == Role::Comment {
                self.on_comment(n);
            }
            let mut kids: Vec<_> = n.children(&mut n.walk()).collect();
            kids.reverse();
            stack.extend(kids);
        }
    }
}

impl<'s, 'a> WalkState<'s, 'a, '_> {
    pub(crate) fn enter_function_like(&mut self, role: Role, node: tree_sitter::Node<'_>) {
        let hooks = self.hooks;
        let head = if role == Role::Function {
            let cx = self.make_cx();
            hooks.function(node, &cx)
        } else {
            let parent = self.visited_parent();
            let cx = self.make_cx();
            hooks.closure_as_function(node, parent, &cx)
        };
        if role == Role::Closure && head.is_none() {
            self.closure_depth += 1;
            self.marks.push((node.id(), Mark::Closure));
            self.shadow_closure_params(node);
        }
        if let Some(head) = head {
            let body = node
                .child_by_field_name("body")
                .or_else(|| Self::first_named_of_kind(node, "function_body"));
            self.push_function(node, head, body, role);
            if let Some(body) = body {
                let inner = if body.kind() == "function_body" {
                    body.named_child(0)
                } else {
                    Some(body)
                };
                if self.body_marks_value(inner) {
                    self.mark_value_return(self.closure_depth);
                }
            }
        } else if role == Role::Function {
            self.push_imports(node);
        }
    }

    fn body_marks_value(&self, inner: Option<tree_sitter::Node<'_>>) -> bool {
        let Some(inner) = inner else {
            return false;
        };
        if !matches!(
            inner.kind(),
            "statement_block" | "block" | "indented_block" | "compound_statement"
        ) {
            return true;
        }
        if self.lang != Lang::Scala {
            return false;
        }
        let cx = self.make_cx();
        crate::lang::scala::block_tails_value(&cx, inner)
    }

    fn shadow_closure_params(&mut self, node: tree_sitter::Node<'_>) {
        let mut names = Vec::new();
        self.hooks.shadow_names(node, &self.make_cx(), &mut names);
        if names.is_empty() {
            return;
        }
        if let Some(frame) = self.fn_stack.last_mut() {
            for &name in &names {
                frame.shadow.register(name, self.depth);
                frame.only.register(name, self.depth);
            }
        }
        self.facts.closure_scopes.push(ClosureScope {
            start: pos_of(node),
            end: Pos {
                line: narrow(node.end_position().row) + 1,
                byte: narrow(node.end_byte()),
            },
            names,
        });
    }

    /// `prev_sibling` would rescan from the root on every call.
    fn head_end(node: tree_sitter::Node<'_>, body: tree_sitter::Node<'_>) -> usize {
        node.children(&mut node.walk())
            .take_while(|child| child.id() != body.id())
            .filter(|child| !child.is_extra())
            .last()
            .map_or(body.start_byte(), |prev| prev.end_byte())
    }

    fn first_named_of_kind<'n>(
        node: tree_sitter::Node<'n>,
        kind: &str,
    ) -> Option<tree_sitter::Node<'n>> {
        node.children(&mut node.walk())
            .find(|child| child.kind() == kind)
    }

    pub(crate) fn enter_return(&mut self, role: Role, node: tree_sitter::Node<'_>) {
        if role != Role::Yield && node.named_child_count() == 0 {
            return;
        }
        self.mark_value_return(self.closure_depth);
    }

    fn mark_value_return(&mut self, depth: u32) {
        let Some(frame) = self.fn_stack.last_mut() else {
            return;
        };
        if frame.closure_base == depth {
            self.facts.functions[frame.index].has_value_return = true;
        }
    }
}

pub(crate) fn region_of(n: tree_sitter::Node<'_>, role: CodeRole) -> RoleRegion {
    RoleRegion {
        start_line: narrow(n.start_position().row) + 1,
        end_line: narrow(n.end_position().row) + 1,
        role,
    }
}
pub(crate) fn attributed_region(
    item: tree_sitter::Node<'_>,
    leading: Option<tree_sitter::Node<'_>>,
    role: CodeRole,
) -> RoleRegion {
    let mut start = item.start_position().row;
    if let Some(extra) = leading {
        start = start.min(extra.start_position().row);
    }
    RoleRegion {
        start_line: narrow(start) + 1,
        end_line: narrow(item.end_position().row) + 1,
        role,
    }
}
