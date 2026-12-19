use sloplint_core::facts::Pos;
use tree_sitter::Node;

use crate::hooks::{Cx, pos_of, text};

use super::super::head::{Head, lookup_head};
use super::super::{code_child, code_children, context, head_child, head_name};
use super::{defined_pos, local_declaration};

#[derive(Clone, Copy, PartialEq, Eq)]
enum TemplateFamily {
    Quote,
    Syntax,
}

fn quasi_family(cx: &Cx<'_, '_>, node: Node<'_>) -> Option<TemplateFamily> {
    match node.kind() {
        "quasiquote" => Some(TemplateFamily::Quote),
        "quasisyntax" => Some(TemplateFamily::Syntax),
        _ => match head_name(cx, node) {
            Some("quasiquote") => Some(TemplateFamily::Quote),
            Some("quasisyntax") => Some(TemplateFamily::Syntax),
            _ => None,
        },
    }
}

fn unquote_family(cx: &Cx<'_, '_>, node: Node<'_>) -> Option<TemplateFamily> {
    match node.kind() {
        "unquote" | "unquote_splicing" => Some(TemplateFamily::Quote),
        "unsyntax" | "unsyntax_splicing" => Some(TemplateFamily::Syntax),
        _ => match head_name(cx, node) {
            Some("unquote" | "unquote-splicing") => Some(TemplateFamily::Quote),
            Some("unsyntax" | "unsyntax-splicing") => Some(TemplateFamily::Syntax),
            _ => None,
        },
    }
}

pub(super) fn collect_value_symbols<'t>(
    cx: &Cx<'t, '_>,
    init: Node<'t>,
    out: &mut Vec<(Node<'t>, Option<Pos>)>,
) {
    collect_value(cx, init, &[], out);
}

fn collect_value<'t>(
    cx: &Cx<'t, '_>,
    node: Node<'t>,
    scopes: &[Node<'t>],
    out: &mut Vec<(Node<'t>, Option<Pos>)>,
) {
    if node.kind() == "symbol" {
        let name = text(cx, node);
        out.push((node, value_declaration(cx, name, node, scopes)));
    } else if let Some(family) = quasi_family(cx, node) {
        TemplateWalk {
            cx,
            family,
            scopes,
            out,
        }
        .unquoted(node, 1);
    } else if let Some(body) = let_body(cx, node) {
        let mut inner_scopes = scopes.to_vec();
        inner_scopes.push(node);
        collect_value(cx, body, &inner_scopes, out);
    }
}

fn let_body<'t>(cx: &Cx<'t, '_>, node: Node<'t>) -> Option<Node<'t>> {
    if node.kind() != "list"
        || !matches!(head_name(cx, node).and_then(lookup_head), Some(Head::Let))
    {
        return None;
    }
    let start = context::body_start(cx, node)?;
    let kids = code_children(node);
    if kids.len() <= start {
        return None;
    }
    kids.last().copied()
}

fn value_declaration(
    cx: &Cx<'_, '_>,
    name: &str,
    symbol: Node<'_>,
    scopes: &[Node<'_>],
) -> Option<Pos> {
    for owner in scopes.iter().rev() {
        if let_binds(cx, *owner, name) {
            return Some(defined_pos(cx, *owner, name).unwrap_or_else(|| pos_of(symbol)));
        }
    }
    local_declaration(cx, name, symbol)
}

fn let_binds(cx: &Cx<'_, '_>, owner: Node<'_>, name: &str) -> bool {
    if defined_pos(cx, owner, name).is_some() {
        return true;
    }
    let Some(head) = head_name(cx, owner) else {
        return false;
    };
    let label = code_child(owner, 1).filter(|node| node.kind() == "symbol");
    if head == "let" && label.is_some_and(|label| text(cx, label) == name) {
        return true;
    }
    let clauses_at = if head == "let" && label.is_some() {
        2
    } else {
        1
    };
    let Some(clauses) = code_child(owner, clauses_at).filter(|node| node.kind() == "list") else {
        return false;
    };
    let values = head.ends_with("-values");
    for clause in code_children(clauses) {
        let Some(first) = code_child(clause, 0) else {
            continue;
        };
        let binds = if values {
            first.kind() == "list"
                && code_children(first)
                    .iter()
                    .any(|binder| binder.kind() == "symbol" && text(cx, *binder) == name)
        } else {
            first.kind() == "symbol" && text(cx, first) == name
        };
        if binds {
            return true;
        }
    }
    false
}

struct TemplateWalk<'t, 's, 'a> {
    cx: &'a Cx<'t, 's>,
    family: TemplateFamily,
    scopes: &'a [Node<'t>],
    out: &'a mut Vec<(Node<'t>, Option<Pos>)>,
}

impl<'t, 's, 'a> TemplateWalk<'t, 's, 'a> {
    fn unquoted(&mut self, template: Node<'t>, depth: u32) {
        for child in code_children(template) {
            self.template_child(child, depth);
        }
    }

    fn template_child(&mut self, child: Node<'t>, depth: u32) {
        if child.kind() == "hash" {
            self.hash_template(child, depth);
            return;
        }
        if let Some(escape) = unquote_family(self.cx, child) {
            match (escape == self.family, depth) {
                (true, 1) => {
                    if let Some(operand) = escape_operand(child) {
                        collect_value(self.cx, operand, self.scopes, self.out);
                    }
                }
                (true, _) => self.unquoted(child, depth.saturating_sub(1)),
                (false, _) => self.unquoted(child, depth),
            }
            return;
        }
        if let Some(quasi) = quasi_family(self.cx, child) {
            let inner = if quasi == self.family {
                depth + 1
            } else {
                depth
            };
            self.unquoted(child, inner);
            return;
        }
        self.unquoted(child, depth);
    }

    fn hash_template(&mut self, hash: Node<'t>, depth: u32) {
        let Some(entries) = code_child(hash, 0).filter(|node| node.kind() == "list") else {
            return;
        };
        for entry in code_children(entries) {
            if let Some(value) = context::hash_entry_value(entry) {
                self.template_child(value, depth);
            }
        }
    }
}

fn escape_operand<'t>(child: Node<'t>) -> Option<Node<'t>> {
    match child.kind() {
        "unquote" | "unquote_splicing" | "unsyntax" | "unsyntax_splicing" => head_child(child),
        _ => code_child(child, 1),
    }
}
