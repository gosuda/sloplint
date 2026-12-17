//! Lexical lookup of Lean local bindings over the walker's open ancestors.
//!
//! Each scope's statement, pattern and handler bindings are collected once
//! and searched by name, not by rescanning the surrounding blocks.

use sloplint_core::facts::Pos;
use tree_sitter::Node;

use super::funcs::BINDER_KINDS;
use super::normalize;
use crate::hooks::{Cx, DeclPieces, child_by_field, find_named_child, pos_of, slice, text};

type Binding = (usize, usize, Pos);

/// Visits the identifiers a binding pattern introduces until `found` holds.
fn any_binder(pattern: Node<'_>, found: &mut impl FnMut(Node<'_>) -> bool) -> bool {
    if pattern.kind() == "identifier" {
        return found(pattern);
    }
    let mut cursor = pattern.walk();
    pattern
        .named_children(&mut cursor)
        .any(|child| any_binder(child, &mut *found))
}

fn field_any(node: Node<'_>, field: &str, found: &mut impl FnMut(Node<'_>) -> bool) -> bool {
    let mut cursor = node.walk();
    node.children_by_field_name(field, &mut cursor)
        .any(|pattern| any_binder(pattern, &mut *found))
}

pub(super) fn component(name: &str) -> &str {
    name.strip_prefix('«')
        .and_then(|s| s.strip_suffix('»'))
        .unwrap_or(name)
}

fn field_binds(cx: &Cx<'_, '_>, node: Node<'_>, field: &str, name: &str) -> bool {
    field_any(node, field, &mut |id| component(text(cx, id)) == name)
}

fn binding(id: Node<'_>) -> Binding {
    (id.start_byte(), id.byte_range().len(), pos_of(id))
}

fn record_binding(cx: &Cx<'_, '_>, id: Node<'_>, names: &mut Vec<Binding>) -> bool {
    if !normalize::synthetic_name(cx, id) {
        names.push(binding(id));
    }
    false
}

fn named<'s>(cx: &Cx<'_, 's>, &(start, len, _): &Binding) -> &'s str {
    component(slice(cx.src, start, start + len))
}

/// Orders bindings by name, then position, so one search finds the first
/// binding of a name.
fn by_name(cx: &Cx<'_, '_>, mut names: Vec<Binding>) -> DeclPieces {
    names.sort_unstable_by(|left, right| {
        named(cx, left)
            .cmp(named(cx, right))
            .then(left.0.cmp(&right.0))
    });
    DeclPieces {
        skipped: false,
        names,
    }
}

fn first_binding(cx: &Cx<'_, '_>, bindings: &DeclPieces, name: &str) -> Option<usize> {
    let at = bindings
        .names
        .partition_point(|binding| named(cx, binding) < name);
    bindings
        .names
        .get(at)
        .filter(|binding| named(cx, binding) == name)
        .map(|&(start, _, _)| start)
}

enum BinderContext {
    Parameter,
    Guard,
}

fn bind_parenthesized_pattern(pattern: Node<'_>, bind: &mut impl FnMut(Node<'_>) -> bool) {
    let mut cursor = pattern.walk();
    let mut names = pattern
        .children_by_field_name("name", &mut cursor)
        .peekable();
    if let Some(variable) = names.next()
        && names.peek().is_none()
    {
        any_binder(variable, bind);
    }
    for argument in names {
        any_binder(argument, bind);
    }
}

fn bind_group(group: Node<'_>, context: BinderContext, bind: &mut impl FnMut(Node<'_>) -> bool) {
    let mut cursor = group.walk();
    for binder in group.named_children(&mut cursor) {
        match binder.kind() {
            "identifier" | "tuple_binder" | "anon_ctor_binder" => {
                any_binder(binder, bind);
            }
            "explicit_binder" if matches!(context, BinderContext::Guard) => {
                bind_parenthesized_pattern(binder, bind);
            }
            kind if BINDER_KINDS.contains(&kind) => {
                field_any(binder, "name", bind);
            }
            _ => {}
        }
    }
}

/// The grammar parses `if let C x y := v` as a `let` named `C` with
/// parameters `x y`. They bind in `then`, not in the scrutinee `v`.
fn guard_pattern(scope: Node<'_>) -> Option<Node<'_>> {
    let cond = child_by_field(scope, "cond")?;
    (cond.kind() == "let" && child_by_field(cond, "body").is_none()).then_some(cond)
}

fn guard_bindings(cx: &Cx<'_, '_>, scope: Node<'_>) -> DeclPieces {
    let mut names = Vec::new();
    if let Some(pattern) = guard_pattern(scope) {
        let mut bind = |id: Node<'_>| record_binding(cx, id, &mut names);
        if let Some(args) = find_named_child(pattern, |node| node.kind() == "binders") {
            bind_group(args, BinderContext::Guard, &mut bind);
        } else {
            field_any(pattern, "name", &mut bind);
        }
    }
    by_name(cx, names)
}

/// `if h : c then t else e` binds `h` in both branches, never in `c`.
/// Unlike a successful `if let` pattern, which binds only in `then`.
fn hyp_binds(cx: &Cx<'_, '_>, scope: Node<'_>, name: &str) -> bool {
    field_binds(cx, scope, "hyp", name)
}

/// The grammar folds `let x := v; rest` into one term even in a `do`
/// sequence. Follow consecutive declarations only, never a value, fallback
/// or nested expression.
fn declaration_chain(
    cx: &Cx<'_, '_>,
    scope: Node<'_>,
    mut declaration: Node<'_>,
    bind: &mut impl FnMut(Node<'_>) -> bool,
) {
    if !matches!(scope.kind(), "do_block" | "for_loop" | "do_try")
        && child_by_field(declaration, "body").is_some()
    {
        return;
    }
    loop {
        field_any(declaration, "name", bind);
        if normalize::is_obtain(cx, declaration)
            && let Some(binders) = find_named_child(declaration, |node| node.kind() == "binders")
        {
            bind_group(binders, BinderContext::Parameter, bind);
        }
        let Some(body) = child_by_field(declaration, "body")
            .filter(|body| matches!(body.kind(), "let" | "have"))
        else {
            break;
        };
        declaration = body;
    }
}

fn is_guard_pattern(cx: &Cx<'_, '_>, scope: Node<'_>) -> bool {
    scope.kind() == "let"
        && cx
            .parent_of(scope)
            .and_then(guard_pattern)
            .is_some_and(|pattern| pattern.id() == scope.id())
}

/// The `try` and `finally` sequences share one parent but not their locals.
/// Remember the region of each child in one pass over that parent.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Region {
    Body,
    Catch,
    Finally,
}

fn region(cx: &Cx<'_, '_>, scope: Node<'_>, child: Node<'_>) -> Region {
    if scope.kind() != "do_try" {
        return Region::Body;
    }
    let section = cx
        .members
        .state_before(scope, child, |node| match node.kind() {
            "catch" => Some(false),
            "finally" => Some(true),
            _ => None,
        });
    match section {
        None => Region::Body,
        Some(false) => Region::Catch,
        Some(true) => Region::Finally,
    }
}

fn statement_bindings(cx: &Cx<'_, '_>, scope: Node<'_>, target: Region) -> DeclPieces {
    let mut names = Vec::new();
    let mut bind = |id: Node<'_>| record_binding(cx, id, &mut names);
    let mut cursor = scope.walk();
    let mut more = cursor.goto_first_child();
    while more {
        let sibling = cursor.node();
        match sibling.kind() {
            "binders" if !is_guard_pattern(cx, scope) => {
                bind_group(sibling, BinderContext::Parameter, &mut bind);
            }
            "let" | "have"
                if matches!(cursor.field_name(), Some("stmt" | "inline"))
                    && region(cx, scope, sibling) == target =>
            {
                declaration_chain(cx, scope, sibling, &mut bind);
            }
            kind if BINDER_KINDS.contains(&kind) => {
                field_any(sibling, "name", &mut bind);
            }
            _ => {}
        }
        more = cursor.goto_next_sibling();
    }
    by_name(cx, names)
}

/// `for` binders scope over the statements after `do`, never over the
/// iterated ranges before it.
fn loop_binds(cx: &Cx<'_, '_>, scope: Node<'_>, child: Node<'_>, name: &str) -> bool {
    let mut cursor = scope.walk();
    let mut more = cursor.goto_first_child();
    let mut bound = false;
    while more && cursor.node().kind() != "do" {
        let node = cursor.node();
        match cursor.field_name() {
            Some("range") if node.id() == child.id() => return false,
            Some("name") => {
                bound = bound || any_binder(node, &mut |id| component(text(cx, id)) == name)
            }
            _ => {}
        }
        more = cursor.goto_next_sibling();
    }
    bound
}

/// Each `catch` arm binds its own pattern immediately before the arrow.
/// A single, optionally typed handler has a separate `name` field.
fn catch_binds(cx: &Cx<'_, '_>, scope: Node<'_>, earlier: &[Node<'_>], name: &str) -> bool {
    let mut previous = earlier
        .iter()
        .rev()
        .copied()
        .filter(|node| !node.is_extra());
    let Some(arrow) = previous.next().filter(|n| matches!(n.kind(), "=>" | "↦")) else {
        return false;
    };
    cx.members.decl_pieces(
        arrow,
        || {
            let mut names = Vec::new();
            if let Some(pattern) = child_by_field(scope, "name").or_else(|| previous.next()) {
                any_binder(pattern, &mut |id: Node<'_>| {
                    record_binding(cx, id, &mut names)
                });
            }
            by_name(cx, names)
        },
        |bindings| first_binding(cx, bindings, name).is_some(),
    )
}

fn anonymous_binding_before(
    cx: &Cx<'_, '_>,
    scope: Node<'_>,
    child: Node<'_>,
    target: Region,
) -> bool {
    let mut cursor = scope.walk();
    for sibling in scope.named_children(&mut cursor) {
        if sibling.start_byte() >= child.start_byte() {
            break;
        }
        if region(cx, scope, sibling) == target
            && normalize::anonymous_binding(cx, sibling).is_some()
        {
            return true;
        }
    }
    false
}

/// The `do_try` node keys its body and the `try` keyword keys its `finally`
/// sequence. Each handler uses its own arrow.
fn earlier_binds(cx: &Cx<'_, '_>, scope: Node<'_>, level: &[Node<'_>], name: &str) -> bool {
    let Some((&child, earlier)) = level.split_last() else {
        return false;
    };
    let Some(&first) = earlier.first() else {
        return false;
    };
    let target = region(cx, scope, child);
    if name == "this" && anonymous_binding_before(cx, scope, child, target) {
        return true;
    }
    let key = match target {
        Region::Body => scope,
        Region::Finally => first,
        Region::Catch => return catch_binds(cx, scope, earlier, name),
    };
    cx.members.decl_pieces(
        key,
        || statement_bindings(cx, scope, target),
        |bindings| {
            first_binding(cx, bindings, name).is_some_and(|start| start < child.start_byte())
        },
    )
}

/// True when `name` resolves to an enclosing binder, declaration, loop
/// variable, successful pattern or handler variable.
pub(super) fn is_local(cx: &Cx<'_, '_>, name: &str) -> bool {
    let name = component(name);
    cx.levels.windows(2).any(|pair| {
        let (Some(&scope), Some(&child)) = (pair[0].last(), pair[1].last()) else {
            return false;
        };
        let child_in = |field: &str| {
            let mut cursor = scope.walk();
            scope
                .children_by_field_name(field, &mut cursor)
                .any(|node| node.id() == child.id())
        };
        match scope.kind() {
            "module" => false,
            "let" | "have" if child_in("body") => {
                field_binds(cx, scope, "name", name)
                    || (name == "this" && normalize::anonymous_binding(cx, scope).is_some())
            }
            "if_then_else" => {
                let in_then = child_in("then");
                (in_then
                    && cx.members.decl_pieces(
                        scope,
                        || guard_bindings(cx, scope),
                        |bindings| first_binding(cx, bindings, name).is_some(),
                    ))
                    || ((in_then || child_in("else")) && hyp_binds(cx, scope, name))
            }
            "for_loop" if loop_binds(cx, scope, child, name) => true,
            "match_alt" => child_in("body") && field_binds(cx, scope, "pattern", name),
            _ => earlier_binds(cx, scope, &pair[1], name),
        }
    })
}

#[cfg(test)]
mod tests {
    use sloplint_core::lang::Lang;
    use sloplint_core::role::CodeRole;

    use crate::{CustomRules, FileInput, Parsers, analyze};

    /// Lean 4.36 elaborates this source only when each `IO.sleep` with a
    /// string argument resolves to a shadowing `Clock` and each numeric one
    /// to the real `IO.sleep`: an earlier `let`, a `for` body, and a
    /// `catch` handler shadow `IO`, while a later `let`, the loop range, the
    /// `try` block, and the statements after the loop and the `try` do not.
    #[test]
    fn local_lookup_follows_lean_scoping() {
        let input = FileInput {
            lang: Lang::Lean,
            path: "tests/lookup.lean",
            source: "structure Clock where
  sleep : String → IO Unit

def clocksAfter (_ : BaseIO Unit) : List Clock := []

def delay (clock : Clock) : ExceptT Clock IO Unit := do
  IO.sleep 1
  let tick := clock
  let IO := tick
  let alpha := clock
  IO.sleep \"two\"
  let IO := alpha
  IO.sleep \"three\"

def loop : IO Unit := do
  for IO in clocksAfter (IO.sleep 4) do
    IO.sleep \"five\"
  IO.sleep 6

def guarded (clock : Clock) : ExceptT Clock IO Unit := do
  try
    IO.sleep 7
    throw clock
  catch IO => IO.sleep \"eight\"
  IO.sleep 9

inductive W where
  | IO (n : Nat)
namespace W
def test (v : Option W) : _root_.IO Unit := do
  if let some (IO n) := v then IO.sleep 10 else pure ()
end W

def patterns (v : Option Clock) (pair : Option (Clock × Clock)) : IO Unit := do
  if let some IO := v then IO.sleep \"bare\" else pure ()
  if let some (IO) := v then IO.sleep \"paren\" else pure ()
  if let some (IO : Clock) := v then IO.sleep \"typed\" else pure ()
  if let some (Prod.mk IO _) := pair then IO.sleep \"first\" else pure ()
  if let some (Prod.mk _ IO) := pair then IO.sleep \"last\" else pure ()

def grouped (IO other : Clock) : _root_.IO Unit := IO.sleep \"parameter\"
",
            role: CodeRole::Library,
        };
        let rules = CustomRules::compile(&[]).expect("empty rule set");
        let analysis = analyze(&mut Parsers::new(), &input, &rules);
        assert_eq!(analysis.parse_error, None);
        let lines: Vec<u32> = analysis
            .facts
            .blocking_sleeps
            .iter()
            .map(|pos| pos.line)
            .collect();
        assert_eq!(lines, [7, 16, 18, 22, 25, 31]);
    }
}
