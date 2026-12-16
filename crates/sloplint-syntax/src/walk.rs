mod entered;
mod flow;

use sloplint_core::facts::FileFacts;
use sloplint_core::finding::line_starts;
use sloplint_core::lang::Lang;
use sloplint_core::role::{CodeRole, RoleRegion};
use sloplint_core::suppress::CommentText;
use tree_sitter::Node;

use crate::hooks::{
    ChainRoots, Container, Cx, FileNameSets, LangHooks, MemberStates, narrow, pos_of,
};
use crate::shadow::{FnFrame, Mark};
use crate::spec::{LangSpec, Role};

pub(crate) struct Walked<'s> {
    pub facts: FileFacts<'s>,
    pub comments: Vec<CommentText<'s>>,
}

impl LangSpec {
    pub(crate) fn walk<'s>(
        &self,
        hooks: &'static dyn LangHooks,
        input: &crate::FileInput<'s>,
        root: Node<'_>,
    ) -> Walked<'s> {
        self.walk_impl(hooks, input, true, root)
    }

    pub(crate) fn walk_comments<'s>(
        &self,
        hooks: &'static dyn LangHooks,
        input: &crate::FileInput<'s>,
        root: Node<'_>,
    ) -> Walked<'s> {
        self.walk_impl(hooks, input, false, root)
    }

    fn walk_impl<'s>(
        &self,
        hooks: &'static dyn LangHooks,
        input: &crate::FileInput<'s>,
        collect_facts: bool,
        root: Node<'_>,
    ) -> Walked<'s> {
        let mut state = WalkState {
            spec: self,
            hooks,
            src: input.source,
            path: input.path,
            lang: self.lang,
            collect_facts,
            facts: empty_facts(input, self.lang),
            function_references: Vec::new(),
            comments: Vec::new(),
            fn_stack: Vec::new(),
            marks: Vec::new(),
            containers: Vec::new(),
            method_depth: 0,
            exports: Vec::new(),
            members: MemberStates::default(),
            chains: ChainRoots::default(),
            name_sets: FileNameSets::default(),
            levels: Vec::new(),
            depth: 0,
            closure_depth: 0,
            forked_depth: 0,
            deferred: Vec::new(),
            #[cfg(debug_assertions)]
            entered: Vec::new(),
        };
        state.run(root);
        state.finish();
        Walked {
            facts: state.facts,
            comments: state.comments,
        }
    }
}

/// The `lang` field is the grammar that produced the facts.
pub(crate) fn empty_facts<'s>(input: &crate::FileInput<'s>, lang: Lang) -> FileFacts<'s> {
    FileFacts {
        lang,
        path: input.path,
        closure_scopes: Vec::new(),
        function_symbols: Default::default(),
        source: input.source,
        line_starts: line_starts(input.source),
        role: input.role,
        regions: Vec::new(),
        line_count: line_count(input.source),
        package: String::new(),
        is_generated: crate::generated::is_generated(input.source.as_bytes(), lang),
        functions: Vec::new(),
        calls: Vec::new(),
        bindings: Vec::new(),
        imports: Vec::new(),
        types: Vec::new(),
        impls: Vec::new(),
        wildcard_arms: Vec::new(),
        handlers: Vec::new(),
        redundant_elses: Vec::new(),
        blocking_sleeps: Vec::new(),
        assertions: Vec::new(),
        field_copies: Vec::new(),
        dynamic_symbols: Vec::new(),
        ambient: Vec::new(),
        type_module: None,
        barrel: None,
        has_inline_tests: false,
    }
}

pub(crate) fn line_count(source: &str) -> u32 {
    narrow(source.lines().count())
}

pub(crate) struct WalkState<'s, 'a, 't> {
    pub spec: &'a LangSpec,
    pub hooks: &'static dyn LangHooks,
    pub src: &'s str,
    pub path: &'s str,
    pub lang: Lang,
    pub collect_facts: bool,
    pub facts: FileFacts<'s>,
    pub function_references: Vec<sloplint_core::facts::FunctionReference<'s>>,
    pub comments: Vec<CommentText<'s>>,
    pub fn_stack: Vec<FnFrame<'s>>,
    pub marks: Vec<(usize, Mark)>,
    pub containers: Vec<Container>,
    pub method_depth: u32,
    pub exports: Vec<&'s str>,
    pub members: MemberStates,
    pub chains: ChainRoots,
    pub name_sets: FileNameSets<'s>,
    pub levels: Vec<Vec<Node<'t>>>,
    pub depth: usize,
    pub closure_depth: u32,
    pub forked_depth: u32,
    pub deferred: Vec<(usize, Role, usize)>,
    #[cfg(debug_assertions)]
    pub entered: Vec<usize>,
}

impl<'s, 'a, 't> WalkState<'s, 'a, 't> {
    pub(crate) fn run(&mut self, root: Node<'t>) {
        if self.collect_facts {
            let hooks = self.hooks;
            let mut names = Vec::new();
            hooks.exported_names(root, &self.make_cx(), &mut names);
            names.sort_unstable();
            names.dedup();
            self.exports = names;
        }
        let mut cursor = root.walk();
        let mut descending = true;
        loop {
            if descending {
                let node = cursor.node();
                self.enter(node);
                if self.hooks.skip_subtree(node, &self.make_cx()) {
                    self.emit_comments_in(node);
                } else if cursor.goto_first_child() {
                    self.depth += 1;
                    continue;
                }
            }
            self.exit(cursor.node());
            if cursor.goto_next_sibling() {
                descending = true;
                continue;
            }
            if !cursor.goto_parent() {
                break;
            }
            if let Some(level) = self.levels.get_mut(self.depth) {
                level.clear();
            }
            self.depth -= 1;
            descending = false;
        }
        if self.collect_facts {
            self.facts.barrel = self.hooks.barrel(root, &self.make_cx());
            self.facts.type_module = self.hooks.type_module(root, &self.make_cx());
            let references = std::mem::take(&mut self.function_references);
            self.facts.function_symbols = self.hooks.function_symbols(
                root,
                &self.make_cx(),
                &self.facts.functions,
                references,
            );
        }
    }

    fn enter(&mut self, node: Node<'t>) {
        self.open_node(node);
        self.forked_depth = self
            .forked_depth
            .saturating_add(u32::from(self.hooks.forked_scope_kind(node.kind())));
        let role = self.spec.role_for(node.kind_id());
        if !self.collect_facts {
            if role == Role::Comment {
                self.on_comment(node);
            }
            return;
        }
        if self.levels.len() <= self.depth {
            self.levels.resize_with(self.depth + 1, Vec::new);
        }
        self.levels[self.depth].push(node);
        if matches!(self.lang, Lang::Python | Lang::Starlark)
            && matches!(
                node.kind(),
                "list_comprehension"
                    | "dictionary_comprehension"
                    | "set_comprehension"
                    | "generator_expression"
                    | "lambda"
            )
        {
            let mut scopes = std::mem::take(&mut self.facts.closure_scopes);
            crate::lang::python::expression_scopes(node, &self.make_cx(), &mut scopes);
            self.facts.closure_scopes = scopes;
        }
        if (!self.fn_stack.is_empty() || role == Role::Catch)
            && self.hooks.shadow_decl_kind(node.kind())
        {
            self.enter_shadow_scope(node);
        }
        let role = if role == Role::Function {
            self.hooks.function_role(node, &self.make_cx())
        } else {
            role
        };
        match role {
            Role::Function | Role::Closure => self.enter_function_like(role, node),
            Role::If
            | Role::ElseIf
            | Role::Match
            | Role::Loop
            | Role::Catch
            | Role::Ternary
            | Role::With => {
                self.bind_flow_targets(node);
                self.enter_flow(role, node);
            }
            Role::Call | Role::MacroCall | Role::NewCall => self.enter_call_site(node),
            Role::Return | Role::Yield => self.enter_return(role, node),
            _ => self.enter_other(role, node),
        }
    }

    fn enter_shadow_scope(&mut self, node: Node<'t>) {
        let mut names = Vec::new();
        self.hooks.shadow_names(node, &self.make_cx(), &mut names);
        if names.is_empty() {
            return;
        }
        let parent = self
            .hooks
            .decl_scope_parent(self.depth, node, &self.make_cx());
        let in_function = !self.fn_stack.is_empty();
        if let Some(frame) = self.fn_stack.last_mut() {
            for &name in &names {
                frame.shadow.register(name, parent);
                frame.only.register(name, parent);
            }
        }
        if node.kind() == "catch_clause"
            && matches!(self.lang, Lang::JavaScript | Lang::TypeScript | Lang::Tsx)
        {
            self.push_catch_scope(node, names);
            return;
        }
        if in_function {
            let owner = self.visited_parent();
            self.hooks
                .shadow_scopes(node, owner, names, &mut self.facts.closure_scopes);
        }
    }

    fn push_catch_scope(&mut self, node: Node<'t>, names: Vec<&'s str>) {
        let start = match crate::hooks::child_by_field(node, "parameter") {
            Some(token) => pos_of(token),
            None => pos_of(node),
        };
        let end = sloplint_core::facts::Pos {
            line: narrow(node.end_position().row) + 1,
            byte: narrow(node.end_byte()),
        };
        self.facts
            .closure_scopes
            .push(sloplint_core::facts::ClosureScope { start, end, names });
    }

    fn enter_other(&mut self, role: Role, node: Node<'_>) {
        match role {
            Role::Decl | Role::Bind | Role::Write => self.enter_binding(role, node),
            Role::Import | Role::Export => self.push_imports(node),
            Role::TypeDef => self.enter_typedef(node),
            Role::Impl => self.enter_impl(node),
            Role::Module => self.enter_module(node),
            Role::Comment => self.on_comment(node),
            _ => self.enter_small(role, node),
        }
    }

    fn enter_small(&mut self, role: Role, node: Node<'_>) {
        match role {
            Role::MatchArm => self.enter_match_arm(node),
            Role::StructLit => self.push_struct_lit(node),
            Role::Assert => self.push_assertion(node),
            Role::Member | Role::Subscript | Role::Global | Role::StaticItem => {
                self.push_dynamic(node);
                self.collect_ambient(node);
            }
            _ => {}
        }
    }

    fn enter_flow(&mut self, role: Role, node: Node<'_>) {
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

    pub(crate) fn visited_parent(&self) -> Option<Node<'t>> {
        let above = self.depth.checked_sub(1)?;
        self.levels.get(above)?.last().copied()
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

    fn enter_depth_only(&mut self, node: Node<'_>) {
        let hooks = self.hooks;
        if self.fn_stack.is_empty() || hooks.is_ternary_alternate(node, self.visited_parent()) {
            return;
        }
        let line = pos_of(node).line;
        self.open_depth(line, node.id());
    }

    fn enter_call_site(&mut self, node: Node<'_>) {
        let callable = if self.lang == Lang::Racket {
            None
        } else {
            self.hooks.callable(node, &self.make_cx())
        };
        if let Some(callable) = callable {
            match callable {
                crate::hooks::Callable::Named(reference) => {
                    self.function_references.push(reference)
                }
                crate::hooks::Callable::Indirect => self.push_dynamic(node),
            }
            return;
        }
        let controls = self.hooks.control_call(node, &self.make_cx());
        if controls {
            self.enter_depth_only(node);
        }
        let marker = self.hooks.call_marker(node, &self.make_cx());
        if let Some(role) = marker {
            self.push_region(crate::hooks::region_of(node, role));
        }
        self.push_call(node);
        let blocking_sleep = self.hooks.blocking_sleep(node, &self.make_cx());
        self.facts.blocking_sleeps.extend(blocking_sleep);
        self.push_imports(node);
        self.push_assertion(node);
        self.push_dynamic(node);
        self.collect_ambient(node);
        self.apply_write_roots(node);
        self.push_struct_lit(node);
    }

    fn push_racket_decl_reference(&mut self, node: Node<'_>) {
        if self.lang != Lang::Racket {
            return;
        }
        let references = {
            let cx = self.make_cx();
            crate::lang::racket::decl_references(node, &cx)
        };
        self.function_references.extend(references);
    }

    fn enter_binding(&mut self, role: Role, node: Node<'_>) {
        match role {
            Role::Decl => {
                self.push_racket_decl_reference(node);
                if self.fn_stack.is_empty() {
                    self.collect_ambient(node);
                } else {
                    if self.hooks.decl_visible_in_initializer() {
                        self.push_decls(node);
                    } else {
                        let scope = {
                            let cx = self.make_cx();
                            self.hooks.decl_scope_parent(self.depth, node, &cx)
                        };
                        self.deferred.push((node.id(), role, scope));
                    }
                    self.collect_ambient(node);
                }
            }
            Role::Bind => {
                if self.fn_stack.is_empty() {
                    self.collect_ambient(node);
                } else {
                    if self.hooks.ambient_bind() {
                        self.collect_ambient(node);
                    }
                    if self.hooks.decl_visible_in_initializer() {
                        self.apply_bind(node);
                    } else {
                        let scope = {
                            let cx = self.make_cx();
                            self.hooks.decl_scope_parent(self.depth, node, &cx)
                        };
                        self.deferred.push((node.id(), role, scope));
                    }
                }
            }
            Role::Write => {
                self.apply_write_roots(node);
                self.collect_ambient(node);
            }
            _ => {}
        }
    }

    pub(crate) fn exit(&mut self, node: Node<'_>) {
        let id = node.id();
        self.close_node(id);
        self.forked_depth = self
            .forked_depth
            .saturating_sub(u32::from(self.hooks.forked_scope_kind(node.kind())));
        if !self.fn_stack.is_empty() && self.hooks.decl_piece(node.kind()) {
            self.publish_piece(node);
        }
        self.publish_deferred(node);
        let end_line = node.end_position().row as u32 + 1;
        if let Some(frame) = self.fn_stack.last_mut() {
            for binding in frame.release(self.depth) {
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
        while let Some(&(mark_node, mark)) = self.marks.last() {
            if mark_node != id {
                break;
            }
            self.marks.pop();
            self.apply_mark(mark);
        }
    }

    fn publish_deferred(&mut self, node: Node<'_>) {
        let Some(&(id, role, _)) = self.deferred.last() else {
            return;
        };
        if id != node.id() {
            return;
        }
        self.deferred.pop();
        match role {
            Role::Decl => {
                let first = self.facts.bindings.len();
                self.push_decls(node);
                if self.facts.lang == Lang::Rust && node.kind() == "let_declaration" {
                    self.publish_rust_let(node, first);
                }
            }
            Role::Bind => {
                let first = self.facts.bindings.len();
                self.apply_bind(node);
                self.hide_from_initializer(node, first);
            }
            _ => {}
        }
    }

    fn hide_from_initializer(&mut self, node: Node<'_>, first: usize) {
        if matches!(node.kind(), "short_var_declaration" | "var_spec") {
            let start = narrow(node.end_byte());
            for binding in &mut self.facts.bindings[first..] {
                binding.visibility_bytes = Some(start..u32::MAX);
            }
        }
    }

    fn publish_rust_let(&mut self, node: Node<'_>, first: usize) {
        let start = narrow(node.end_byte());
        let mutable = crate::hooks::has_child_kind(node, "mutable_specifier");
        for binding in &mut self.facts.bindings[first..] {
            binding.visibility_bytes = Some(start..u32::MAX);
            let byte = binding.pos.byte as usize;
            let local_mut = node
                .named_descendant_for_byte_range(byte, byte + binding.name.len())
                .and_then(|id| id.parent())
                .is_some_and(|p| crate::hooks::has_child_kind(p, "mutable_specifier"));
            if let Some(decl) = self
                .fn_stack
                .last_mut()
                .and_then(|frame| frame.decls.get_mut(binding.name))
                .and_then(|stack| stack.last_mut())
            {
                decl.read_only = !mutable && !local_mut;
            }
        }
    }

    fn publish_piece(&mut self, node: Node<'_>) {
        let scope = self
            .deferred
            .last()
            .map_or(self.depth.saturating_sub(1), |&(_, _, scope)| scope);
        let mut names = Vec::new();
        {
            let cx = self.make_cx();
            self.hooks.decl_names(node, &cx, &mut names);
        }
        let first = self.facts.bindings.len();
        self.insert_decls(names, scope);
        self.hide_from_initializer(node, first);
    }

    fn apply_mark(&mut self, mark: Mark) {
        match mark {
            Mark::Nest => {
                if let Some(frame) = self.fn_stack.last_mut() {
                    frame.nest -= 1;
                    frame.scored.pop();
                }
            }
            Mark::Depth => {
                if let Some(frame) = self.fn_stack.last_mut() {
                    frame.depth -= 1;
                }
            }
            Mark::Frame => {
                if let Some(frame) = self.fn_stack.last_mut() {
                    frame.frames -= 1;
                }
            }
            Mark::Fn => {
                self.fn_stack.pop();
            }
            Mark::Closure => self.closure_depth = self.closure_depth.saturating_sub(1),
            Mark::Container => {
                if self.containers.pop().is_some_and(|container| {
                    matches!(
                        container,
                        Container::Impl { .. } | Container::Trait { .. } | Container::Class { .. }
                    )
                }) {
                    self.method_depth -= 1;
                }
            }
        }
    }

    pub(crate) fn finish(&mut self) {
        self.facts.regions.sort_by_key(|region| region.start_line);
        self.facts.has_inline_tests = self
            .facts
            .regions
            .iter()
            .any(|region| region.role == CodeRole::Test);
    }

    pub(crate) fn push_region(&mut self, region: RoleRegion) {
        self.facts.regions.push(region);
    }

    pub(crate) fn make_cx(&self) -> Cx<'_, 's> {
        let mut cx = Cx::file(
            self.src,
            self.path,
            self.lang,
            &self.members,
            &self.chains,
            &self.name_sets,
        )
        .scoped(
            &self.containers,
            &self.exports,
            &self.levels[..self.levels.len().min(self.depth + 1)],
        );
        cx.forked_depth = self.forked_in_frame();
        cx
    }
}
