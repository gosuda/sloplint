mod arms;
mod calls;
mod exports;
mod funcs;
mod imports;
mod sleep;
mod stmts;

use sloplint_core::facts::{
    AmbientKind, Assertion, Barrel, FieldCopy, Handler, Import, Pos, WildcardArm,
};
use tree_sitter::Node;

use crate::hooks::{CallHead, Cx, FunctionHead, LangHooks, TypeHead};
use crate::spec::Role;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Quote {
    Verbatim,
    Expandable,
}

impl Quote {
    fn of(ch: char) -> Option<Self> {
        match ch {
            '\'' | '\u{2018}'..='\u{201b}' => Some(Self::Verbatim),
            '"' | '\u{201c}'..='\u{201e}' => Some(Self::Expandable),
            _ => None,
        }
    }

    fn body(self, raw: &str) -> Option<&str> {
        let matches = |ch| Self::of(ch) == Some(self);
        raw.strip_circumfix(matches, matches)
    }

    fn literal_len(self, body: &str) -> usize {
        let mut chars = body.chars().peekable();
        let mut len = 0;
        while let Some(ch) = chars.next() {
            if Self::of(ch) == Some(self) {
                chars.next_if(|&next| Self::of(next) == Some(self));
            }
            len += 1;
        }
        len
    }
}

fn unquote(raw: &str) -> &str {
    raw.chars()
        .next()
        .and_then(Quote::of)
        .and_then(|quote| quote.body(raw))
        .unwrap_or(raw)
}

fn word_syntax(ch: char) -> bool {
    matches!(ch, '$' | '`') || Quote::of(ch).is_some()
}

pub(crate) static TABLE: crate::lang::Table = &[
    ("function_statement", Role::Function),
    ("class_method_definition", Role::Function),
    ("script_block_expression", Role::Closure),
    ("if_statement", Role::If),
    ("else_clause", Role::ElseClause),
    ("elseif_clause", Role::ElseIf),
    ("switch_statement", Role::Match),
    ("while_statement", Role::Loop),
    ("do_statement", Role::Loop),
    ("for_statement", Role::Loop),
    ("foreach_statement", Role::Loop),
    ("catch_clause", Role::Catch),
    ("using_statement", Role::Import),
    ("command", Role::Call),
    ("invokation_expression", Role::Call),
    ("assignment_expression", Role::Bind),
    ("pre_increment_expression", Role::Write),
    ("post_increment_expression", Role::Write),
    ("pre_decrement_expression", Role::Write),
    ("post_decrement_expression", Role::Write),
    ("class_statement", Role::TypeDef),
    ("enum_statement", Role::TypeDef),
    ("comment", Role::Comment),
    ("switch_clause", Role::MatchArm),
    ("hash_literal_expression", Role::StructLit),
    ("variable", Role::Global),
];

pub(crate) static HOOKS: PowerShellHooks = PowerShellHooks;

pub(crate) struct PowerShellHooks;

impl LangHooks for PowerShellHooks {
    fn function<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>) -> Option<FunctionHead<'s>> {
        funcs::ps_function_head(cx, n)
    }
    fn closure_as_function<'s>(
        &self,
        n: Node<'_>,
        _parent: Option<Node<'_>>,
        cx: &Cx<'_, 's>,
    ) -> Option<FunctionHead<'s>> {
        funcs::ps_script_block_head(cx, n)
    }
    fn binds_flow_targets(&self, kind: &str) -> bool {
        kind == "foreach_statement"
    }
    fn is_else_if(&self, _n: Node<'_>, _parent: Option<Node<'_>>) -> bool {
        false
    }
    fn redundant_else(&self, n: Node<'_>, cx: &Cx<'_, '_>) -> Option<Pos> {
        stmts::ps_redundant_else(cx, n)
    }
    fn blocking_sleep(&self, n: Node<'_>, cx: &Cx<'_, '_>) -> Option<Pos> {
        sleep::ps_blocking_sleep(cx, n)
    }
    fn decl_names<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>, out: &mut Vec<(&'s str, Pos)>) {
        stmts::ps_decl_names(n, cx, out);
    }
    fn write_roots<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>, out: &mut Vec<(&'s str, Pos)>) {
        stmts::ps_write_roots(n, cx, out);
    }
    fn call<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>) -> Option<CallHead<'s>> {
        calls::ps_call(cx, n)
    }
    fn imports<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>, out: &mut Vec<Import<'s>>) {
        imports::push_imports(cx, n, out);
    }
    fn barrel(&self, root: Node<'_>, cx: &Cx<'_, '_>) -> Option<Barrel> {
        imports::barrel(cx, root)
    }
    fn typedef<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>) -> Option<TypeHead<'s>> {
        funcs::ps_typedef(cx, n)
    }
    fn match_arm(&self, n: Node<'_>, cx: &Cx<'_, '_>) -> Option<WildcardArm> {
        arms::ps_match_arm(n, cx)
    }
    fn handler<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>) -> Option<Handler<'s>> {
        arms::ps_handler(cx, n)
    }
    fn struct_lit<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>) -> Option<FieldCopy<'s>> {
        arms::ps_struct_lit(cx, n)
    }
    fn ambient<'s>(
        &self,
        n: Node<'_>,
        cx: &Cx<'_, 's>,
        in_function: bool,
        out: &mut Vec<(AmbientKind, &'s str, Pos)>,
    ) {
        stmts::ps_ambient(n, cx, in_function, out);
    }
    fn dynamic(&self, n: Node<'_>, cx: &Cx<'_, '_>) -> Option<&'static str> {
        calls::ps_dynamic(n, cx)
    }
    fn assertion(&self, n: Node<'_>, cx: &Cx<'_, '_>) -> Option<Assertion> {
        arms::ps_assertion(n, cx)
    }
}
