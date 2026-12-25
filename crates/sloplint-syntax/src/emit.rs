mod comments;

use std::collections::{HashMap, HashSet};

use sloplint_core::facts::{
    Ambient, AmbientKind, Call, ClosureScope, DynamicSymbol, Function, Pos,
};
use sloplint_core::lang::Lang;
use sloplint_core::role::{CodeRole, RoleRegion};

use crate::hooks::{Container, FunctionHead, ShadowKind, is_directive_segment, narrow, pos_of};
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
            self.push_region(attributed_region(self.src, node, leading, role));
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
            .or_else(|| match (self.lang, node.kind()) {
                (Lang::Tlaplus, "operator_definition" | "function_definition") => {
                    node.child_by_field_name("definition")
                }
                _ => None,
            })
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
                if self.lang == Lang::Racket {
                    crate::lang::racket::comment_body_start(&self.make_cx(), node)
                } else {
                    None
                }
            })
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
        self.collect_directives(node);
    }

    fn collect_directives(&mut self, node: tree_sitter::Node<'_>) {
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

    /// Emits directive comments inside a skipped subtree: `skip_subtree`
    /// keeps the cursor from descending, but suppression markers buried
    /// there must still register.
    pub(crate) fn emit_comments_in(&mut self, node: tree_sitter::Node<'_>) {
        let mut stack = vec![node];
        while let Some(n) = stack.pop() {
            if self.spec.role_for(n.kind_id()) == Role::Comment {
                self.collect_directives(n);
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

/// Columns here are tree-sitter's byte columns until
/// [`WalkState::push_region`] stores them as character columns.
pub(crate) fn region_of(_src: &str, n: tree_sitter::Node<'_>, role: CodeRole) -> RoleRegion {
    let start = n.start_position();
    let end = n.end_position();
    RoleRegion {
        start_line: narrow(start.row) + 1,
        start_column: narrow(start.column),
        end_line: narrow(end.row) + 1,
        end_column: narrow(end.column),
        role,
    }
}
pub(crate) fn attributed_region(
    src: &str,
    item: tree_sitter::Node<'_>,
    leading: Option<tree_sitter::Node<'_>>,
    role: CodeRole,
) -> RoleRegion {
    let mut region = region_of(src, item, role);
    if let Some(node) = leading {
        let start = node.start_position().min(item.start_position());
        region.start_line = narrow(start.row) + 1;
        region.start_column = narrow(start.column);
    }
    region
}

const BLOCK: usize = 32;

/// Turns one source's byte columns into the one-based character columns that
/// findings carry, so Unicode before an item cannot move its finding into or out
/// of the item's span. Many regions can share a line, so a long prefix is counted
/// once and then looked up. Every call on one value must pass the same `src`.
#[derive(Default)]
pub(crate) struct Columns {
    /// `marks[i]` counts the characters in the first `(i + 1) * BLOCK` bytes.
    marks: Vec<usize>,
}

impl Columns {
    pub(crate) fn characters(
        &mut self,
        src: &str,
        line_starts: &[u32],
        region: RoleRegion,
    ) -> RoleRegion {
        let mut column = |line: u32, byte_column: u32| {
            let line_start = line_starts[line as usize - 1] as usize;
            self.column(src, line_start, byte_column as usize)
        };
        RoleRegion {
            start_column: column(region.start_line, region.start_column),
            end_column: column(region.end_line, region.end_column),
            ..region
        }
    }

    fn column(&mut self, src: &str, line_start: usize, byte_column: usize) -> u32 {
        let byte = line_start + byte_column;
        let chars = match src.get(line_start..byte) {
            Some(prefix) if prefix.len() <= BLOCK => chars_starting_in(prefix.as_bytes()),
            Some(_) => self.chars_before(src, byte) - self.chars_before(src, line_start),
            None => byte_column,
        };
        u32::try_from(chars.saturating_add(1)).unwrap_or(u32::MAX)
    }

    fn chars_before(&mut self, src: &str, byte: usize) -> usize {
        let bytes = src.as_bytes();
        let block = byte / BLOCK;
        while self.marks.len() < block {
            let from = self.marks.len() * BLOCK;
            let seen = self.marks.last().copied().unwrap_or(0);
            self.marks
                .push(seen + chars_starting_in(&bytes[from..from + BLOCK]));
        }
        let seen = block.checked_sub(1).map_or(0, |last| self.marks[last]);
        seen + chars_starting_in(&bytes[block * BLOCK..byte])
    }
}

fn chars_starting_in(bytes: &[u8]) -> usize {
    #[cfg(test)]
    COLUMN_SCAN.set(COLUMN_SCAN.get() + bytes.len());
    bytes.iter().filter(|&&byte| byte & 0xC0 != 0x80).count()
}

#[cfg(test)]
thread_local! {
    static COLUMN_SCAN: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
mod tests {
    use sloplint_core::lang::Lang;
    use sloplint_core::role::CodeRole;

    use super::{COLUMN_SCAN, Columns};
    use crate::{CustomRules, FileInput, Parsers, analyze};

    #[test]
    fn many_regions_on_one_line_do_not_rescan_the_prefix() {
        let call = "test(\x27é\x27,()=>{})";
        let source = format!("/*é*/ {}", format!("{call}; ").repeat(400));
        let custom = CustomRules::compile(&[]).expect("empty custom rules compile");
        let input = FileInput {
            lang: Lang::TypeScript,
            path: "compact.test.ts",
            source: &source,
            role: CodeRole::Test,
        };
        COLUMN_SCAN.set(0);
        let analysis = analyze(&mut Parsers::new(), &input, &custom);
        let scanned = COLUMN_SCAN.get();

        let columns: Vec<(u32, u32)> = analysis
            .facts
            .regions
            .iter()
            .map(|region| (region.start_column, region.end_column))
            .collect();
        let width = u32::try_from(call.chars().count()).unwrap();
        let expected: Vec<(u32, u32)> = source
            .match_indices(call)
            .map(|(at, _)| {
                let start = u32::try_from(source[..at].chars().count()).unwrap() + 1;
                (start, start + width)
            })
            .collect();
        assert_eq!(columns, expected);
        assert!(
            scanned <= 4 * source.len(),
            "scanned {scanned} bytes for a {}-byte line with {} regions",
            source.len(),
            expected.len()
        );
    }

    #[test]
    fn indexed_columns_match_counting_each_prefix() {
        let long = "a é 한 🎉 ".repeat(20);
        let source = format!("{long}\r\n\nshort é\n{long}é");
        let mut columns = Columns::default();
        for byte in (0..=source.len()).chain((0..=source.len()).rev()) {
            let line_start = source.as_bytes()[..byte]
                .iter()
                .rposition(|&b| b == b'\n')
                .map_or(0, |newline| newline + 1);
            let chars = source
                .get(line_start..byte)
                .map_or(byte - line_start, |prefix| prefix.chars().count());
            assert_eq!(
                columns.column(&source, line_start, byte - line_start),
                u32::try_from(chars + 1).unwrap(),
                "byte {byte}"
            );
        }
    }

    #[test]
    fn unicode_before_an_item_keeps_its_character_columns() {
        let custom = CustomRules::compile(&[]).expect("empty custom rules compile");
        let bounds = |lang, path, source: &str| -> Vec<(u32, u32, u32, u32)> {
            let input = FileInput {
                lang,
                path,
                source,
                role: CodeRole::Test,
            };
            analyze(&mut Parsers::new(), &input, &custom)
                .facts
                .regions
                .iter()
                .map(|r| (r.start_line, r.start_column, r.end_line, r.end_column))
                .collect()
        };
        let script = "/* é 한 🎉 */ describe('ß', () => { test('é', () => {}); it('한글 이름을 길게 쓴다', () => {\r\n  /* ñ */ test('x', () => {}); }); }); /* ü */ test('y', () => {});\r\n";
        assert_eq!(
            bounds(Lang::TypeScript, "a.test.ts", script),
            [
                (1, 13, 2, 38),
                (1, 35, 1, 54),
                (1, 56, 2, 34),
                (2, 11, 2, 30),
                (2, 48, 2, 67),
            ]
        );
        let rust = "mod m {\n    /* é 한 🎉 padding past one block */ #[test]\n    fn f() { let _s = \"ü\"; } /* é */\n}\n";
        assert_eq!(bounds(Lang::Rust, "a.rs", rust), [(2, 40, 3, 29)]);
    }
}
