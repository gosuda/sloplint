//! Lean call, argument-shape, sleep, and runtime-name lookup heads.

use super::scope;
use crate::hooks::{CallHead, Cx, child_by_field, find_named_child, narrow, pos_of, text, trimmed};
use sloplint_core::facts::{Arg, ArgShape, CallKind, Pos};
use sloplint_core::text::{longest_static_chunk, longest_static_chunk_interp};
use tree_sitter::Node;

/// Flatten `f x y` (`app(app(f, x), y)`) to the head term and the
/// argument list in order.
pub(super) fn flatten_app<'a>(n: Node<'a>) -> (Node<'a>, Vec<Node<'a>>) {
    let mut head = n;
    let mut reversed = Vec::new();
    while head.kind() == "app" {
        let Some(fun) = child_by_field(head, "fn") else {
            break;
        };
        if let Some(arg) = child_by_field(head, "arg") {
            reversed.push(arg);
        }
        head = fun;
    }
    reversed.reverse();
    (head, reversed)
}

fn lean_callee_root(callee: &str) -> Option<&str> {
    super::items::components(callee)
        .next()
        .filter(|name| !name.is_empty())
}

/// Interpolation holes and complete escape sequences break literal runs.
/// Count the Unicode characters between their parsed spans, leaving `%`
/// literal and excluding every digit of fixed-width escape spellings.
/// Incomplete string boundaries use the shared recovery-tree scanner.
fn lean_interpolated_static(cx: &Cx<'_, '_>, arg: Node<'_>) -> u32 {
    let raw = text(cx, arg);
    let Some(rest) = raw
        .strip_prefix("s!\"")
        .or_else(|| raw.strip_prefix("m!\""))
    else {
        return longest_static_chunk_interp(raw);
    };
    let Some(inner) = rest.strip_suffix('"') else {
        return longest_static_chunk_interp(raw);
    };
    let base = arg.start_byte() + (raw.len() - rest.len());
    let mut best = 0u32;
    let mut pos = 0usize;
    let mut cursor = arg.walk();
    for child in arg.named_children(&mut cursor) {
        if !matches!(child.kind(), "interpolation" | "escape_sequence") {
            continue;
        }
        let start = child.start_byte().saturating_sub(base).min(inner.len());
        let end = child.end_byte().saturating_sub(base).min(inner.len());
        if start > pos
            && let Some(gap) = inner.get(pos..start)
        {
            best = best.max(narrow(gap.chars().count()));
        }
        pos = pos.max(end);
    }
    if let Some(gap) = inner.get(pos..) {
        best = best.max(narrow(gap.chars().count()));
    }
    best
}

fn lean_arg_shape<'s>(cx: &Cx<'_, 's>, arg: Node<'_>) -> ArgShape<'s> {
    match arg.kind() {
        "str_lit" | "raw_string" => {
            let raw = text(cx, arg);
            let inner = raw
                .strip_prefix('r')
                .unwrap_or(raw)
                .trim_matches('#')
                .strip_prefix('"')
                .and_then(|s| s.strip_suffix('"'))
                .unwrap_or(raw);
            ArgShape::Str {
                longest_static: longest_static_chunk(&[inner]),
            }
        }
        "interpolated_str" => ArgShape::Concat {
            longest_static: lean_interpolated_static(cx, arg),
        },
        "list_lit" | "array_lit" => ArgShape::Collection,
        "identifier" => ArgShape::Ident(text(cx, arg)),
        _ => ArgShape::Other,
    }
}

/// `f a` inside `f a b` is the function of the enclosing application, not a
/// call of its own: Lean's `app` holds every argument of one call.
fn applied(cx: &Cx<'_, '_>, n: Node<'_>) -> bool {
    cx.parent().is_some_and(|parent| {
        parent.kind() == "app" && child_by_field(parent, "fn").is_some_and(|f| f.id() == n.id())
    })
}

pub(crate) fn call_head<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> Option<CallHead<'s>> {
    if n.kind() != "app" || applied(cx, n) {
        return None;
    }
    let (head, args) = flatten_app(n);
    if head.kind() == "cdot" && cx.parent().is_some_and(|parent| parent.kind() == "by") {
        return None;
    }
    let callee = if head.kind() == "identifier" {
        text(cx, head)
    } else {
        trimmed(cx, head)
    };
    let simple = head.kind() == "identifier";
    Some(CallHead {
        callee,
        kind: CallKind::Plain,
        callee_root: lean_callee_root(callee),
        is_simple_path: simple,
        initializes_binding: false,
        args: args
            .into_iter()
            .map(|arg| Arg {
                shape: lean_arg_shape(cx, arg),
                start_line: narrow(arg.start_position().row) + 1,
                end_line: narrow(arg.end_position().row) + 1,
            })
            .collect(),
    })
}

fn unparen(mut term: Node<'_>) -> Option<Node<'_>> {
    while term.kind() == "paren" {
        term = child_by_field(term, "arg_value")
            .or_else(|| find_named_child(term, |child| !child.is_extra()))?;
    }
    Some(term)
}

pub(crate) fn sleep(cx: &Cx<'_, '_>, n: Node<'_>) -> Option<Pos> {
    let head = unparen(child_by_field(n, "fn")?)?;
    if head.kind() != "identifier" {
        return None;
    }
    match text(cx, head) {
        "_root_.IO.sleep" => {}
        "IO.sleep" if !scope::is_local(cx, "IO") => {}
        _ => return None,
    }
    let delay = unparen(child_by_field(n, "arg")?)?;
    if delay.kind() == "num_lit" {
        let raw = text(cx, delay);
        let digits = match raw.as_bytes() {
            [b'0', b'x' | b'X' | b'o' | b'O' | b'b' | b'B', ..] => &raw[2..],
            _ => raw,
        };
        if digits.bytes().all(|digit| matches!(digit, b'0' | b'_')) {
            return None;
        }
    }
    Some(pos_of(n))
}

/// `Lean.evalConst` and its checked and `Environment` forms run the constant
/// whose `Name` fills `constName`: the `(constName := …)` argument, else the
/// positional argument at `slot`; other named parameters leave the slot unknown.
/// A backtick literal names a constant that appears in the source.
pub(crate) fn dynamic(cx: &Cx<'_, '_>, n: Node<'_>) -> Option<&'static str> {
    if n.kind() != "app" || applied(cx, n) {
        return None;
    }
    let (head, args) = flatten_app(n);
    if head.kind() != "identifier" {
        return None;
    }
    let callee = text(cx, head);
    let qualified = callee.strip_prefix("_root_.").unwrap_or(callee);
    let (what, slot) = match qualified.strip_prefix("Lean.").unwrap_or(qualified) {
        "evalConst" => ("evalConst", 1),
        "evalConstCheck" => ("evalConstCheck", 2),
        "Environment.evalConst" => ("Environment.evalConst", 3),
        "Environment.evalConstCheck" => ("Environment.evalConstCheck", 4),
        _ => return None,
    };
    if scope::is_local(cx, lean_callee_root(callee)?) {
        return None;
    }
    let mut named = None;
    let mut positional = Vec::new();
    for &arg in &args {
        match child_by_field(arg, "arg_name").map(|param| text(cx, param)) {
            None => positional.push(arg),
            Some("constName") => named = child_by_field(arg, "arg_value"),
            Some("checkMeta") => {}
            Some(_) => return None,
        }
    }
    let name = match named {
        Some(name) => name,
        None => *positional.get(slot)?,
    };
    (unparen(name)?.kind() != "name_lit").then_some(what)
}

#[cfg(test)]
mod tests {
    use sloplint_core::facts::ArgShape;
    use sloplint_core::lang::Lang;
    use sloplint_core::role::CodeRole;

    use crate::{CustomRules, FileInput, Parsers, analyze};

    /// Lean parses `app` as `many1 argument` after the function, so
    /// `combine [1] (Nat.succ 1) 3` is one call with three arguments; the
    /// application inside the parenthesised argument is a call of its own.
    #[test]
    fn an_application_is_one_call_holding_every_argument() {
        let input = FileInput {
            lang: Lang::Lean,
            path: "src/total.lean",
            source: "def total : Nat := combine [1] (Nat.succ 1) 3\n",
            role: CodeRole::Library,
        };
        let rules = CustomRules::compile(&[]).expect("empty rule set");
        let analysis = analyze(&mut Parsers::new(), &input, &rules);
        assert_eq!(analysis.parse_error, None);
        let calls: Vec<_> = analysis
            .facts
            .calls
            .iter()
            .map(|call| (call.callee, call.args.len()))
            .collect();
        assert_eq!(calls, [("combine", 3), ("Nat.succ", 1)]);
        assert!(matches!(
            analysis.facts.calls[0].args[0].shape,
            ArgShape::Collection
        ));
    }
}
