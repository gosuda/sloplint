//! Whether an error handler runs inside a closure that a defer statement invokes.

use crate::hooks::{Cx, child_by_field};

pub(super) fn go_in_deferred_closure(cx: &Cx<'_, '_>) -> bool {
    for ancestor in cx.ancestors() {
        match ancestor.kind() {
            // A lambda is its own function boundary: a saved callback must not
            // inherit cleanup status from an enclosing deferred closure. Only a
            // lambda that is itself the deferred call counts as cleanup, by the
            // same direct-invocation rule as a function literal.
            "func_literal" | "lambda_expression" => {
                let mut invoked = ancestor;
                if ancestor.kind() == "lambda_expression" {
                    while let Some(next) = cx.parent_of(invoked)
                        && next.kind() == "parenthesized_expression"
                    {
                        invoked = next;
                    }
                    if child_by_field(cx.parent_of(invoked).unwrap_or(invoked), "function")
                        .is_some_and(|f| f.id() != invoked.id())
                    {
                        return false;
                    }
                }
                let Some(call) = cx.parent_of(invoked) else {
                    return false;
                };
                if call.kind() != "call_expression" {
                    return false;
                }
                let defer = match cx.parent_of(call) {
                    Some(next)
                        if next.kind() == "try_expression"
                            && child_by_field(next, "operand")
                                .is_some_and(|o| o.id() == call.id()) =>
                    {
                        cx.parent_of(next)
                    }
                    next => next,
                };
                return defer.is_some_and(|d| {
                    matches!(
                        d.kind(),
                        "defer_statement" | "scope_defer_statement" | "errdefer_statement"
                    )
                });
            }
            "function_declaration" | "method_declaration" => return false,
            _ => {}
        }
    }
    false
}
