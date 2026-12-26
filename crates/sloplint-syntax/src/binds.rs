use sloplint_core::facts::{MutBinding, Pos};
use sloplint_core::lang::Lang;

use crate::hooks::{ShadowKind, narrow};
use crate::shadow::{FrameDecl, MatchStep};
use crate::walk::WalkState;

impl<'s, 'a> WalkState<'s, 'a, '_> {
    pub(crate) fn bind_flow_targets(&mut self, node: tree_sitter::Node<'_>) {
        if self.collect_facts
            && !self.fn_stack.is_empty()
            && self.hooks.binds_flow_targets(node.kind())
        {
            self.collect_ambient(node);
            self.apply_bind(node);
        }
    }

    pub(crate) fn apply_match_step(&mut self, node: tree_sitter::Node<'_>) {
        if self.fn_stack.is_empty() {
            return;
        }
        match self.hooks.match_step(node, &self.make_cx()) {
            Some(MatchStep::Publish { holder, owner }) => self.publish_matched(node, holder, owner),
            Some(MatchStep::Close) => self.close_scope(self.depth.saturating_sub(1), node),
            None => {}
        }
    }

    /// Ends the bindings declared at `scope`, dating them to the end of `node`.
    pub(crate) fn close_scope(&mut self, scope: usize, node: tree_sitter::Node<'_>) {
        let end_line = narrow(node.end_position().row) + 1;
        if let Some(frame) = self.fn_stack.last_mut() {
            for binding in frame.release(scope) {
                let binding = &mut self.facts.bindings[binding];
                binding.end_line = end_line;
                let start = match &binding.visibility_bytes {
                    Some(range) => range.start,
                    None if self.lang.namespace() == Lang::JavaScript => narrow(node.start_byte()),
                    None => binding.pos.byte,
                };
                binding.visibility_bytes = Some(start..narrow(node.end_byte()));
            }
        }
    }

    /// Declares the binders of a pattern that just matched, so that neither the
    /// matched expression nor a failed alternative can see them.
    fn publish_matched(&mut self, node: tree_sitter::Node<'_>, holder_up: usize, owner_up: usize) {
        let hooks = self.hooks;
        let mut shadows = Vec::new();
        let mut names = Vec::new();
        {
            let cx = self.make_cx();
            let mut holder = node;
            for _ in 0..holder_up {
                let Some(parent) = cx.parent_of(holder) else {
                    return;
                };
                holder = parent;
            }
            hooks.shadow_names(holder, &cx, &mut shadows);
            hooks.decl_names(holder, &cx, &mut names);
        }
        let scope = self.depth.saturating_sub(owner_up);
        if let Some(frame) = self.fn_stack.last_mut() {
            for name in shadows {
                let order = frame.take_order();
                frame.shadow.register(name, scope, order);
                frame.only.register(name, scope, order);
            }
        }
        let first = self.facts.bindings.len();
        self.insert_decls(names, scope);
        let start = narrow(node.end_byte());
        for binding in &mut self.facts.bindings[first..] {
            binding.visibility_bytes = Some(start..u32::MAX);
        }
    }

    pub(crate) fn apply_write_roots(&mut self, node: tree_sitter::Node<'_>) {
        let hooks = self.hooks;
        let mut roots = Vec::new();
        {
            let cx = self.make_cx();
            hooks.write_roots(node, &cx, &mut roots);
        }
        for (name, pos) in roots {
            self.apply_write(name, pos);
        }
    }

    pub(crate) fn push_decls(&mut self, node: tree_sitter::Node<'_>) {
        let hooks = self.hooks;
        let mut names = Vec::new();
        let parent = {
            let cx = self.make_cx();
            hooks.decl_names(node, &cx, &mut names);
            hooks.decl_scope_parent(self.depth, node, &cx)
        };
        self.insert_decls(names, parent);
    }

    pub(crate) fn insert_decls(&mut self, names: Vec<(&'s str, Pos)>, parent: usize) {
        let at_frames = self.fn_stack.last().map_or(0, |frame| frame.frames);
        for (name, pos) in names {
            let index = self.facts.bindings.len();
            self.facts.bindings.push(MutBinding {
                name,
                pos,
                end_line: u32::MAX,
                visibility_bytes: None,
                last_write_line: pos.line,
                first_write_line: pos.line,
                write_lines: 0,
                loop_depth: 0,
            });
            if let Some(frame) = self.fn_stack.last_mut() {
                let order = frame.take_order();
                frame.decls.entry(name).or_default().push(FrameDecl {
                    binding: index,
                    frames_at_decl: at_frames,
                    scope: parent,
                    order,
                    read_only: false,
                });
                *frame.decl_scope_count.entry(parent).or_insert(0) += 1;
                frame.shadow.register(name, parent, order);
            }
        }
    }

    pub(crate) fn apply_bind(&mut self, node: tree_sitter::Node<'_>) {
        let hooks = self.hooks;
        let mut names = Vec::new();
        {
            let cx = self.make_cx();
            hooks.decl_names(node, &cx, &mut names);
        }
        let parent = {
            let cx = self.make_cx();
            self.hooks.decl_scope_parent(self.depth, node, &cx)
        };
        let mut roots = Vec::new();
        {
            let cx = self.make_cx();
            self.hooks.write_roots(node, &cx, &mut roots);
        }
        let mut events: Vec<(&str, Pos, bool)> = names
            .into_iter()
            .map(|(name, pos)| (name, pos, true))
            .chain(roots.into_iter().map(|(name, pos)| (name, pos, false)))
            .collect();
        events.sort_by_key(|(_, pos, declaration)| (pos.byte, !declaration));
        for (name, pos, declaration) in events {
            if declaration {
                self.write_or_declare(name, pos, parent);
            } else {
                self.apply_write(name, pos);
            }
        }
    }

    fn write_or_declare(&mut self, name: &'s str, pos: Pos, parent: usize) -> bool {
        // `block_scoped_decls`, not `block_scoped_binds`: scope ids are
        // meaningful whenever decls end with their block, even for languages
        // (JS/TS `var`, C-family) whose writes bind function-wide. A new decl
        // in a different scope must not reuse an existing binding.
        let binds_scoped = self.hooks.block_scoped_decls();
        let existing = self
            .fn_stack
            .last()
            .and_then(|frame| frame.decls.get(name))
            .and_then(|stack| stack.last())
            .map(|decl| (decl.binding, decl.frames_at_decl, decl.scope));
        if let Some((binding, frames_at_decl, scope)) = existing
            && !(binds_scoped && scope != parent)
        {
            let depth = self
                .fn_stack
                .last()
                .map_or(0, |frame| frame.frames.saturating_sub(frames_at_decl));
            self.record_write(binding, depth, pos);
            return false;
        }
        if binds_scoped
            && self
                .fn_stack
                .last()
                .is_some_and(|frame| frame.params.contains(name) && parent == frame.top)
        {
            return false;
        }
        let Some(frame) = self.fn_stack.last_mut() else {
            return false;
        };
        let index = self.facts.bindings.len();
        self.facts.bindings.push(MutBinding {
            name,
            pos,
            end_line: u32::MAX,
            visibility_bytes: None,
            last_write_line: pos.line,
            first_write_line: pos.line,
            write_lines: 0,
            loop_depth: 0,
        });
        let at_frames = frame.frames;
        let scoped = self.hooks.shadow_filter() == ShadowKind::DeclsAndBinds;
        let order = frame.take_order();
        frame.decls.entry(name).or_default().push(FrameDecl {
            binding: index,
            frames_at_decl: at_frames,
            scope: parent,
            order,
            read_only: false,
        });
        *frame.decl_scope_count.entry(parent).or_insert(0) += 1;
        if scoped {
            frame.shadow.register(name, parent, order);
        }
        true
    }

    fn apply_write(&mut self, name: &str, pos: Pos) {
        let mut target = None;
        for frame in self.fn_stack.iter().rev() {
            if frame.only.top_entry(name).is_some_and(|entry| {
                frame
                    .decls
                    .get(name)
                    .and_then(|stack| stack.last())
                    .is_none_or(|decl| {
                        entry.scope > decl.scope
                            || entry.scope == decl.scope && entry.order > decl.order
                    })
            }) {
                return;
            }
            if let Some(decl) = frame.decls.get(name).and_then(|stack| stack.last()) {
                if decl.read_only {
                    return;
                }
                target = Some((
                    decl.binding,
                    frame.frames.saturating_sub(decl.frames_at_decl),
                ));
                break;
            }
            if frame.params.contains(name) {
                break;
            }
        }
        if let Some((binding, depth)) = target {
            self.record_write(binding, depth, pos);
        }
    }

    fn record_write(&mut self, binding: usize, depth: u32, pos: Pos) {
        let record = &mut self.facts.bindings[binding];
        let prev = record.last_write_line;
        record.last_write_line = prev.max(pos.line);
        if record.write_lines == 0 {
            record.first_write_line = pos.line;
            record.write_lines = 1;
        } else if pos.line > prev {
            record.write_lines += 1;
        }
        record.loop_depth = record.loop_depth.max(depth);
    }
}
