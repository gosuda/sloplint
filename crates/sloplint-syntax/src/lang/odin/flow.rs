//! Odin `else`-after-exit and error-check handler facts.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::ops::Range;

use sloplint_core::facts::{CallKind, Handler, Pos, Stmt};
use tree_sitter::Node;

use super::calls::statement_callee;
use super::error_types::{error_evidence, result_type, signature_annotation};
use super::{executable, has_operator};
use crate::hooks::{
    Cx, any_named_child, child_by_field, find_named_child, first_named_child_matching,
    last_named_child, named_children, pos_of, text,
};

/// Unwrap `statement` containers into the statements they hold.
fn stmts_of<'a>(block: Node<'a>, out: &mut Vec<Node<'a>>) {
    for child in named_children(block) {
        if child.kind() == "statement" {
            out.extend(named_children(child));
        } else {
            out.push(child);
        }
    }
}

fn is_terminal(n: Node<'_>) -> bool {
    matches!(
        n.kind(),
        "return_statement" | "break_statement" | "continue_statement"
    )
}

fn consequence_block(n: Node<'_>) -> Option<Node<'_>> {
    match child_by_field(n, "consequence") {
        Some(found) => (found.kind() == "block").then_some(found),
        None => named_children(n).into_iter().find(|c| c.kind() == "block"),
    }
}

fn else_clause_of(n: Node<'_>) -> Option<Node<'_>> {
    named_children(n)
        .into_iter()
        .find(|c| c.kind() == "else_clause")
}

fn else_block(n: Node<'_>) -> Option<Node<'_>> {
    let clause = else_clause_of(n)?;
    match child_by_field(clause, "consequence") {
        Some(found) => (found.kind() == "block").then_some(found),
        None => named_children(clause)
            .into_iter()
            .find(|c| c.kind() == "block"),
    }
}

fn needs_block_scope(stmt: Node<'_>, cx: &Cx<'_, '_>) -> bool {
    match stmt.kind() {
        "defer_statement" | "using_statement" | "labeled_statement" => true,
        "assignment_statement" if has_operator(stmt, cx, ":=") => true,
        "assignment_statement" | "update_statement" if text(cx, stmt).contains("context") => {
            let mut roots = Vec::new();
            super::items::write_roots_head(stmt, cx, &mut roots);
            roots.into_iter().any(|(name, _)| name == "context")
        }
        kind => kind.ends_with("_declaration"),
    }
}

pub(crate) fn redundant_else(n: Node<'_>, cx: &Cx<'_, '_>) -> Option<Pos> {
    if n.kind() != "if_statement" {
        return None;
    }
    if child_by_field(n, "initializer").is_some() {
        return None;
    }
    if named_children(n)
        .iter()
        .any(|c| c.kind() == "else_if_clause" || c.kind() == "else_when_clause")
    {
        return None;
    }
    let consequence = consequence_block(n)?;
    let mut cons = Vec::new();
    stmts_of(consequence, &mut cons);
    let last = cons.into_iter().rev().find(|n| executable(*n))?;
    if !is_terminal(last) {
        return None;
    }
    let alternative = else_block(n)?;
    let mut pending = Vec::new();
    stmts_of(alternative, &mut pending);
    let mut found = false;
    while let Some(stmt) = pending.pop() {
        if !executable(stmt) {
            continue;
        }
        if needs_block_scope(stmt, cx) {
            return None;
        }
        found = true;
        if !matches!(
            stmt.kind(),
            "when_statement" | "else_when_clause" | "else_clause"
        ) {
            continue;
        }
        for part in named_children(stmt) {
            match part.kind() {
                "block" => stmts_of(part, &mut pending),
                _ => pending.push(part),
            }
        }
    }
    if !found {
        return None;
    }
    let clause = else_clause_of(n)?;
    for i in 0..clause.child_count() {
        if clause
            .child(i)
            .is_some_and(|c| !c.is_named() && text(cx, c) == "else")
        {
            return clause.child(i).map(pos_of);
        }
    }
    Some(pos_of(clause))
}

/// `err` in `if err != nil` or `if err != .None`.
fn checked_error<'s>(cx: &Cx<'_, 's>, condition: Node<'_>) -> Option<&'s str> {
    if condition.kind() != "binary_expression"
        || child_by_field(condition, "operator").is_none_or(|op| text(cx, op) != "!=")
    {
        return None;
    }
    let left = child_by_field(condition, "left").filter(|left| left.kind() == "identifier")?;
    let right = child_by_field(condition, "right")?;
    matches!(text(cx, right), "nil" | ".None").then(|| text(cx, left))
}

struct Assignment<'a> {
    declaration: Option<Node<'a>>,
    call: Option<(Node<'a>, usize)>,
}

/// The targets a declaration or assignment names before its `:`, `:=`, or
/// `=`, and the values it assigns, both in source order.
fn assignment_parts<'a>(cx: &Cx<'_, '_>, stmt: Node<'a>) -> (Vec<Node<'a>>, Vec<Node<'a>>) {
    let mut targets = Vec::new();
    let mut values = Vec::new();
    let mut separated = false;
    let mut assigned = false;
    let mut cursor = stmt.walk();
    for child in stmt.children(&mut cursor) {
        if !child.is_named() {
            let token = text(cx, child);
            if assigned && token == "?" {
                values.push(child);
            }
            separated |= matches!(token, ":" | ":=" | "=");
            assigned |= matches!(token, ":=" | "=");
        } else if executable(child) && !matches!(child.kind(), "attributes" | "tag") {
            if assigned {
                values.push(child);
            } else if !separated {
                targets.push(child);
            }
        }
    }
    (targets, values)
}

/// A sole call supplies all targets; parallel values supply one target each.
/// Keep qualification intact so a method cannot resolve to a local procedure.
fn assigned_call<'a>(values: &[Node<'a>], targets: usize, at: usize) -> Option<(Node<'a>, usize)> {
    let (mut value, index) = match values {
        [value] => (*value, at),
        _ if values.len() == targets => (values[at], 0),
        _ => return None,
    };
    while value.kind() == "parenthesized_expression" {
        value = find_named_child(value, executable)?;
    }
    if value.kind() == "tagged_call_expression" {
        value = last_named_child(value)?;
    }
    let mut tail = value;
    while tail.kind() == "member_expression" {
        tail = last_named_child(tail)?;
    }
    matches!(tail.kind(), "call_expression" | "selector_call_expression").then_some((value, index))
}

fn assignment_to<'a>(cx: &Cx<'_, '_>, stmt: Node<'a>, bound: &str) -> Option<Assignment<'a>> {
    if !matches!(
        stmt.kind(),
        "assignment_statement" | "var_declaration" | "variable_declaration"
    ) {
        return None;
    }
    let (targets, values) = assignment_parts(cx, stmt);
    let at = targets
        .iter()
        .position(|target| text(cx, *target) == bound)?;
    let declares = stmt.kind() != "assignment_statement" || has_operator(stmt, cx, ":=");
    Some(Assignment {
        declaration: declares.then_some(stmt),
        call: assigned_call(&values, targets.len(), at),
    })
}

#[derive(Default)]
struct Writes {
    declaration: Option<Range<usize>>,
    sites: Vec<Range<usize>>,
}

fn scope_writes<'s>(cx: &Cx<'_, 's>, scope: Node<'_>) -> HashMap<&'s str, Writes> {
    let mut writes: HashMap<&str, Writes> = HashMap::new();
    let mut statements = Vec::new();
    stmts_of(scope, &mut statements);
    for stmt in statements {
        if !matches!(
            stmt.kind(),
            "assignment_statement" | "var_declaration" | "variable_declaration"
        ) {
            continue;
        }
        let declares = stmt.kind() != "assignment_statement" || has_operator(stmt, cx, ":=");
        for target in super::items::names_before_sep(cx, stmt, &[":", ":=", "="]) {
            let entry = writes.entry(text(cx, target)).or_default();
            if declares {
                entry.declaration = Some(stmt.byte_range());
            }
            entry.sites.push(stmt.byte_range());
        }
    }
    writes
}

pub(crate) struct Procedures<'s> {
    declarations: HashMap<&'s str, Option<Range<usize>>>,
    shadowed: RefCell<HashMap<usize, Option<HashSet<&'s str>>>>,
    bindings: RefCell<HashMap<usize, HashMap<&'s str, Writes>>>,
}

impl<'s> Procedures<'s> {
    fn collect(cx: &Cx<'_, 's>, root: Node<'_>) -> Self {
        let mut procedures = Self {
            declarations: HashMap::new(),
            shadowed: RefCell::default(),
            bindings: RefCell::default(),
        };
        let mut pending = vec![root];
        while let Some(container) = pending.pop() {
            let branch = matches!(
                container.kind(),
                "when_statement" | "else_when_clause" | "else_clause"
            );
            let mut cursor = container.walk();
            for node in container.named_children(&mut cursor) {
                match node.kind() {
                    "when_statement" | "else_when_clause" | "else_clause" | "statement" => {
                        pending.push(node)
                    }
                    "block" if branch => pending.push(node),
                    _ => procedures.record(cx, node),
                }
            }
        }
        procedures
    }

    fn record(&mut self, cx: &Cx<'_, 's>, node: Node<'_>) {
        match node.kind() {
            "procedure_declaration" => {
                let Some(name) = first_named_child_matching(node, &["identifier"]) else {
                    return;
                };
                self.declarations
                    .entry(text(cx, name))
                    .and_modify(|entry| *entry = None)
                    .or_insert_with(|| Some(node.byte_range()));
            }
            "const_declaration"
            | "const_type_declaration"
            | "overloaded_procedure_declaration"
            | "variable_declaration"
            | "var_declaration"
            | "assignment_statement" => {
                for name in super::items::names_before_sep(cx, node, &[":", ":=", "::", "="]) {
                    self.declarations.insert(text(cx, name), None);
                }
            }
            _ => {}
        }
    }

    fn unshadowed(&self, cx: &Cx<'_, 's>, scope: Node<'_>, name: &str) -> Option<&Range<usize>> {
        let range = self.declarations.get(name)?.as_ref()?;
        let mut scopes = self.shadowed.borrow_mut();
        let shadowed = scopes
            .entry(scope.id())
            .or_insert_with(|| local_bindings(cx, scope));
        (!shadowed.as_ref()?.contains(name)).then_some(range)
    }
}

fn local_bindings<'s>(cx: &Cx<'_, 's>, scope: Node<'_>) -> Option<HashSet<&'s str>> {
    let mut names = HashSet::new();
    let mut stack = vec![scope];
    while let Some(node) = stack.pop() {
        let kind = node.kind();
        let mut declaring = match kind {
            "assignment_statement" => has_operator(node, cx, ":="),
            "parameter" | "parameters" | "named_type" => true,
            _ => kind.ends_with("_declaration"),
        };
        let mut cursor = node.walk();
        for child in node.children(&mut cursor) {
            match child.kind() {
                "using" | "using_statement" => return None,
                "procedure" => continue,
                ":" | ":=" | "::" | "=" => declaring = false,
                "identifier" if declaring => {
                    names.insert(text(cx, child));
                }
                "in" if kind != "binary_expression" => names.extend(
                    super::items::names_before_sep(cx, node, &["in"])
                        .into_iter()
                        .map(|name| text(cx, name)),
                ),
                _ => {}
            }
            if child.kind() == "type"
                && matches!(kind, "parameter" | "parameters" | "tuple_type")
                && let Some(shared_name) = first_named_child_matching(child, &["identifier"])
            {
                names.insert(text(cx, shared_name));
            }
            if child.is_named() && child.child_count() != 0 {
                stack.push(child);
            }
        }
    }
    Some(names)
}

fn call_result<'t>(cx: &Cx<'t, '_>, call: Node<'_>, index: usize) -> Option<Node<'t>> {
    if call.kind() != "call_expression" {
        return None;
    }
    let callee = child_by_field(call, "function").filter(|f| f.kind() == "identifier")?;
    let name = text(cx, callee);
    let scope = cx.ancestors().find(|node| node.kind() == "procedure")?;
    let root = cx.root()?;
    let procedures = cx.odin_procedures(|| Procedures::collect(cx, root));
    let range = procedures.unshadowed(cx, scope, name)?;
    let declaration = root.named_descendant_for_byte_range(range.start, range.end)?;
    let procedure = first_named_child_matching(declaration, &["procedure"])?;
    result_type(
        first_named_child_matching(procedure, &["type", "named_type"])?,
        index,
    )
}

impl<'s> Procedures<'s> {
    fn block_assignment<'t>(
        &self,
        cx: &Cx<'t, 's>,
        scope: Node<'t>,
        before: usize,
        name: &str,
    ) -> Option<Assignment<'t>> {
        let mut bindings = self.bindings.borrow_mut();
        let index = bindings
            .entry(scope.id())
            .or_insert_with(|| scope_writes(cx, scope));
        let writes = index.get(name)?;
        let end = writes.sites.partition_point(|r| r.start < before);
        let last = writes.sites[..end].last()?;
        let node = |r: &Range<usize>| scope.named_descendant_for_byte_range(r.start, r.end);
        let mut source = assignment_to(cx, node(last)?, name)?;
        source.declaration = writes
            .declaration
            .as_ref()
            .filter(|r| r.start < before)
            .and_then(node);
        Some(source)
    }
}

fn visible_assignment<'t>(cx: &Cx<'t, '_>, n: Node<'t>, bound: &str) -> Option<Assignment<'t>> {
    let mut source = child_by_field(n, "initializer").and_then(|s| assignment_to(cx, s, bound));
    let mut before = n.start_byte();
    for scope in cx.ancestors().take_while(|s| s.kind() != "procedure") {
        if source.as_ref().is_some_and(|s| s.declaration.is_some()) {
            break;
        }
        let outer = match scope.kind() {
            "block" | "switch_case" | "switch_statement" => {
                let root = cx.root()?;
                cx.odin_procedures(|| Procedures::collect(cx, root))
                    .block_assignment(cx, scope, before, bound)
            }
            _ => child_by_field(scope, "initializer").and_then(|s| assignment_to(cx, s, bound)),
        };
        before = scope.start_byte();
        if let Some(outer) = outer {
            match &mut source {
                None => source = Some(outer),
                Some(inner) => inner.declaration = outer.declaration,
            }
        }
    }
    source
}

fn checked_binding<'t>(cx: &Cx<'t, '_>, n: Node<'t>, bound: &str) -> Option<bool> {
    let source = visible_assignment(cx, n, bound);
    let annotation = match source.as_ref().and_then(|s| s.declaration) {
        Some(stmt) => first_named_child_matching(stmt, &["type"]).map(|ty| (ty, false)),
        None => signature_annotation(cx, bound),
    };
    let result = annotation.is_some_and(|(_, result)| result);
    if let Some(error) = annotation.and_then(|(ty, _)| error_evidence(cx, ty)) {
        return error.then_some(result);
    }
    if bound != "err" && !bound.ends_with("_err") {
        return None;
    }
    let (call, index) = source?.call?;
    if annotation.is_none()
        && let Some(ty) = call_result(cx, call, index)
        && error_evidence(cx, ty) == Some(false)
    {
        return None;
    }
    Some(result)
}

fn in_deferred_cleanup(cx: &Cx<'_, '_>) -> bool {
    let mut outer = cx.ancestors().peekable();
    while let Some(mut node) = outer.next() {
        if node.kind() == "defer_statement" {
            return true;
        }
        if node.kind() != "procedure" {
            continue;
        }
        while let Some(paren) = outer.next_if(|parent| parent.kind() == "parenthesized_expression")
        {
            node = paren;
        }
        let Some(call) = outer.next() else {
            return false;
        };
        if call.kind() != "call_expression" || child_by_field(call, "function") != Some(node) {
            return false;
        }
    }
    false
}

/// `return err` propagates the checked error, as does a bare `return` when
/// it is a named result that this check did not shadow.
fn handler_stmt<'s>(cx: &Cx<'_, 's>, s: Node<'_>, bound: &str, result: bool) -> Stmt<'s> {
    if s.kind() == "return_statement" {
        let values: Vec<Node<'_>> = named_children(s)
            .into_iter()
            .filter(|value| executable(*value) && value.kind() != "tag")
            .collect();
        let propagates = if values.is_empty() {
            result
        } else {
            values
                .iter()
                .any(|value| value.kind() == "identifier" && text(cx, *value) == bound)
        };
        return if propagates {
            Stmt::Rethrow
        } else {
            Stmt::Other
        };
    }
    match statement_callee(cx, s) {
        Some(callee) => Stmt::Call {
            callee,
            kind: CallKind::Plain,
        },
        None => Stmt::Other,
    }
}

/// A checked binding must have an explicit error type or an error name and
/// a call result whose declared type does not rule out an error.
pub(crate) fn handler<'s>(n: Node<'_>, cx: &Cx<'_, 's>) -> Option<Handler<'s>> {
    if n.kind() != "if_statement" {
        return None;
    }
    let bound = checked_error(cx, child_by_field(n, "condition")?)?;
    let result = checked_binding(cx, n, bound)?;
    let consequence = child_by_field(n, "consequence")
        .or_else(|| named_children(n).into_iter().find(|c| c.kind() == "block"))?;
    let mut body = Vec::new();
    if consequence.kind() == "block" {
        stmts_of(consequence, &mut body);
    } else {
        body.push(consequence);
    }
    let stmts = body
        .into_iter()
        .filter(|s| executable(*s))
        .map(|s| handler_stmt(cx, s, bound, result))
        .collect();
    Some(Handler {
        pos: pos_of(n),
        stmts,
        has_else: any_named_child(n, |c| matches!(c.kind(), "else_clause" | "else_if_clause")),
        try_imports_only: false,
        in_cleanup: in_deferred_cleanup(cx),
    })
}
