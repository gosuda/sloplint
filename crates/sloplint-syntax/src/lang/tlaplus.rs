//! TLA+ (with PlusCal) adapter.
//!
//! The vendored `tree-sitter-tlaplus` grammar parses whole modules. TLA+
//! operator and function definitions are the function-like units; PlusCal
//! macros, procedures and processes are the statement-level units living
//! inside block comments. Quantifiers are the loop construct (TLA+ has no
//! statements to loop); proofs and conjunction/disjunction lists are
//! deliberately unmapped so idiomatic specification structure never counts
//! as code nesting or branches.

use crate::hooks::{
    CallHead, Cx, FunctionHead, LangHooks, ShadowKind, child_by_field, find_named_child,
    first_named_child_matching, named_children, narrow, pos_of, slice, text, trimmed,
};
use crate::spec::Role;
use sloplint_core::facts::{
    AmbientKind, Arg, ArgShape, AssertShape, Assertion, Barrel, CallKind, FieldCopy, Import, Pos,
    Visibility,
};
use sloplint_core::suppress::CommentText;
use tree_sitter::Node;

mod flow;
mod functions;
mod imports;

pub(crate) static TABLE: crate::lang::Table = &[
    ("operator_definition", Role::Function),
    ("function_definition", Role::Function),
    ("theorem", Role::Function),
    ("pcal_macro", Role::Function),
    ("pcal_procedure", Role::Function),
    ("pcal_process", Role::Function),
    ("if_then_else", Role::If),
    ("pcal_if", Role::If),
    ("pcal_either", Role::If),
    ("case", Role::Match),
    ("case_arm", Role::MatchArm),
    ("other_arm", Role::MatchArm),
    ("bounded_quantification", Role::Loop),
    ("unbounded_quantification", Role::Loop),
    ("pcal_while", Role::Loop),
    ("pcal_with", Role::With),
    ("bound_infix_op", Role::Call),
    ("bound_prefix_op", Role::Call),
    ("bound_postfix_op", Role::Call),
    ("bound_nonfix_op", Role::Call),
    ("bound_op", Role::Call),
    ("prefixed_op", Role::Call),
    ("function_evaluation", Role::Call),
    ("record_literal", Role::StructLit),
    ("pcal_macro_call", Role::Call),
    ("pcal_proc_call", Role::Call),
    ("extends", Role::Import),
    ("instance", Role::Import),
    ("variable_declaration", Role::Decl),
    ("constant_declaration", Role::Decl),
    ("recursive_declaration", Role::Decl),
    ("pcal_var_decl", Role::Decl),
    ("pcal_proc_var_decl", Role::Decl),
    ("pcal_assign", Role::Write),
    ("pcal_assert", Role::Assert),
    ("comment", Role::Comment),
    ("block_comment", Role::Comment),
];

pub(crate) static HOOKS: TlaplusHooks = TlaplusHooks;

pub(crate) struct TlaplusHooks;

const COMMENT_KINDS: &[&str] = &["comment", "block_comment"];

fn call_arg<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> Option<Arg<'s>> {
    // Inline comments are named children of calls but not arguments.
    if matches!(n.kind(), "comment" | "block_comment") {
        return None;
    }
    let shape = match n.kind() {
        "string" => {
            let raw = trimmed(cx, n);
            let inner = raw
                .strip_prefix('"')
                .and_then(|s| s.strip_suffix('"'))
                .unwrap_or(raw);
            ArgShape::Str {
                // The log-literal rule compares against a character count.
                longest_static: narrow(inner.chars().count()),
            }
        }
        "identifier" | "identifier_ref" => ArgShape::Ident(trimmed(cx, n)),
        "finite_set_literal" | "tuple_literal" | "record_literal" => ArgShape::Collection,
        _ => ArgShape::Other,
    };
    Some(Arg {
        shape,
        start_line: narrow(n.start_position().row) + 1,
        end_line: narrow(n.end_position().row) + 1,
    })
}

fn call_args<'s>(cx: &Cx<'_, 's>, call: Node<'_>, head: Node<'_>) -> Vec<Arg<'s>> {
    let mut cursor = call.walk();
    call.named_children(&mut cursor)
        .filter(|child| child.id() != head.id())
        .filter_map(|child| call_arg(cx, child))
        .collect()
}

fn initializes_binding(cx: &Cx<'_, '_>) -> bool {
    cx.ancestors()
        .find(|parent| parent.kind() != "parentheses")
        .is_some_and(|parent| {
            matches!(
                parent.kind(),
                "pcal_var_decl" | "pcal_proc_var_decl" | "pcal_with"
            )
        })
}

fn assignment_root(lhs: Node<'_>) -> Option<Node<'_>> {
    if lhs.kind() != "pcal_lhs" {
        return None;
    }
    first_named_child_matching(lhs, &["identifier_ref", "identifier"])
}

fn is_test_path(path: &str) -> bool {
    path.split('/')
        .any(|segment| segment == "test" || segment == "tests")
}

fn tlaplus_visibility(cx: &Cx<'_, '_>) -> Visibility {
    if cx
        .parent()
        .is_some_and(|parent| matches!(parent.kind(), "local_definition" | "let_in"))
    {
        Visibility::Private
    } else {
        Visibility::Exported
    }
}

fn whole_comment<'s>(n: Node<'_>, cx: &Cx<'_, 's>) -> Vec<CommentText<'s>> {
    vec![CommentText {
        start_line: pos_of(n).line,
        end_line: narrow(n.end_position().row) + 1,
        text: text(cx, n),
        enclosing: None,
    }]
}

/// Opening delimiter of a TLA+ block comment: the plain `(*` opener, or
/// the documentation `(*!` / `(**` one so a split documentation tail stays
/// excluded from directive comments.
fn block_opener(whole: &str) -> &'static str {
    if whole.starts_with("(*!") {
        "(*!"
    } else if whole.starts_with("(**") {
        "(**"
    } else {
        "(*"
    }
}

/// 1-based line holding the byte at `byte`, counted over `src`.
fn line_of(src: &str, byte: usize) -> u32 {
    narrow(
        src.as_bytes()[..byte]
            .iter()
            .filter(|&&b| b == b'\n')
            .count(),
    ) + 1
}

fn name_of<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> Option<(&'s str, Pos)> {
    let name = child_by_field(n, "name")?;
    Some((trimmed(cx, name), pos_of(name)))
}

impl LangHooks for TlaplusHooks {
    fn function<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>) -> Option<FunctionHead<'s>> {
        functions::function(n, cx)
    }

    fn redundant_else(&self, n: Node<'_>, cx: &Cx<'_, '_>) -> Option<Pos> {
        flow::redundant_else(n, cx)
    }

    fn assertion(&self, n: Node<'_>, _cx: &Cx<'_, '_>) -> Option<Assertion> {
        if n.kind() != "pcal_assert" {
            return None;
        }
        let mut condition = find_named_child(n, |child| !child.is_extra())?;
        while condition.kind() == "parentheses" {
            condition = find_named_child(condition, |child| !child.is_extra())?;
        }
        let shape = match condition.kind() {
            "identifier_ref" => AssertShape::BareName,
            "bound_infix_op"
                if matches!(child_by_field(condition, "symbol")?.kind(), "eq" | "neq") =>
            {
                AssertShape::TopEqNe
            }
            _ => AssertShape::Other,
        };
        Some(Assertion {
            pos: pos_of(n),
            has_message: false,
            comparison: shape == AssertShape::TopEqNe,
            shape,
            in_typecheck: false,
            value_is_bool_literal: condition.kind() == "boolean",
        })
    }

    fn call<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>) -> Option<CallHead<'s>> {
        match n.kind() {
            "bound_infix_op" | "bound_prefix_op" | "bound_postfix_op" | "bound_nonfix_op" => {
                let symbol = child_by_field(n, "symbol")?;
                let nonfix = n.kind() == "bound_nonfix_op";
                Some(CallHead {
                    callee: trimmed(cx, symbol),
                    kind: CallKind::Plain,
                    callee_root: None,
                    is_simple_path: false,
                    initializes_binding: nonfix && initializes_binding(cx),
                    args: if nonfix {
                        call_args(cx, n, symbol)
                    } else {
                        Vec::new()
                    },
                })
            }
            "bound_op" if cx.parent().is_some_and(|p| p.kind() == "prefixed_op") => None,
            "bound_op" | "prefixed_op" => {
                // prefixed_op(prefix: M!, op: bound_op(name, parameter...))
                // — the qualified call's arguments live inside the bound_op.
                let op = child_by_field(n, "op").unwrap_or(n);
                // `M!Spec`/`M!Nat` (no arguments) leave a leaf op child —
                // a bare identifier_ref or a number-set node — used as the
                // callee. Op children with their own children
                // (`M!+(a, b)` carries a bound_nonfix_op) are handled by
                // their own node arms, so no prefixed call is recorded.
                let name = child_by_field(op, "name")
                    .or_else(|| child_by_field(n, "name"))
                    .or_else(|| (op.named_child_count() == 0).then_some(op))?;
                let leaf = first_named_child_matching(name, &["identifier_ref", "identifier"])
                    .unwrap_or(name);
                // A plain application `Target(a, b)` is a simple path from
                // its head; qualified (`M!Target(a, b)`) and operator-symbol
                // applications keep the non-simple shape the passthrough
                // rule ignores.
                let callee = trimmed(cx, leaf);
                let plain = n.kind() == "bound_op"
                    && matches!(leaf.kind(), "identifier" | "identifier_ref");
                Some(CallHead {
                    callee,
                    kind: CallKind::Plain,
                    callee_root: plain.then_some(callee),
                    is_simple_path: plain,
                    initializes_binding: initializes_binding(cx),
                    args: call_args(cx, op, name),
                })
            }
            "function_evaluation" => {
                let head = find_named_child(n, |child| !child.is_extra())?;
                // `G[S]` applies a plain head; anything else (a record
                // selection, a parenthesized chain) is not a simple path.
                let callee = trimmed(cx, head);
                let plain = matches!(head.kind(), "identifier" | "identifier_ref");
                Some(CallHead {
                    callee,
                    kind: CallKind::Plain,
                    callee_root: plain.then_some(callee),
                    is_simple_path: plain,
                    initializes_binding: initializes_binding(cx),
                    args: call_args(cx, n, head),
                })
            }
            "pcal_macro_call" | "pcal_proc_call" => {
                let name = child_by_field(n, "name")?;
                Some(CallHead {
                    callee: trimmed(cx, name),
                    kind: CallKind::Plain,
                    callee_root: None,
                    is_simple_path: true,
                    initializes_binding: false,
                    args: call_args(cx, n, name),
                })
            }
            _ => None,
        }
    }

    fn struct_lit<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>) -> Option<FieldCopy<'s>> {
        if n.kind() != "record_literal" {
            return None;
        }
        let mut fields = 0;
        let mut source = None;
        let mut cursor = n.walk();
        let mut parts = n
            .named_children(&mut cursor)
            .filter(|part| !part.is_extra());
        while let Some(field) = parts.next() {
            if parts.next()?.kind() != "all_map_to" {
                return None;
            }
            let value = parts.next()?;
            if value.kind() != "record_value" {
                return None;
            }
            let mut cursor = value.walk();
            let mut access = value
                .named_children(&mut cursor)
                .filter(|part| !part.is_extra());
            let object = access.next()?;
            if object.kind() != "identifier_ref" || text(cx, access.next()?) != text(cx, field) {
                return None;
            }
            let copied = text(cx, object);
            if source.is_some_and(|known| known != copied) {
                return None;
            }
            source = Some(copied);
            fields += 1;
        }
        Some(FieldCopy {
            pos: pos_of(n),
            fields,
            source,
        })
    }

    fn decl_names<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>, out: &mut Vec<(&'s str, Pos)>) {
        match n.kind() {
            "variable_declaration" => {
                for child in named_children(n) {
                    if child.kind() == "identifier" {
                        out.push((trimmed(cx, child), pos_of(child)));
                    }
                }
            }
            "constant_declaration" | "recursive_declaration" => {
                for child in named_children(n) {
                    match child.kind() {
                        "identifier" => out.push((trimmed(cx, child), pos_of(child))),
                        "operator_declaration" => {
                            if let Some(name) = child_by_field(child, "name") {
                                out.push((trimmed(cx, name), pos_of(name)));
                            }
                        }
                        _ => {}
                    }
                }
            }
            "pcal_var_decl" | "pcal_proc_var_decl" => {
                if let Some(name) = first_named_child_matching(n, &["identifier"]) {
                    out.push((trimmed(cx, name), pos_of(name)));
                }
            }
            _ => {}
        }
    }

    fn write_roots<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>, out: &mut Vec<(&'s str, Pos)>) {
        // `x := a || y := b` carries one `pcal_lhs` per `||` leg; every leg
        // is a write target, not just the first.
        if n.kind() == "pcal_assign" {
            let mut cursor = n.walk();
            for target in n.named_children(&mut cursor).filter_map(assignment_root) {
                out.push((trimmed(cx, target), pos_of(target)));
            }
        }
    }

    fn ambient<'s>(
        &self,
        n: Node<'_>,
        cx: &Cx<'_, 's>,
        in_function: bool,
        out: &mut Vec<(AmbientKind, &'s str, Pos)>,
    ) {
        if n.kind() == "pcal_var_decl"
            && !in_function
            && cx
                .ancestors()
                .nth(1)
                .is_some_and(|p| p.kind() == "pcal_algorithm")
            && let Some(name) = first_named_child_matching(n, &["identifier"])
        {
            out.push((AmbientKind::GlobalMutable, trimmed(cx, name), pos_of(name)));
        }
        if n.kind() != "pcal_assign" || !in_function {
            return;
        }
        let mut scope = cx.ancestors().take_while(|p| p.kind() != "pcal_algorithm");
        if !scope.any(|p| p.kind() == "pcal_procedure") {
            return;
        }
        let mut cursor = n.walk();
        for target in n.named_children(&mut cursor).filter_map(assignment_root) {
            out.push((
                AmbientKind::GlobalWrite,
                trimmed(cx, target),
                pos_of(target),
            ));
        }
    }

    fn shadow_filter(&self) -> ShadowKind {
        ShadowKind::Decls
    }

    fn decl_scope_parent(&self, depth: usize, node: Node<'_>, cx: &Cx<'_, '_>) -> usize {
        if node.kind() == "pcal_with" {
            return depth;
        }
        if node.kind() == "pcal_proc_var_decl"
            && let Some(offset) = cx.ancestors().position(|p| p.kind() == "pcal_procedure")
        {
            return depth - offset - 1;
        }
        depth.saturating_sub(1)
    }

    fn shadow_decl_kind(&self, kind: &str) -> bool {
        kind == "pcal_with"
    }

    fn shadow_names<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>, out: &mut Vec<&'s str>) {
        let mut cursor = n.walk();
        for part in n
            .children(&mut cursor)
            .take_while(|child| !matches!(child.kind(), "do" | ")"))
        {
            if part.kind() == "identifier" {
                out.push(trimmed(cx, part));
            }
        }
    }

    fn binds_flow_targets(&self, kind: &str) -> bool {
        kind == "pcal_with"
    }

    fn imports<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>, out: &mut Vec<Import<'s>>) {
        imports::imports(n, cx, out);
    }

    fn barrel(&self, root: Node<'_>, cx: &Cx<'_, '_>) -> Option<Barrel> {
        imports::barrel(root, cx)
    }

    /// A `(* ... *)` comment embeds a parsed PlusCal algorithm. A directive
    /// inside the algorithm belongs to the algorithm's own `\*` comment
    /// nodes, so only the text outside the algorithm ranges marks this
    /// comment; otherwise one directive would suppress the whole algorithm.
    /// Split segments keep the enclosing block opener, so a trailing
    /// directive still validates its reason against `*)` instead of reading
    /// `*)` as the reason, and a documentation tail stays a documentation
    /// comment.
    fn comment_texts<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>) -> Vec<CommentText<'s>> {
        if n.kind() != "block_comment" {
            return whole_comment(n, cx);
        }
        let mut cursor = n.walk();
        let algorithms: Vec<Node> = n
            .named_children(&mut cursor)
            .filter(|child| child.kind() == "pcal_algorithm")
            .collect();
        if algorithms.is_empty() {
            return whole_comment(n, cx);
        }
        let opener = block_opener(text(cx, n));
        let mut segments = Vec::with_capacity(algorithms.len() + 1);
        let mut start = n.start_byte();
        for algorithm in &algorithms {
            if algorithm.start_byte() > start {
                segments.push((start, algorithm.start_byte()));
            }
            start = algorithm.end_byte();
        }
        if n.end_byte() > start {
            segments.push((start, n.end_byte()));
        }
        let head_start = n.start_byte();
        segments
            .into_iter()
            .map(|(seg_start, seg_end)| CommentText {
                start_line: line_of(cx.src, seg_start),
                end_line: line_of(cx.src, seg_end.saturating_sub(1).max(seg_start)),
                text: slice(cx.src, seg_start, seg_end),
                enclosing: (seg_start != head_start).then_some(opener),
            })
            .collect()
    }

    fn skip_subtree(&self, n: Node<'_>, cx: &Cx<'_, '_>) -> bool {
        // Proof bodies are proof annotations, not code: quantifiers and
        // conditionals inside them must not count toward the theorem's
        // complexity. The theorem statement stays outside the proof
        // node, so it keeps its own measurement.
        let _ = cx;
        matches!(n.kind(), "terminal_proof" | "non_terminal_proof")
    }
}

#[cfg(test)]
mod tests {
    use crate::spec::{Role, spec};

    const SOURCE: &str = r#"---- MODULE Demo ----
EXTENDS Naturals

Op(a, b) == a + b

Fib[n \in Nat] == IF n < 2 THEN n ELSE Fib[n - 1] + Fib[n - 2]

=============================================================================
"#;

    #[test]
    fn tlaplus_only_kinds_keep_their_roles() {
        let spec = spec(sloplint_core::lang::Lang::Tlaplus);
        let mut parser = tree_sitter::Parser::new();
        parser
            .set_language(&spec.language)
            .expect("tlaplus language loads");
        let tree = parser.parse(SOURCE, None).expect("tree");
        assert!(!tree.root_node().has_error(), "sample parses clean");
        let mut cursor = tree.walk();
        let mut roles = Vec::new();
        loop {
            let node = cursor.node();
            if node.is_named() {
                roles.push((node.kind().to_string(), spec.role_for(node.kind_id())));
            }
            if cursor.goto_first_child() {
                continue;
            }
            while !cursor.goto_next_sibling() {
                if !cursor.goto_parent() {
                    for (want_kind, want_role) in [
                        ("operator_definition", Role::Function),
                        ("if_then_else", Role::If),
                        ("bound_infix_op", Role::Call),
                        ("extends", Role::Import),
                    ] {
                        let got = roles
                            .iter()
                            .find(|(kind, _)| kind == want_kind)
                            .map(|(_, role)| *role);
                        assert_eq!(
                            got,
                            Some(want_role),
                            "{want_kind} must map to {want_role:?}, roles: {roles:?}"
                        );
                    }
                    return;
                }
            }
        }
    }
}
