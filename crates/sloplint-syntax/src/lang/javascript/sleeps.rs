//! Resolve Bun's synchronous millisecond sleep in the JS and TS value namespaces.

use std::borrow::Cow;
use std::cmp::Reverse;
use std::collections::HashMap;

use sloplint_core::facts::Pos;
use tree_sitter::Node;

use super::ambient::pattern_names;
use super::dynamic::is_func_like;
use super::items::unwrap_expression;
use super::{first_code, imports::import_module};
use crate::hooks::{
    Cx, FileSetKind, binary_operands, child_by_field, find_named_child, has_child_kind,
    only_named_child_matching, pos_of, strip_quotes, text,
};

const KEY_STEPS: usize = 16;
const LONGEST_MEMBER: usize = "sleepSync".len();

pub(crate) fn blocking_sleep(n: Node<'_>, cx: &Cx<'_, '_>) -> Option<Pos> {
    if n.kind() != "call_expression" {
        return None;
    }
    let sites = cx.file_names(FileSetKind::SleepFunctions, || sleep_sites(cx));
    sites
        .binary_search_by_key(&Some((n.start_byte(), Reverse(n.end_byte()))), |site| {
            cx.src
                .substr_range(site)
                .map(|range| (range.start, Reverse(range.end)))
        })
        .ok()
        .map(|_| pos_of(n))
}

#[derive(Clone, Copy, PartialEq)]
enum Value {
    Other,
    Global,
    Require,
    Runtime,
    Sleep,
    Millis(f64),
}

impl Value {
    fn property(self, name: &str) -> Self {
        match (self, name) {
            (Self::Global, "Bun") => Self::Runtime,
            (Self::Runtime, "sleepSync") => Self::Sleep,
            _ => Self::Other,
        }
    }
}

#[derive(Clone, Copy)]
struct Expr<'t> {
    node: Node<'t>,
    scope: usize,
}

#[derive(Clone, Copy)]
enum Binding<'t> {
    Fixed(Value),
    Alias(Expr<'t>, Option<Node<'t>>),
    Hoisted,
}

struct Scope {
    parent: Option<usize>,
    var_scope: usize,
}

struct Index<'a, 't, 's> {
    cx: &'a Cx<'t, 's>,
    scopes: Vec<Scope>,
    bindings: HashMap<(usize, &'s str), Binding<'t>>,
    writes: Vec<Expr<'t>>,
    calls: Vec<Expr<'t>>,
    remaining: usize,
}

fn sleep_sites<'s>(cx: &Cx<'_, 's>) -> Vec<&'s str> {
    let Some(root) = cx.root().filter(|_| cx.src.contains("sleepSync")) else {
        return Vec::new();
    };
    let mut index = Index {
        cx,
        scopes: vec![Scope {
            parent: None,
            var_scope: 0,
        }],
        bindings: HashMap::new(),
        writes: Vec::new(),
        calls: Vec::new(),
        remaining: 65_536,
    };
    if index.visit(root, 0, 0, "program").is_none() {
        return Vec::new();
    }
    let writes = std::mem::take(&mut index.writes);
    for write in writes {
        if index.replaces_runtime(write) {
            return Vec::new();
        }
    }
    index.calls.iter().filter_map(|&call| {
        let callee = child_by_field(call.node, "function")?;
        if index.value(callee, call.scope, 0) != Value::Sleep {
            return None;
        }
        let arg = argument(call.node)?;
        matches!(index.value(arg, call.scope, 0), Value::Millis(ms) if ms >= 1.0 && ms.is_finite())
            .then(|| text(cx, call.node))
    }).collect()
}

impl<'t, 's> Index<'_, 't, 's> {
    fn nested(&mut self, parent: usize, kind: &str) -> usize {
        let id = self.scopes.len();
        let var_scope = if is_func_like(kind)
            || matches!(kind, "class_static_block" | "internal_module" | "module")
        {
            id
        } else {
            self.scopes[parent].var_scope
        };
        self.scopes.push(Scope {
            parent: Some(parent),
            var_scope,
        });
        id
    }

    fn visit(
        &mut self,
        node: Node<'t>,
        mut scope: usize,
        depth: usize,
        parent_kind: &str,
    ) -> Option<()> {
        if depth > 128 {
            return None;
        }
        self.remaining = self.remaining.checked_sub(1)?;
        let kind = node.kind();
        let outer = scope;
        if matches!(
            kind,
            "function_declaration"
                | "generator_function_declaration"
                | "function_signature"
                | "class_declaration"
                | "abstract_class_declaration"
                | "enum_declaration"
                | "internal_module"
                | "module"
        ) && let Some(name) = child_by_field(node, "name")
        {
            self.bind(
                scope,
                text(self.cx, name).split('.').next()?,
                Binding::Fixed(Value::Other),
            )?;
        }
        if is_func_like(kind)
            || matches!(
                kind,
                "statement_block"
                    | "switch_body"
                    | "for_statement"
                    | "for_in_statement"
                    | "catch_clause"
                    | "class_static_block"
                    | "class"
                    | "internal_module"
                    | "module"
            )
        {
            let scope_kind = if kind == "statement_block" && is_func_like(parent_kind) {
                parent_kind
            } else {
                kind
            };
            scope = self.nested(scope, scope_kind);
        }
        if is_func_like(kind) {
            self.parameters(node, scope)?;
        }
        match kind {
            "function_expression" | "generator_function" | "class" => {
                if let Some(name) = child_by_field(node, "name") {
                    self.bind(scope, text(self.cx, name), Binding::Fixed(Value::Other))?;
                }
            }
            "catch_clause" => {
                if let Some(name) = child_by_field(node, "parameter") {
                    self.pattern(name, scope, None)?;
                }
            }
            "for_in_statement" => {
                let left = child_by_field(node, "left")?;
                match child_by_field(node, "kind").map(|k| text(self.cx, k)) {
                    Some("var") => self.pattern(left, self.scopes[scope].var_scope, None)?,
                    Some(_) => self.pattern(left, scope, None)?,
                    None => self.writes.push(Expr { node: left, scope }),
                }
            }
            "variable_declaration" | "lexical_declaration" | "using_declaration" => {
                let target = if kind == "variable_declaration" {
                    self.scopes[scope].var_scope
                } else {
                    scope
                };
                let mut cursor = node.walk();
                for decl in node
                    .named_children(&mut cursor)
                    .filter(|d| d.kind() == "variable_declarator")
                {
                    let name = child_by_field(decl, "name")?;
                    match child_by_field(decl, "value") {
                        Some(value) => {
                            self.pattern(name, target, Some(Expr { node: value, scope }))?
                        }
                        None if kind == "variable_declaration" && name.kind() == "identifier" => {
                            self.bind(target, text(self.cx, name), Binding::Hoisted)?;
                        }
                        None => self.pattern(name, target, None)?,
                    }
                }
            }
            "import_statement" => self.imports(node, scope)?,
            "import_alias" => self.pattern(first_code(node)?, scope, None)?,
            "assignment_expression" | "augmented_assignment_expression" => {
                self.writes.push(Expr {
                    node: child_by_field(node, "left")?,
                    scope,
                });
            }
            "update_expression" | "unary_expression"
                if kind == "update_expression" || has_child_kind(node, "delete") =>
            {
                self.writes.push(Expr {
                    node: child_by_field(node, "argument")?,
                    scope,
                });
            }
            "call_expression" => self.calls.push(Expr { node, scope }),
            "with_statement" => return Some(()),
            _ => {}
        }
        let mut cursor = node.walk();
        for child in node.named_children(&mut cursor) {
            let child_scope = if kind == "method_definition"
                && matches!(child.kind(), "computed_property_name" | "decorator")
            {
                outer
            } else {
                scope
            };
            self.visit(child, child_scope, depth + 1, kind)?;
        }
        Some(())
    }

    fn parameters(&mut self, node: Node<'t>, scope: usize) -> Option<()> {
        if let Some(single) = child_by_field(node, "parameter") {
            self.pattern(single, scope, None)?;
        }
        if let Some(list) = child_by_field(node, "parameters") {
            let mut cursor = list.walk();
            for param in list.named_children(&mut cursor) {
                self.pattern(
                    child_by_field(param, "pattern").unwrap_or(param),
                    scope,
                    None,
                )?;
            }
        }
        Some(())
    }

    fn bind(&mut self, scope: usize, name: &'s str, binding: Binding<'t>) -> Option<()> {
        if name.contains('\\') {
            return None;
        }
        self.bindings
            .entry((scope, name))
            .and_modify(|current| {
                *current = match (*current, binding) {
                    (kept, Binding::Hoisted) => kept,
                    (Binding::Hoisted, defined) => defined,
                    _ => Binding::Fixed(Value::Other),
                };
            })
            .or_insert(binding);
        Some(())
    }

    fn pattern(&mut self, pat: Node<'t>, scope: usize, init: Option<Expr<'t>>) -> Option<()> {
        if pat.kind() == "object_assignment_pattern" {
            return self.pattern(child_by_field(pat, "left")?, scope, None);
        }
        if pat.kind() == "object_pattern"
            && let Some(init) = init
        {
            let mut cursor = pat.walk();
            for part in pat.named_children(&mut cursor) {
                let (key, target) = match part.kind() {
                    "shorthand_property_identifier_pattern" => (part, part),
                    "pair_pattern" => {
                        (child_by_field(part, "key")?, child_by_field(part, "value")?)
                    }
                    _ => {
                        self.pattern(part, scope, None)?;
                        continue;
                    }
                };
                if matches!(
                    target.kind(),
                    "identifier" | "shorthand_property_identifier_pattern"
                ) {
                    self.bind(
                        scope,
                        text(self.cx, target),
                        Binding::Alias(init, Some(key)),
                    )?;
                } else {
                    self.pattern(target, scope, None)?;
                }
            }
            return Some(());
        }
        if pat.kind() == "identifier" {
            let value = init.map_or(Binding::Fixed(Value::Other), |expr| {
                Binding::Alias(expr, None)
            });
            return self.bind(scope, text(self.cx, pat), value);
        }
        let mut names = Vec::new();
        pattern_names(self.cx, pat, &mut names);
        for name in names {
            self.bind(scope, name, Binding::Fixed(Value::Other))?;
        }
        Some(())
    }

    fn imports(&mut self, stmt: Node<'t>, scope: usize) -> Option<()> {
        if has_child_kind(stmt, "type") {
            return Some(());
        }
        let Some(clause) = find_named_child(stmt, |n| {
            matches!(n.kind(), "import_clause" | "import_require_clause")
        }) else {
            return Some(());
        };
        let module = import_module(self.cx, stmt).or_else(|| import_module(self.cx, clause));
        let value = if module == Some("bun") {
            Value::Runtime
        } else {
            Value::Other
        };
        let mut cursor = clause.walk();
        for part in clause.named_children(&mut cursor) {
            match part.kind() {
                "identifier" => self.bind(scope, text(self.cx, part), Binding::Fixed(value))?,
                "namespace_import" => self.bind(
                    scope,
                    text(self.cx, first_code(part)?),
                    Binding::Fixed(value),
                )?,
                "named_imports" => {
                    let mut specs = part.walk();
                    for spec in part
                        .named_children(&mut specs)
                        .filter(|s| s.kind() == "import_specifier" && !has_child_kind(*s, "type"))
                    {
                        let name = child_by_field(spec, "name")?;
                        let local = child_by_field(spec, "alias").unwrap_or(name);
                        let source = strip_quotes(text(self.cx, name));
                        let imported = value.property(source);
                        self.bind(scope, text(self.cx, local), Binding::Fixed(imported))?;
                    }
                }
                _ => {}
            }
        }
        Some(())
    }

    fn property(&self, node: Node<'t>, scope: usize) -> Option<Cow<'s, str>> {
        let key = child_by_field(node, "property").or_else(|| child_by_field(node, "index"))?;
        self.key(key, scope)
    }

    fn key(&self, key: Node<'t>, scope: usize) -> Option<Cow<'s, str>> {
        let mut steps = KEY_STEPS;
        self.fold(key, scope, &mut steps)
    }

    fn fold(&self, node: Node<'t>, scope: usize, steps: &mut usize) -> Option<Cow<'s, str>> {
        *steps = steps.checked_sub(1)?;
        let node = unwrap_expression(node)?;
        let raw = text(self.cx, node);
        match node.kind() {
            "property_identifier"
            | "private_property_identifier"
            | "shorthand_property_identifier_pattern" => Some(Cow::Borrowed(raw)),
            "computed_property_name" => self.fold(first_code(node)?, scope, steps),
            "string" => (!raw.contains('\\')).then(|| Cow::Borrowed(strip_quotes(raw))),
            "template_string" if !raw.contains('\\') => {
                if !has_child_kind(node, "template_substitution") {
                    return Some(Cow::Borrowed(strip_quotes(raw)));
                }
                let mut folded = String::new();
                let mut cursor = node.walk();
                for part in node.named_children(&mut cursor) {
                    let piece = match part.kind() {
                        "string_fragment" => Cow::Borrowed(text(self.cx, part)),
                        "template_substitution" => self.fold(first_code(part)?, scope, steps)?,
                        _ => return None,
                    };
                    if folded.len() + piece.len() > LONGEST_MEMBER {
                        return None;
                    }
                    folded.push_str(&piece);
                }
                Some(Cow::Owned(folded))
            }
            "binary_expression" => {
                let [left, right] = binary_operands(self.cx, node, "+")?;
                let left = self.fold(left, scope, steps)?;
                let right = self.fold(right, scope, steps)?;
                (left.len() + right.len() <= LONGEST_MEMBER)
                    .then(|| Cow::Owned(left.into_owned() + &right))
            }
            "identifier" => {
                let owner = self.owner(scope, raw)?;
                let Binding::Alias(init, None) = self.bindings[&(owner, raw)] else {
                    return None;
                };
                if init.node.end_byte() > node.start_byte() {
                    return None;
                }
                self.fold(init.node, init.scope, steps)
            }
            _ => None,
        }
    }

    fn owner(&self, mut scope: usize, name: &'s str) -> Option<usize> {
        while !self.bindings.contains_key(&(scope, name)) {
            scope = self.scopes[scope].parent?;
        }
        Some(scope)
    }

    fn replaces_runtime(&mut self, write: Expr<'t>) -> bool {
        let Some(target) = unwrap_expression(write.node) else {
            return true;
        };
        let nested = |node| Expr {
            node,
            scope: write.scope,
        };
        match target.kind() {
            "object_pattern" | "array_pattern" | "rest_pattern" => {
                let mut cursor = target.walk();
                return target
                    .named_children(&mut cursor)
                    .any(|child| self.replaces_runtime(nested(child)));
            }
            "pair_pattern" => {
                return child_by_field(target, "value")
                    .is_none_or(|node| self.replaces_runtime(nested(node)));
            }
            "assignment_pattern" | "object_assignment_pattern" => {
                return child_by_field(target, "left")
                    .is_none_or(|node| self.replaces_runtime(nested(node)));
            }
            _ => {}
        }
        if let Some(base) = child_by_field(target, "object") {
            let key = self.property(target, write.scope);
            return match self.value(base, write.scope, 0) {
                Value::Runtime => key.is_none_or(|k| k == "sleepSync"),
                Value::Global => key.is_none_or(|k| k == "Bun"),
                _ => false,
            };
        }
        if matches!(
            target.kind(),
            "identifier" | "shorthand_property_identifier_pattern"
        ) {
            let name = text(self.cx, target);
            if name.contains('\\') {
                return true;
            }
            let owner = self.owner(write.scope, name).unwrap_or(0);
            self.bindings
                .insert((owner, name), Binding::Fixed(Value::Other));
        }
        false
    }

    fn value(&self, node: Node<'t>, scope: usize, depth: usize) -> Value {
        if depth >= 24 {
            return Value::Other;
        }
        let Some(node) = unwrap_expression(node) else {
            return Value::Other;
        };
        let inner = |n| self.value(n, scope, depth + 1);
        match node.kind() {
            "identifier" => {
                let name = text(self.cx, node);
                let Some(owner) = self.owner(scope, name) else {
                    return match name {
                        "Bun" => Value::Runtime,
                        "globalThis" | "global" | "self" => Value::Global,
                        "require" => Value::Require,
                        _ => Value::Other,
                    };
                };
                match self.bindings[&(owner, name)] {
                    Binding::Fixed(value) => value,
                    Binding::Alias(init, key) if init.node.end_byte() <= node.start_byte() => {
                        let value = self.value(init.node, init.scope, depth + 1);
                        match key {
                            None => value,
                            Some(key) => self
                                .key(key, init.scope)
                                .map_or(Value::Other, |key| value.property(&key)),
                        }
                    }
                    Binding::Alias(..) | Binding::Hoisted => Value::Other,
                }
            }
            "member_expression" | "subscript_expression" => {
                let Some(key) = self.property(node, scope) else {
                    return Value::Other;
                };
                child_by_field(node, "object")
                    .map_or(Value::Other, |base| inner(base).property(&key))
            }
            "call_expression"
                if child_by_field(node, "function").map(inner) == Some(Value::Require)
                    && argument(node).is_some_and(|arg| {
                        arg.kind() == "string" && strip_quotes(text(self.cx, arg)) == "bun"
                    }) =>
            {
                Value::Runtime
            }
            "number" => milliseconds(text(self.cx, node)),
            "unary_expression" => match child_by_field(node, "argument").map(inner) {
                Some(Value::Millis(n)) if has_child_kind(node, "-") => Value::Millis(-n),
                Some(Value::Millis(n)) if has_child_kind(node, "+") => Value::Millis(n),
                _ => Value::Other,
            },
            _ => Value::Other,
        }
    }
}

fn argument(call: Node<'_>) -> Option<Node<'_>> {
    let args = child_by_field(call, "arguments")?;
    if args.kind() != "arguments" {
        return None;
    }
    only_named_child_matching(args, |arg| arg.kind() != "comment")
}

fn milliseconds(raw: &str) -> Value {
    if raw.ends_with('n') {
        return Value::Other;
    }
    let cleaned;
    let raw = if raw.contains('_') {
        cleaned = raw.replace('_', "");
        cleaned.as_str()
    } else {
        raw
    };
    if let [b'0', b'x' | b'X' | b'b' | b'B' | b'o' | b'O', digits @ ..] = raw.as_bytes() {
        return Value::Millis(f64::from(digits.iter().any(|&digit| digit != b'0')));
    }
    raw.parse().map_or(Value::Other, Value::Millis)
}
