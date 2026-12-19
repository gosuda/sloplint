use std::collections::{HashMap, HashSet};

use sloplint_core::facts::{Function, FunctionBinding, FunctionSymbols, Pos};
use tree_sitter::Node;

use super::funcs::pattern_names;
use super::params::{is_let_binding, is_parameter};
use crate::hooks::{
    Cx, child_by_field, first_of_kind, has_child_kind, named_children, narrow, pos_of, text,
};

#[derive(Clone, Copy)]
struct Binder<'s> {
    name: &'s str,
    declaration: Pos,
    start: u32,
    end: u32,
}

struct Resolver<'s> {
    repeated: HashSet<&'s str>,
    decl_by_name: HashMap<&'s str, Vec<Pos>>,
    binders: Vec<Binder<'s>>,
    bindings: HashMap<u32, FunctionBinding>,
    reads: Vec<(&'s str, u32)>,
}

pub(crate) fn function_symbols<'s>(
    root: Node<'_>,
    cx: &Cx<'_, 's>,
    functions: &[Function<'s>],
) -> FunctionSymbols<'s> {
    let mut seen = HashSet::new();
    let repeated: HashSet<&'s str> = functions
        .iter()
        .filter(|f| !f.in_test && !f.name.is_empty() && !seen.insert(f.name))
        .map(|f| f.name)
        .collect();
    if repeated.is_empty() {
        return FunctionSymbols::Lexical;
    }
    let mut decl_by_name: HashMap<&'s str, Vec<Pos>> = HashMap::new();
    for f in functions.iter().filter(|f| repeated.contains(f.name)) {
        decl_by_name.entry(f.name).or_default().push(f.pos);
    }
    for declarations in decl_by_name.values_mut() {
        declarations.sort_unstable_by_key(|decl| decl.byte);
    }
    let bindings: HashMap<u32, FunctionBinding> = decl_by_name
        .values()
        .flatten()
        .map(|&decl| {
            (
                decl.byte,
                FunctionBinding {
                    declaration: decl,
                    qualified: false,
                },
            )
        })
        .collect();
    let mut resolver = Resolver {
        repeated,
        decl_by_name,
        binders: Vec::new(),
        bindings,
        reads: Vec::new(),
    };
    resolver.visit(root, cx);
    resolver.resolve();
    FunctionSymbols::Scoped(resolver.bindings)
}

fn pruned(kind: &str) -> bool {
    matches!(
        kind,
        "comment"
            | "item_attribute"
            | "constructor_path"
            | "module_path"
            | "field_path"
            | "type_path"
            | "label"
            | "parenthesized_operator"
    ) || kind.ends_with("_pattern")
        || kind.ends_with("_type")
}

impl<'s> Resolver<'s> {
    fn visit(&mut self, root: Node<'_>, cx: &Cx<'_, 's>) {
        let mut stack = vec![(root, narrow(root.end_byte()))];
        while let Some((node, scope_end)) = stack.pop() {
            if self.handle(node, scope_end, cx) {
                continue;
            }
            let child_end = match node.kind() {
                "compilation_unit"
                | "structure"
                | "signature"
                | "let_expression"
                | "let_class_expression" => narrow(node.end_byte()),
                _ => scope_end,
            };
            for index in (0..node.child_count()).rev() {
                if matches!(
                    node.field_name_for_child(index),
                    Some("pattern" | "type" | "field" | "module_type" | "method_name")
                ) {
                    continue;
                }
                let Some(child) = node.child(index) else {
                    continue;
                };
                if !child.is_named() || pruned(child.kind()) {
                    continue;
                }
                if matches!(node.kind(), "value_specification" | "external")
                    && child.kind() == "value_name"
                {
                    continue;
                }
                stack.push((child, child_end));
            }
        }
    }

    fn handle(&mut self, node: Node<'_>, scope_end: u32, cx: &Cx<'_, 's>) -> bool {
        match node.kind() {
            "value_definition" => self.register_group(cx, node, scope_end),
            "let_binding" | "method_definition" => {
                let end = child_by_field(node, "body")
                    .map_or_else(|| narrow(node.end_byte()), |body| narrow(body.end_byte()));
                self.register_params(cx, node, end);
            }
            "fun_expression" => {
                self.register_params(cx, node, narrow(node.end_byte()));
            }
            "match_case" => self.register_match_case(cx, node),
            "for_expression" => self.register_for(cx, node),
            "value_specification" | "external" => self.register_named(cx, node, scope_end),
            "value_path" => {
                if node.named_child_count() == 1
                    && let Some(name_node) = first_of_kind(node, &["value_name"])
                {
                    self.record(cx, name_node);
                }
                return true;
            }
            "identifier" | "value_name" => {
                self.record(cx, node);
                return true;
            }
            _ => return false,
        }
        false
    }

    fn resolve(&mut self) {
        let mut binders = std::mem::take(&mut self.binders);
        binders.sort_by_key(|binder| binder.start);
        let mut reads = std::mem::take(&mut self.reads);
        reads.sort_by_key(|read| read.1);
        let mut live: HashMap<&'s str, Vec<Binder<'s>>> = HashMap::new();
        let mut opened = 0;
        for (name, byte) in reads {
            while opened < binders.len() && binders[opened].start <= byte {
                live.entry(binders[opened].name)
                    .or_default()
                    .push(binders[opened]);
                opened += 1;
            }
            if self.bindings.contains_key(&byte) {
                continue;
            }
            let Some(stack) = live.get_mut(name) else {
                continue;
            };
            while matches!(stack.last(), Some(binder) if byte >= binder.end) {
                stack.pop();
            }
            if let Some(binder) = stack.last().copied() {
                self.bindings.insert(
                    byte,
                    FunctionBinding {
                        declaration: binder.declaration,
                        qualified: false,
                    },
                );
            }
        }
    }

    fn record(&mut self, cx: &Cx<'_, 's>, node: Node<'_>) {
        let name = text(cx, node);
        if name != "_" && self.repeated.contains(name) {
            self.reads.push((name, narrow(node.start_byte())));
        }
    }

    fn bind(&mut self, declaration: Pos, byte: u32) {
        self.bindings.entry(byte).or_insert(FunctionBinding {
            declaration,
            qualified: false,
        });
    }

    fn declaration_for(&self, name: &str, pos: Pos, range: (u32, u32)) -> Pos {
        let Some(declarations) = self.decl_by_name.get(name) else {
            return pos;
        };
        let at = declarations.partition_point(|decl| decl.byte < pos.byte);
        if at < declarations.len() && declarations[at].byte == pos.byte {
            return declarations[at];
        }
        let in_range = declarations.partition_point(|decl| decl.byte < range.0);
        match declarations.get(in_range) {
            Some(&decl) if decl.byte < range.1 => decl,
            _ => pos,
        }
    }

    fn register_group(&mut self, cx: &Cx<'_, 's>, node: Node<'_>, scope_end: u32) {
        let start = if has_child_kind(node, "rec") {
            narrow(node.start_byte())
        } else {
            narrow(node.end_byte())
        };
        for lb in named_children(node).into_iter().filter(is_let_binding) {
            let Some(pattern) = child_by_field(lb, "pattern") else {
                continue;
            };
            let range = (narrow(pattern.start_byte()), narrow(pattern.end_byte()));
            let mut names = Vec::new();
            pattern_names(cx, pattern, &mut names);
            for (name, pos) in names {
                if name == "_" || !self.repeated.contains(name) {
                    continue;
                }
                let declaration = self.declaration_for(name, pos, range);
                self.binders.push(Binder {
                    name,
                    declaration,
                    start,
                    end: scope_end,
                });
                self.bind(declaration, pos.byte);
                self.bind(declaration, declaration.byte);
            }
        }
    }

    fn register_params(&mut self, cx: &Cx<'_, 's>, holder: Node<'_>, end: u32) {
        for param in named_children(holder).into_iter().filter(is_parameter) {
            let pattern = child_by_field(param, "pattern").unwrap_or(param);
            self.register_pattern_binders(cx, pattern, narrow(pattern.start_byte()), end);
        }
    }

    fn register_match_case(&mut self, cx: &Cx<'_, 's>, node: Node<'_>) {
        if let Some(pattern) = child_by_field(node, "pattern") {
            self.register_pattern_binders(
                cx,
                pattern,
                narrow(pattern.start_byte()),
                narrow(node.end_byte()),
            );
        }
    }

    fn register_for(&mut self, cx: &Cx<'_, 's>, node: Node<'_>) {
        let Some(body) = child_by_field(node, "body") else {
            return;
        };
        let Some(pattern) =
            child_by_field(node, "pattern").or_else(|| child_by_field(node, "variable"))
        else {
            return;
        };
        self.register_pattern_binders(
            cx,
            pattern,
            narrow(body.start_byte()),
            narrow(node.end_byte()),
        );
    }

    fn register_pattern_binders(
        &mut self,
        cx: &Cx<'_, 's>,
        pattern: Node<'_>,
        start: u32,
        end: u32,
    ) {
        let mut names = Vec::new();
        pattern_names(cx, pattern, &mut names);
        for (name, pos) in names {
            if name == "_" || !self.repeated.contains(name) {
                continue;
            }
            self.binders.push(Binder {
                name,
                declaration: pos,
                start,
                end,
            });
            self.bind(pos, pos.byte);
        }
    }

    fn register_named(&mut self, cx: &Cx<'_, 's>, node: Node<'_>, scope_end: u32) {
        let Some(name_node) = first_of_kind(node, &["value_name"]) else {
            return;
        };
        let name = text(cx, name_node);
        if name == "_" || !self.repeated.contains(name) {
            return;
        }
        let pos = pos_of(name_node);
        let range = (narrow(node.start_byte()), narrow(node.end_byte()));
        let declaration = self.declaration_for(name, pos, range);
        self.binders.push(Binder {
            name,
            declaration,
            start: pos.byte,
            end: scope_end,
        });
        self.bind(declaration, pos.byte);
        self.bind(declaration, declaration.byte);
    }
}
