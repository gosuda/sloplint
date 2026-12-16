use tree_sitter::Node;

use super::{Mark, WalkState};
use crate::hooks::pos_of;
use crate::spec::Role;

impl WalkState<'_, '_, '_> {
    pub(super) fn score_first(&mut self) {
        let (index, nest, first) = match self.fn_stack.last_mut() {
            None => return,
            Some(frame) => {
                let nest = frame.nest;
                let first = nest > 0 && !frame.scored.last().copied().unwrap_or(true);
                if nest > 0
                    && let Some(slot) = frame.scored.last_mut()
                {
                    *slot = true;
                }
                (frame.index, nest, first)
            }
        };
        let delta = if nest == 0 {
            0
        } else if first {
            1 + nest
        } else {
            1
        };
        if delta > 0 {
            let function = &mut self.facts.functions[index];
            function.cognitive = function.cognitive.saturating_add(delta);
        }
    }

    pub(super) fn open_nest(&mut self, line: u32, mark: usize) {
        self.assert_mark_entered(mark);
        let Some(frame) = self.fn_stack.last_mut() else {
            return;
        };
        frame.nest += 1;
        frame.scored.push(false);
        frame.depth += 1;
        let (index, depth) = (frame.index, frame.depth);
        self.marks.push((mark, Mark::Nest));
        self.marks.push((mark, Mark::Depth));
        self.note_depth(index, depth, line);
    }

    pub(super) fn open_depth(&mut self, line: u32, mark: usize) {
        self.assert_mark_entered(mark);
        let Some(frame) = self.fn_stack.last_mut() else {
            return;
        };
        frame.depth += 1;
        let (index, depth) = (frame.index, frame.depth);
        self.marks.push((mark, Mark::Depth));
        self.note_depth(index, depth, line);
    }

    fn note_depth(&mut self, index: usize, depth: u32, line: u32) {
        let function = &mut self.facts.functions[index];
        if depth > function.max_depth {
            function.max_depth = depth;
            function.deepest_line = line;
        }
    }

    pub(super) fn bump_frames(&mut self, mark: usize) {
        self.assert_mark_entered(mark);
        let Some(frame) = self.fn_stack.last_mut() else {
            return;
        };
        frame.frames += 1;
        self.marks.push((mark, Mark::Frame));
    }

    pub(super) fn enter_flow(&mut self, role: Role, node: Node<'_>) {
        match role {
            Role::If => self.enter_if(node),
            Role::ElseIf => {}
            Role::Loop => self.enter_loop(node),
            Role::Match | Role::Ternary => self.enter_depth_only(node),
            Role::With => {}
            Role::Catch => self.enter_catch(node),
            _ => {}
        }
    }

    fn enter_if(&mut self, node: Node<'_>) {
        let redundant_else = self.hooks.redundant_else(node, &self.make_cx());
        self.facts.redundant_elses.extend(redundant_else);
        if !self.fn_stack.is_empty() {
            let hooks = self.hooks;
            if !hooks.is_else_if(node, self.visited_parent()) {
                let line = pos_of(node).line;
                self.score_first();
                self.open_nest(line, node.id());
            }
        }
        self.push_handler(node);
    }

    fn enter_loop(&mut self, node: Node<'_>) {
        if self.fn_stack.is_empty() {
            return;
        }
        let line = pos_of(node).line;
        self.score_first();
        self.open_nest(line, node.id());
        self.bump_frames(node.id());
    }

    fn enter_catch(&mut self, node: Node<'_>) {
        if !self.fn_stack.is_empty() {
            let line = pos_of(node).line;
            self.score_first();
            self.open_nest(line, node.id());
        }
        self.push_handler(node);
    }

    pub(super) fn enter_depth_only(&mut self, node: Node<'_>) {
        let hooks = self.hooks;
        if self.fn_stack.is_empty() || hooks.is_ternary_alternate(node, self.visited_parent()) {
            return;
        }
        let line = pos_of(node).line;
        self.open_depth(line, node.id());
    }
}
