use sloplint_core::facts::{BodyComment, CommentTarget};
use sloplint_core::lang::Lang;
use tree_sitter::Node;

use crate::hooks::{Cx, child_by_field, named_children, narrow, pos_of, slice};
use crate::spec::Role;
use crate::walk::WalkState;

impl WalkState<'_, '_, '_> {
    pub(super) fn push_body_comment(&mut self, node: Node<'_>) {
        if !self.collect_facts || node.kind() == "sexp_comment" {
            return;
        }
        let start = node.start_byte();
        let line_start = start - node.start_position().column;
        let end = node.end_position();
        if !slice(self.src, line_start, start).trim().is_empty()
            || (end.column != 0
                && self.src[node.end_byte()..]
                    .chars()
                    .take_while(|&ch| ch != '\n')
                    .any(|ch| !ch.is_whitespace()))
        {
            return;
        }
        let frame = self.fn_stack.last();
        let body_start = frame.map_or(Some(0), |frame| frame.body_start);
        let Some(body_start) = body_start.filter(|&offset| offset <= start) else {
            return;
        };
        let cx = self.make_cx();
        if (self.lang == Lang::Racket && crate::lang::racket::comment_in_non_code(&cx))
            || cx.ancestors().any(|ancestor| {
                self.spec.role_for(ancestor.kind_id()) == Role::Comment
                    || (ancestor.start_byte() >= body_start
                        && is_type_or_signature(ancestor.kind()))
            })
        {
            return;
        }
        let end_line = narrow(end.row) + u32::from(end.column > 0);
        let target = comment_target(&cx, node, end_line);
        self.facts.body_comments.push(BodyComment {
            pos: pos_of(node),
            end_line,
            text: slice(self.src, start, node.end_byte()),
            function: frame.map(|frame| narrow(frame.index)),
            target,
        });
    }
}

fn comment_target(cx: &Cx<'_, '_>, comment: Node<'_>, end_line: u32) -> Option<CommentTarget> {
    let argument = matches!(cx.parent()?.kind(), "arguments" | "argument_list");
    if !argument && !matches!(cx.lang, Lang::Rust | Lang::Php) {
        return None;
    }
    let next = comment.next_named_sibling()?;
    if next.is_extra()
        || next.has_error()
        || next.start_byte() == next.end_byte()
        || narrow(next.start_position().row) != end_line
        || !slice(cx.src, comment.end_byte(), next.start_byte())
            .trim()
            .is_empty()
    {
        return None;
    }
    if cx.lang == Lang::Rust {
        let expression = if next.kind() == "expression_statement" {
            next.named_child(0)?
        } else {
            next
        };
        if matches!(expression.kind(), "if_expression" | "while_expression") {
            let condition = child_by_field(expression, "condition")?;
            return Some(CommentTarget::Predicate(narrow(condition.end_byte())));
        }
    }
    if cx.lang == Lang::Php && next.kind() == "return_statement" {
        let expr = named_children(next)
            .into_iter()
            .rev()
            .find(|child| child.kind() != "comment")?;
        return Some(CommentTarget::Expression(narrow(expr.end_byte())));
    }
    argument.then(|| CommentTarget::Argument(narrow(next.end_byte())))
}

fn is_type_or_signature(kind: &str) -> bool {
    kind.ends_with("_type")
        || kind.ends_with("_signature")
        || matches!(
            kind,
            "formal_parameters"
                | "parameters"
                | "parameter_list"
                | "type_parameters"
                | "type_parameter_list"
                | "function_value_parameters"
                | "lambda_parameters"
                | "type_annotation"
                | "type_arguments"
                | "type_argument_list"
                | "type_alias_declaration"
                | "interface_declaration"
                | "enum_body"
                | "enum_variant_list"
                | "enumerator_list"
                | "field_declaration_list"
                | "ordered_field_declaration_list"
        )
}
