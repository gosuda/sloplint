use super::{Mark, WalkState};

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
}
