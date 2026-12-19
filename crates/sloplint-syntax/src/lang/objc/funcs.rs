//! ObjC function and method heads.

use sloplint_core::facts::{Param, Visibility};
use tree_sitter::Node;

use crate::hooks::{
    Cx, FileSetKind, FunctionHead, child_by_field, find_named_child, first_named_child,
    first_named_child_matching, has_child_kind, named_children, only_named_child_matching, pos_of,
    preceding_comments, rfind_named_child, text,
};
use crate::lang::c_family::{self, defaulted_param};

fn parens(raw: &str) -> &str {
    if raw.starts_with('(') && raw.ends_with(')') && raw.len() >= 2 {
        &raw[1..raw.len() - 1]
    } else {
        raw
    }
}
pub(crate) fn method<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> Option<FunctionHead<'s>> {
    let body = first_named_child_matching(n, &["compound_statement"])?;
    let mut cursor = n.walk();
    let mut headers = n
        .named_children(&mut cursor)
        .filter(|c| c.kind() == "method_signature");
    let header = headers.next().unwrap_or(n);
    let name_node = selector_name(header)?;
    let mut private = declared_only_in_extension(cx, header);
    let mut signature_forced = false;
    for other in headers {
        private = private && declared_only_in_extension(cx, other);
        signature_forced |= !c_family::same_tokens(cx, header, other);
    }
    let (doc, doc_pos) = preceding_comments(cx, n, &["comment"], &[]);
    let params = method_params(cx, header);
    let return_type = method_return(cx, header);
    let mut missing_annotations: Vec<&'s str> = params
        .iter()
        .filter(|param| param.ty.is_none())
        .map(|param| param.name)
        .collect();
    if return_type.is_none() {
        missing_annotations.push("return");
    }
    Some(FunctionHead {
        shadow_params: Vec::new(),
        name: text(cx, name_node),
        name_pos: pos_of(name_node),
        visibility: if private {
            Visibility::Private
        } else {
            Visibility::Exported
        },
        signature_forced,
        entry_point: false,
        in_test: false,
        is_overload: false,
        is_deprecated: false,
        is_decorated: false,
        is_trait_item: false,
        region: None,
        receiver: None,
        params,
        return_type,
        missing_annotations,
        doc,
        doc_pos,
        sole_call: sole_call(body),
    })
}
fn selector_name(n: Node<'_>) -> Option<Node<'_>> {
    match find_named_child(n, |c| c.kind() == "keyword_declarator") {
        Some(kd) => first_named_child_matching(kd, &["identifier"]),
        None => first_named_child_matching(n, &["identifier"]),
    }
}
/// Closes one record of `private_selectors`.
const RECORD_END: &str = "";
/// Spells one `:` argument slot of a selector.
const ARGUMENT: &str = ":";
/// Directives that open a conditional selector part; the token after each is its condition.
const IF: &str = "#if";
const IFDEF: &str = "#ifdef";
const IFNDEF: &str = "#ifndef";
/// Directives that continue or close a conditional selector part; the token after `ELIF` is its
/// condition.
const ELIF: &str = "#elif";
const ELSE: &str = "#else";
const ENDIF: &str = "#endif";
/// The directive tokens `spell_conditional` emits, matched against node kinds.
const DIRECTIVES: [&str; 6] = [IF, IFDEF, IFNDEF, ELIF, ELSE, ENDIF];
/// Most spellings `spellings` enumerates for one record.
const SPELLING_LIMIT: usize = 64;

/// A method declared in a class extension (`@interface C ()`) of this file and in no other
/// interface of `C` here is file private: no header can export it. A conditional selector part
/// matches only the same directives, conditions, and arms, so every configuration spells the
/// declaration and the definition alike.
fn declared_only_in_extension(cx: &Cx<'_, '_>, method: Node<'_>) -> bool {
    let records = private_selectors(cx);
    if records.is_empty() {
        return false;
    }
    let (Some(class), Some(sign)) = (implemented_class(cx), method_sign(method)) else {
        return false;
    };
    records
        .split(|token| *token == RECORD_END)
        .any(|record| match record {
            [owner, kind, selector @ ..] => {
                *owner == class && *kind == sign && same_selector(cx, method, selector)
            }
            _ => false,
        })
}
fn implemented_class<'s>(cx: &Cx<'_, 's>) -> Option<&'s str> {
    let implementation = cx
        .ancestors()
        .find(|ancestor| ancestor.kind() == "class_implementation")?;
    first_named_child_matching(implementation, &["identifier"]).map(|name| text(cx, name))
}
fn method_sign(method: Node<'_>) -> Option<&'static str> {
    match method.child(0)?.kind() {
        "+" => Some("+"),
        "-" => Some("-"),
        _ => None,
    }
}
fn same_selector(cx: &Cx<'_, '_>, method: Node<'_>, selector: &[&str]) -> bool {
    let mut expected = selector.iter().copied();
    let spelled = spell_selector(cx, method, &mut |token| expected.next() == Some(token));
    spelled && expected.next().is_none()
}
/// Feeds `emit` the selector of `method`: keyword parts, `ARGUMENT` slots, and the directives,
/// conditions, and arms of conditional parts. False when a part has no reliable spelling or
/// `emit` refuses a token.
fn spell_selector<'s>(
    cx: &Cx<'_, 's>,
    method: Node<'_>,
    emit: &mut impl FnMut(&'s str) -> bool,
) -> bool {
    let mut cursor = method.walk();
    method
        .named_children(&mut cursor)
        .all(|part| spell_part(cx, part, emit))
}
/// `;`-joined keywords, `#elifdef` arms, and damaged parts have no single spelling.
fn spell_part<'s>(cx: &Cx<'_, 's>, part: Node<'_>, emit: &mut impl FnMut(&'s str) -> bool) -> bool {
    match part.kind() {
        "identifier" if !part.is_missing() => emit(text(cx, part)),
        "method_parameter" => emit(ARGUMENT),
        "preproc_if" | "preproc_ifdef" | "preproc_elif" | "preproc_else" if !part.has_error() => {
            spell_conditional(cx, part, emit)
        }
        "identifier" | "keyword_declarator" | "preproc_if" | "preproc_ifdef" | "preproc_elif"
        | "preproc_elifdef" | "preproc_else" | "ERROR" => false,
        _ => true,
    }
}
/// Spells a conditional part in source order: its directive, its condition, its arm, its
/// `alternative` chain, and the closing `#endif`.
fn spell_conditional<'s>(
    cx: &Cx<'_, 's>,
    conditional: Node<'_>,
    emit: &mut impl FnMut(&'s str) -> bool,
) -> bool {
    let mut cursor = conditional.walk();
    let mut more = cursor.goto_first_child();
    while more {
        let child = cursor.node();
        let directive = DIRECTIVES
            .into_iter()
            .find(|directive| *directive == child.kind());
        let spelled = match (cursor.field_name(), directive) {
            (Some("condition" | "name"), _) => emit(text(cx, child)),
            (_, Some(directive)) => emit(directive),
            _ => !child.is_named() || spell_part(cx, child, emit),
        };
        if !spelled {
            return false;
        }
        more = cursor.goto_next_sibling();
    }
    true
}
/// Per-file records `class, sign, selector tokens..., RECORD_END` for methods declared in a
/// class extension that no primary or category interface of the same class may also declare.
fn private_selectors<'a, 's>(cx: &'a Cx<'_, 's>) -> &'a [&'s str] {
    cx.file_names(FileSetKind::Member, || {
        let mut extension = Vec::new();
        let mut public = Vec::new();
        let mut first_extension = usize::MAX;
        let Some(root) = cx.root() else {
            return Vec::new();
        };
        let mut pending = named_children(root);
        while let Some(node) = pending.pop() {
            match node.kind() {
                "class_interface" if is_class_extension(node) => {
                    first_extension = first_extension.min(node.start_byte());
                    push_declared(cx, node, &mut extension);
                }
                "class_interface" => push_declared(cx, node, &mut public),
                "preproc_if" | "preproc_ifdef" | "preproc_elif" | "preproc_elifdef"
                | "preproc_else" | "guarded_linkage" => pending.extend(named_children(node)),
                _ => {}
            }
        }
        let redefined = if extension
            .iter()
            .any(|token| matches!(*token, IF | IFDEF | IFNDEF))
        {
            redefined_since(cx, root, first_extension)
        } else {
            Vec::new()
        };
        let mut private = Vec::new();
        for record in extension.split(|token| *token == RECORD_END) {
            if !record.is_empty()
                && !condition_redefined(record, &redefined)
                && !public
                    .split(|token| *token == RECORD_END)
                    .any(|declared| may_coincide(declared, record))
            {
                private.extend_from_slice(record);
                private.push(RECORD_END);
            }
        }
        private
    })
}
/// Macro names `#define`d or `#undef`ined at or after byte `from`: a condition naming one may
/// read differently at a declaration and at its implementation.
fn redefined_since<'s>(cx: &Cx<'_, 's>, root: Node<'_>, from: usize) -> Vec<&'s str> {
    let mut names = Vec::new();
    let mut cursor = root.walk();
    loop {
        let node = cursor.node();
        let descend = match node.kind() {
            "preproc_def" | "preproc_function_def" | "preproc_undef" => {
                if node.start_byte() >= from {
                    names.extend(child_by_field(node, "name").map(|name| text(cx, name)));
                }
                false
            }
            _ => node.end_byte() > from,
        };
        if descend && cursor.goto_first_child() {
            continue;
        }
        while !cursor.goto_next_sibling() {
            if !cursor.goto_parent() {
                return names;
            }
        }
    }
}
fn condition_redefined<'s>(record: &[&'s str], redefined: &[&'s str]) -> bool {
    record.windows(2).any(|pair| {
        matches!(pair[0], IF | IFDEF | IFNDEF | ELIF)
            && pair[1]
                .split(|c: char| !c.is_alphanumeric() && c != '_')
                .any(|word| redefined.contains(&word))
    })
}
/// Whether two records may name one selector of one class and receiver: unconditional records
/// when equal, conditional ones when some choice of arms spells both alike.
fn may_coincide<'s>(a: &[&'s str], b: &[&'s str]) -> bool {
    if a.get(..2) != b.get(..2) {
        return false;
    }
    if !a
        .iter()
        .chain(b)
        .any(|token| matches!(*token, IF | IFDEF | IFNDEF))
    {
        return a == b;
    }
    match (spellings(a), spellings(b)) {
        (Some(left), Some(right)) => left.iter().any(|spelling| right.contains(spelling)),
        _ => true,
    }
}
/// Every spelling of a record, each conditional part taking one arm (an empty one when it has
/// no `#else`) independently of the others; `None` past `SPELLING_LIMIT`.
fn spellings<'s>(record: &[&'s str]) -> Option<Vec<Vec<&'s str>>> {
    let mut out = vec![Vec::new()];
    let mut rest = record;
    while let Some((&token, tail)) = rest.split_first() {
        if !matches!(token, IF | IFDEF | IFNDEF) {
            out.iter_mut().for_each(|spelling| spelling.push(token));
            rest = tail;
            continue;
        }
        let (arms, after) = split_arms(tail)?;
        if out.len() * arms.len() > SPELLING_LIMIT {
            return None;
        }
        out = out
            .iter()
            .flat_map(|prefix| {
                arms.iter()
                    .map(move |&arm| [prefix.as_slice(), arm].concat())
            })
            .collect();
        rest = after;
    }
    Some(out)
}
/// The arms of the conditional part whose condition starts `tail`, and the tokens after its
/// `#endif`; `None` for a nested or unterminated part.
fn split_arms<'r, 's>(tail: &'r [&'s str]) -> Option<(Vec<&'r [&'s str]>, &'r [&'s str])> {
    let mut arms: Vec<&'r [&'s str]> = Vec::new();
    let mut has_else = false;
    let mut start = 1;
    let mut at = start;
    loop {
        match *tail.get(at)? {
            ELIF => {
                arms.push(&tail[start..at]);
                start = at + 2;
                at = start;
            }
            ELSE => {
                arms.push(&tail[start..at]);
                has_else = true;
                start = at + 1;
                at = start;
            }
            ENDIF => {
                arms.push(&tail[start..at]);
                if !has_else {
                    arms.push(&[]);
                }
                return Some((arms, &tail[at + 1..]));
            }
            IF | IFDEF | IFNDEF => return None,
            _ => at += 1,
        }
    }
}
fn is_class_extension(interface: Node<'_>) -> bool {
    child_by_field(interface, "category").is_none() && has_child_kind(interface, "(")
}
fn push_declared<'s>(cx: &Cx<'_, 's>, interface: Node<'_>, out: &mut Vec<&'s str>) {
    let Some(class) = first_named_child_matching(interface, &["identifier"]) else {
        return;
    };
    let class = text(cx, class);
    let mut pending = named_children(interface);
    while let Some(member) = pending.pop() {
        match member.kind() {
            "method_declaration" => push_selector(cx, class, member, out),
            "preproc_if" | "preproc_ifdef" | "preproc_elif" | "preproc_elifdef"
            | "preproc_else" => pending.extend(named_children(member)),
            _ => {}
        }
    }
}
fn push_selector<'s>(cx: &Cx<'_, 's>, class: &'s str, method: Node<'_>, out: &mut Vec<&'s str>) {
    let Some(sign) = method_sign(method) else {
        return;
    };
    let start = out.len();
    out.push(class);
    out.push(sign);
    let spelled = spell_selector(cx, method, &mut |token| {
        out.push(token);
        true
    });
    if spelled {
        out.push(RECORD_END);
    } else {
        out.truncate(start);
    }
}
fn method_params<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> Vec<Param<'s>> {
    let mut out = Vec::new();
    for c in named_children(n) {
        let found = match c.kind() {
            "keyword_declarator" => keyword_param(cx, c),
            "method_parameter" => method_param(cx, c),
            _ => None,
        };
        if let Some(found) = found {
            out.push(found);
        }
    }
    out
}
fn keyword_param<'s>(cx: &Cx<'_, 's>, kd: Node<'_>) -> Option<Param<'s>> {
    let name_node = rfind_named_child(kd, |c| c.kind() == "identifier")?;
    let ty = first_named_child_matching(kd, &["method_type"]).map(|t| parens(text(cx, t)));
    Some(defaulted_param(cx, kd, text(cx, name_node), ty))
}
fn method_param<'s>(cx: &Cx<'_, 's>, mp: Node<'_>) -> Option<Param<'s>> {
    let name_node = first_named_child_matching(mp, &["identifier", "keyword_identifier"])?;
    let ty = first_named_child_matching(mp, &["method_type"])
        .map(|t| parens(text(cx, t)))
        .or_else(|| child_by_field(mp, "type").map(|t| text(cx, t)));
    Some(defaulted_param(cx, mp, text(cx, name_node), ty))
}
fn method_return<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> Option<&'s str> {
    first_named_child_matching(n, &["method_type"]).map(|t| parens(text(cx, t)))
}
fn sole_call(body: Node<'_>) -> Option<usize> {
    if body.kind() != "compound_statement" {
        return None;
    }
    let stmt = only_named_child_matching(body, |c| c.kind() != "comment")?;
    if stmt.kind() != "expression_statement" && stmt.kind() != "return_statement" {
        return None;
    }
    let expr = child_by_field(stmt, "expression").or_else(|| first_named_child(stmt))?;
    matches!(expr.kind(), "call_expression" | "message_expression").then(|| expr.id())
}
