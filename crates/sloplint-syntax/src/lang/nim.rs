use sloplint_core::facts::{
    AmbientKind, Assertion, Barrel, FieldCopy, Handler, Import, Pos, WildcardArm,
};
use sloplint_core::lang::NimIdent;
use sloplint_core::role::CodeRole;
use tree_sitter::Node;

use crate::hooks::{
    CallHead, Cx, FunctionHead, LangHooks, ShadowKind, TypeHead, child_by_field, first_of_kind,
    has_child_kind, named_children, pos_of, text,
};
use crate::spec::Role;

mod calls;
mod flow;
mod funcs;
pub(crate) mod imports;
mod items;
mod sleeps;

pub(crate) static TABLE: crate::lang::Table = &[
    ("proc_declaration", Role::Function),
    ("func_declaration", Role::Function),
    ("method_declaration", Role::Function),
    ("iterator_declaration", Role::Function),
    ("converter_declaration", Role::Function),
    ("template_declaration", Role::Function),
    ("macro_declaration", Role::Function),
    ("proc_expression", Role::Closure),
    ("func_expression", Role::Closure),
    ("iterator_expression", Role::Closure),
    ("do_block", Role::Closure),
    ("if", Role::If),
    ("when", Role::If),
    ("elif_branch", Role::ElseIf),
    ("case", Role::Match),
    ("else_branch", Role::MatchArm),
    ("while", Role::Loop),
    ("for", Role::Loop),
    ("except_branch", Role::Catch),
    ("call", Role::Call),
    ("generalized_string", Role::Call),
    ("dot_generic_call", Role::Call),
    ("var_section", Role::Decl),
    ("assignment", Role::Write),
    ("infix_expression", Role::Write),
    ("import_statement", Role::Import),
    ("import_from_statement", Role::Import),
    ("include_statement", Role::Import),
    ("export_statement", Role::Export),
    ("type_declaration", Role::TypeDef),
    ("comment", Role::Comment),
    ("documentation_comment", Role::Comment),
    ("block_comment", Role::Comment),
    ("block_documentation_comment", Role::Comment),
    ("return_statement", Role::Return),
    ("yield_statement", Role::Yield),
];

const COMMENT_KINDS: &[&str] = &[
    "comment",
    "documentation_comment",
    "block_comment",
    "block_documentation_comment",
];

const FUNCTION_KINDS: &[&str] = &[
    "proc_declaration",
    "func_declaration",
    "method_declaration",
    "iterator_declaration",
    "converter_declaration",
    "template_declaration",
    "macro_declaration",
    "proc_expression",
    "func_expression",
    "iterator_expression",
    "do_block",
];

const STRING_KINDS: &[&str] = &[
    "interpreted_string_literal",
    "raw_string_literal",
    "long_string_literal",
];

fn name_text<'s>(cx: &Cx<'_, 's>, name: Node<'_>) -> &'s str {
    let inner = if name.kind() == "exported_symbol" {
        name.named_child(0).unwrap_or(name)
    } else {
        name
    };
    text(cx, inner).trim_matches('`')
}

fn operator_text<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> Option<&'s str> {
    n.child_by_field_name("operator")
        .map(|operator| text(cx, operator))
}

fn declared_names<'t>(list: Node<'t>, out: &mut Vec<Node<'t>>) {
    for child in named_children(list) {
        match child.kind() {
            "symbol_declaration" => out.extend(
                child
                    .child_by_field_name("name")
                    .filter(|name| name.kind() != "blank_identifier"),
            ),
            "tuple_deconstruct_declaration" => declared_names(child, out),
            _ => {}
        }
    }
}

fn module_level<'t>(n: Node<'t>, kinds: &[&str], out: &mut Vec<Node<'t>>) {
    let mut pending = vec![n];
    while let Some(node) = pending.pop() {
        if kinds.contains(&node.kind()) {
            out.push(node);
        } else if !FUNCTION_KINDS.contains(&node.kind()) && node.kind() != "type_section" {
            let mut cursor = node.walk();
            pending.extend(node.named_children(&mut cursor));
        }
    }
}

static RESERVED: &[NimIdent<'static>] = &[
    NimIdent("addr"),
    NimIdent("and"),
    NimIdent("as"),
    NimIdent("asm"),
    NimIdent("bind"),
    NimIdent("block"),
    NimIdent("break"),
    NimIdent("case"),
    NimIdent("cast"),
    NimIdent("concept"),
    NimIdent("const"),
    NimIdent("continue"),
    NimIdent("converter"),
    NimIdent("defer"),
    NimIdent("discard"),
    NimIdent("distinct"),
    NimIdent("div"),
    NimIdent("do"),
    NimIdent("elif"),
    NimIdent("else"),
    NimIdent("end"),
    NimIdent("enum"),
    NimIdent("except"),
    NimIdent("export"),
    NimIdent("finally"),
    NimIdent("for"),
    NimIdent("from"),
    NimIdent("func"),
    NimIdent("if"),
    NimIdent("import"),
    NimIdent("in"),
    NimIdent("include"),
    NimIdent("interface"),
    NimIdent("is"),
    NimIdent("isnot"),
    NimIdent("iterator"),
    NimIdent("let"),
    NimIdent("macro"),
    NimIdent("method"),
    NimIdent("mixin"),
    NimIdent("mod"),
    NimIdent("nil"),
    NimIdent("not"),
    NimIdent("notin"),
    NimIdent("object"),
    NimIdent("of"),
    NimIdent("or"),
    NimIdent("out"),
    NimIdent("proc"),
    NimIdent("ptr"),
    NimIdent("raise"),
    NimIdent("ref"),
    NimIdent("return"),
    NimIdent("shl"),
    NimIdent("shr"),
    NimIdent("static"),
    NimIdent("template"),
    NimIdent("try"),
    NimIdent("tuple"),
    NimIdent("type"),
    NimIdent("using"),
    NimIdent("var"),
    NimIdent("when"),
    NimIdent("while"),
    NimIdent("xor"),
    NimIdent("yield"),
];

static BRANCH_WORDS: &[NimIdent<'static>] = &[
    NimIdent("else"),
    NimIdent("elif"),
    NimIdent("except"),
    NimIdent("finally"),
];

fn contains<'a>(words: &[NimIdent<'a>], word: &'a str) -> bool {
    words.contains(&NimIdent(word))
}

fn is_reserved(word: &str) -> bool {
    RESERVED.binary_search(&NimIdent(word)).is_ok()
}

fn is_for_builtin(word: &str) -> bool {
    ["addr", "static", "type"]
        .iter()
        .any(|builtin| NimIdent(word) == NimIdent(builtin))
}

fn is_for_binder(node: Node<'_>) -> bool {
    let Some(list) = node
        .parent()
        .filter(|parent| parent.kind() == "symbol_declaration_list")
    else {
        return false;
    };
    let Some(parent) = list.parent().filter(|parent| parent.kind() == "for") else {
        return false;
    };
    child_by_field(parent, "left") == Some(list)
}

fn is_statement_target(node: Node<'_>) -> bool {
    let Some(parent) = node.parent() else {
        return false;
    };
    if matches!(parent.kind(), "source_file" | "statement_list") {
        return true;
    }
    let mut parenthesized = parent;
    while parenthesized.kind() == "parenthesized" {
        let mut cursor = parenthesized.walk();
        if parenthesized
            .children(&mut cursor)
            .any(|child| child.kind() == ";")
        {
            return true;
        }
        let Some(next) = parenthesized.parent() else {
            return false;
        };
        parenthesized = next;
    }
    false
}

pub(crate) fn invalid_token(root: Node<'_>, source: &str) -> Option<Pos> {
    let mut cursor = root.walk();
    loop {
        let node = cursor.node();
        let invalid = match node.kind() {
            "identifier"
                if imports::same_spelling(&source[node.byte_range()], "do")
                    && !quoted_or_field(node) =>
            {
                Some(pos_of(node))
            }
            "symbol_declaration" => reserved_name(node, source).map(pos_of),
            "call" => branch_head(node, source)
                .or_else(|| chained_partial_member_dot(node))
                .map(pos_of),
            "generalized_string" => branch_head(node, source).map(pos_of),
            "assignment" => chained_partial_member_dot(node).map(pos_of),
            "var_type" if is_statement_target(node) => nested_var_type_dot(node).map(pos_of),
            "escape_sequence" if invalid_escape(&source[node.byte_range()]) => Some(pos_of(node)),
            _ => None,
        };
        if let Some(pos) = invalid {
            return Some(pos);
        }
        if cursor.goto_first_child() {
            continue;
        }
        while !cursor.goto_next_sibling() {
            if !cursor.goto_parent() {
                return None;
            }
        }
    }
}

fn reserved_name<'t>(node: Node<'t>, source: &str) -> Option<Node<'t>> {
    let mut name = child_by_field(node, "name")?;
    if name.kind() == "exported_symbol" {
        name = name.named_child(0)?;
    }
    let text = &source[name.byte_range()];
    let exempt = is_for_binder(node) && is_for_builtin(text);
    (name.kind() == "identifier" && is_reserved(text) && !exempt).then_some(name)
}

fn branch_head<'t>(node: Node<'t>, source: &str) -> Option<Node<'t>> {
    let mut head = child_by_field(node, "function")?;
    if node.kind() == "call" && head.kind() == "generalized_string" {
        head = child_by_field(head, "function")?;
    }
    let parent = node.parent()?;
    (head.kind() == "identifier"
        && matches!(parent.kind(), "source_file" | "statement_list")
        && contains(BRANCH_WORDS, &source[head.byte_range()]))
    .then_some(head)
}

fn quoted_or_field(node: Node<'_>) -> bool {
    let Some(parent) = node.parent() else {
        return false;
    };
    match parent.kind() {
        "accent_quoted" => true,
        "dot_expression" => child_by_field(parent, "right") == Some(node),
        "dot_generic_call" => child_by_field(parent, "function") == Some(node),
        "type_symbol_declaration" => {
            child_by_field(parent, "name") == Some(node)
                && child_by_field(parent, "package").is_some()
        }
        _ => false,
    }
}

fn chained_partial_member_dot(node: Node<'_>) -> Option<Node<'_>> {
    let field = if node.kind() == "call" {
        "function"
    } else {
        "left"
    };
    let var_type = child_by_field(node, field).filter(|child| child.kind() == "var_type")?;
    nested_var_type_dot(var_type)
}

fn nested_var_type_dot(var_type: Node<'_>) -> Option<Node<'_>> {
    let type_expression = first_of_kind(var_type, &["type_expression"])?;
    let mut extra = first_of_kind(type_expression, &["dot_expression"])?;
    let mut left = child_by_field(extra, "left")?;
    if left.kind() != "dot_expression" {
        return None;
    }
    while child_by_field(left, "left").is_some_and(|next| next.kind() == "dot_expression") {
        extra = left;
        left = child_by_field(extra, "left")?;
    }
    let mut cursor = extra.walk();
    extra
        .children(&mut cursor)
        .find(|child| !child.is_named() && child.kind() == ".")
}

fn invalid_escape(text: &str) -> bool {
    match text.as_bytes() {
        [b'\\', b'0'..=b'9', ..] => text[1..].parse::<u8>().is_err(),
        [b'\\', b'u' | b'U', b'{', .., b'}'] => {
            !u32::from_str_radix(&text[3..text.len() - 1], 16).is_ok_and(|value| value <= 0x10ffff)
        }
        _ => false,
    }
}

pub(crate) struct NimHooks;

pub(crate) static HOOKS: NimHooks = NimHooks;

impl LangHooks for NimHooks {
    fn function<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>) -> Option<FunctionHead<'s>> {
        funcs::function_head(cx, n)
    }

    fn closure_as_function<'s>(
        &self,
        n: Node<'_>,
        _parent: Option<Node<'_>>,
        cx: &Cx<'_, 's>,
    ) -> Option<FunctionHead<'s>> {
        Some(funcs::closure_head(cx, n))
    }

    fn untyped_throws(&self, n: Node<'_>, cx: &Cx<'_, '_>) -> bool {
        funcs::untyped_throws(cx, n)
    }

    fn shadow_filter(&self) -> ShadowKind {
        ShadowKind::Decls
    }

    fn shadow_decl_kind(&self, kind: &str) -> bool {
        matches!(kind, "let_section" | "statement_list")
    }

    fn shadow_names<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>, out: &mut Vec<&'s str>) {
        let mut names = Vec::new();
        if n.kind() == "let_section" {
            items::section_names(n, &mut names);
        } else if let Some(parent) = cx.parent().filter(|parent| parent.kind() == "for")
            && let Some(targets) = child_by_field(parent, "left")
        {
            declared_names(targets, &mut names);
        }
        out.extend(names.into_iter().map(|name| name_text(cx, name)));
    }

    fn block_scoped_binds(&self) -> bool {
        true
    }

    fn decl_names<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>, out: &mut Vec<(&'s str, Pos)>) {
        items::decl_names(cx, n, out);
    }

    fn write_roots<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>, out: &mut Vec<(&'s str, Pos)>) {
        out.extend(items::write_root(cx, n));
    }

    fn call_marker(&self, n: Node<'_>, cx: &Cx<'_, '_>) -> Option<CodeRole> {
        if n.kind() != "call" {
            return None;
        }
        let mut function = child_by_field(n, "function")?;
        if function.kind() == "generalized_string" {
            function = child_by_field(function, "function")?;
        }
        if text(cx, function) != "runnableExamples" {
            return None;
        }
        let args = first_of_kind(n, &["argument_list"])?;
        has_child_kind(args, "statement_list").then_some(CodeRole::Example)
    }

    fn call<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>) -> Option<CallHead<'s>> {
        calls::call_head(cx, n)
    }

    fn imports<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>, out: &mut Vec<Import<'s>>) {
        imports::imports(cx, n, out);
    }

    fn barrel(&self, root: Node<'_>, cx: &Cx<'_, '_>) -> Option<Barrel> {
        imports::barrel(cx, root)
    }

    fn typedef<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>) -> Option<TypeHead<'s>> {
        items::typedef(cx, n)
    }

    fn match_arm(&self, n: Node<'_>, cx: &Cx<'_, '_>) -> Option<WildcardArm> {
        items::wildcard_arm(cx, n)
    }

    fn handler<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>) -> Option<Handler<'s>> {
        items::handler(cx, n)
    }

    fn struct_lit<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>) -> Option<FieldCopy<'s>> {
        calls::field_copy(cx, n)
    }

    fn ambient<'s>(
        &self,
        n: Node<'_>,
        cx: &Cx<'_, 's>,
        in_function: bool,
        out: &mut Vec<(AmbientKind, &'s str, Pos)>,
    ) {
        items::ambient(cx, n, in_function, out);
    }

    fn dynamic(&self, n: Node<'_>, cx: &Cx<'_, '_>) -> Option<&'static str> {
        calls::dynamic_symbol(cx, n)
    }

    fn assertion(&self, n: Node<'_>, cx: &Cx<'_, '_>) -> Option<Assertion> {
        calls::assertion(cx, n)
    }

    fn redundant_else(&self, n: Node<'_>, cx: &Cx<'_, '_>) -> Option<Pos> {
        flow::redundant_else(n, cx)
    }

    fn blocking_sleep(&self, n: Node<'_>, cx: &Cx<'_, '_>) -> Option<Pos> {
        sleeps::blocking_sleep(n, cx)
    }
}
