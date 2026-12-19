mod barrel;
mod calls;
mod decls;

use sloplint_core::facts::{
    AmbientKind, Assertion, Barrel, CallKind, Pos, ScrutineeKind, Visibility, WildcardArm,
};
use tree_sitter::Node;

use crate::hooks::{
    CallHead, Cx, FileSetKind, FunctionHead, LangHooks, ShadowKind, child_by_field,
    first_named_child, named_children, pos_of, preceding_comments, strip_quotes, text, trimmed,
};
use crate::spec::Role;

use calls::{SHUNIT_CHECKS, bash_blocking_sleep, bash_call_args, positional_params, sole_command};
use decls::{decl_keyword, push_let_write};

pub(crate) static TABLE: crate::lang::Table = &[
    ("function_definition", Role::Function),
    ("if_statement", Role::If),
    ("else_clause", Role::ElseClause),
    ("elif_clause", Role::ElseIf),
    ("case_statement", Role::Match),
    ("for_statement", Role::Loop),
    ("c_style_for_statement", Role::Loop),
    ("while_statement", Role::Loop),
    ("command", Role::Call),
    ("declaration_command", Role::Decl),
    ("variable_assignment", Role::Bind),
    ("array", Role::StructLit),
    ("postfix_expression", Role::Write),
    ("unary_expression", Role::Write),
    ("ternary_expression", Role::Ternary),
    ("comment", Role::Comment),
    ("case_item", Role::MatchArm),
    ("expansion", Role::Global),
];

pub(crate) static HOOKS: BashHooks = BashHooks;

pub(crate) struct BashHooks;

fn is_bash_ident(s: &str) -> bool {
    let mut chars = s.chars();
    if !chars.next().is_some_and(|c| c == '_' || c.is_alphabetic()) {
        return false;
    }
    chars.all(|c| c == '_' || c.is_alphanumeric())
}

fn is_binding_initializer(cx: &Cx<'_, '_>) -> bool {
    let mut chain = cx.ancestors();
    if !chain
        .next()
        .is_some_and(|parent| parent.kind() == "command_substitution")
    {
        return false;
    }
    chain
        .next()
        .is_some_and(|parent| parent.kind() == "variable_assignment")
}

fn associative_declaration(cx: &Cx<'_, '_>, decl: Node<'_>) -> bool {
    decl.kind() == "declaration_command"
        && matches!(
            decl_keyword(cx, decl),
            "declare" | "typeset" | "local" | "readonly"
        )
        && decl
            .named_child(0)
            .is_some_and(|flag| text(cx, flag) == "-A")
        && decl
            .named_child(1)
            .is_some_and(|arg| matches!(arg.kind(), "variable_name" | "variable_assignment"))
}

fn associative_source(cx: &Cx<'_, '_>, source: &str) -> bool {
    let earlier = cx
        .levels
        .iter()
        .rev()
        .flat_map(|level| level.iter().rev().skip(1));
    for &decl in earlier {
        if !matches!(decl.kind(), "declaration_command" | "unset_command") {
            continue;
        }
        let mut cursor = decl.walk();
        if decl
            .named_children(&mut cursor)
            .any(|arg| match arg.kind() {
                "variable_assignment" => {
                    child_by_field(arg, "name").is_some_and(|name| text(cx, name) == source)
                }
                "variable_name" | "string" | "raw_string" => strip_quotes(text(cx, arg)) == source,
                _ => false,
            })
        {
            return associative_declaration(cx, decl);
        }
    }
    false
}

fn associative_key<'s>(cx: &Cx<'_, 's>, node: Node<'_>) -> Option<&'s str> {
    let key = match node.kind() {
        "word" => text(cx, node),
        "string" | "raw_string" => strip_quotes(text(cx, node)),
        _ => return None,
    };
    is_bash_ident(key).then_some(key)
}

fn copied_entry<'s>(cx: &Cx<'_, 's>, entry: Node<'_>) -> Option<(&'s str, &'s str)> {
    if entry.kind() != "concatenation"
        || entry.child_count() != 5
        || text(cx, entry.child(0)?) != "["
        || text(cx, entry.child(2)?) != "]"
        || text(cx, entry.child(3)?) != "="
    {
        return None;
    }
    let key = associative_key(cx, entry.child(1)?)?;
    let value = entry.child(4)?;
    let expansion = if value.kind() == "string" && value.child_count() == 3 {
        value.child(1)?
    } else {
        value
    };
    if expansion.kind() != "expansion" || expansion.child_count() != 3 {
        return None;
    }
    let subscript = expansion.child(1)?;
    if subscript.kind() != "subscript" {
        return None;
    }
    let name = child_by_field(subscript, "name")?;
    let index = child_by_field(subscript, "index")?;
    (associative_key(cx, index)? == key
        && index.start_byte() == name.end_byte() + 1
        && index.end_byte() + 1 == subscript.end_byte())
    .then_some((text(cx, name), key))
}

const EXIT_COMMANDS: [&str; 4] = ["return", "exit", "break", "continue"];

fn bash_exit_command(cx: &Cx<'_, '_>, n: Node<'_>) -> bool {
    if n.kind() != "command" {
        return false;
    }
    let Some(name) = child_by_field(n, "name") else {
        return false;
    };
    let name = text(cx, name);
    EXIT_COMMANDS.contains(&name) && !shadowed_command(cx, name)
}

fn bash_redundant_else(cx: &Cx<'_, '_>, n: Node<'_>) -> Option<Pos> {
    fn collect<'tree>(node: Node<'tree>, out: &mut Vec<Node<'tree>>) {
        if node.kind() == "comment" {
            return;
        }
        out.push(node);
    }

    if n.kind() != "if_statement" {
        return None;
    }
    let mut else_clause = None;
    for child in named_children(n) {
        match child.kind() {
            "elif_clause" => return None,
            "else_clause" => else_clause = Some(child),
            _ => {}
        }
    }
    let else_clause = else_clause?;

    let mut else_body = Vec::new();
    for child in named_children(else_clause) {
        collect(child, &mut else_body);
    }
    if else_body.is_empty() {
        return None;
    }

    let mut then_body = Vec::new();
    let mut cursor = n.walk();
    let condition_ids: Vec<_> = n
        .children_by_field_name("condition", &mut cursor)
        .map(|condition| condition.id())
        .collect();
    for child in named_children(n) {
        if matches!(child.kind(), "comment" | "else_clause" | "elif_clause")
            || condition_ids.contains(&child.id())
        {
            continue;
        }
        collect(child, &mut then_body);
    }
    let last = then_body.last()?;
    bash_exit_command(cx, *last).then_some(pos_of(else_clause))
}

fn visit_commands(cx: &Cx<'_, '_>, mut visit: impl FnMut(Node<'_>)) {
    let Some(root) = cx.root() else {
        return;
    };
    let mut cursor = root.walk();
    loop {
        let node = cursor.node();
        if matches!(node.kind(), "function_definition" | "command") {
            visit(node);
        }
        if cursor.goto_first_child() {
            continue;
        }
        while !cursor.goto_next_sibling() {
            if !cursor.goto_parent() {
                return;
            }
        }
    }
}

fn literal_word<'s>(cx: &Cx<'_, 's>, literal: Node<'_>) -> &'s str {
    let raw = text(cx, literal);
    match literal.kind() {
        "string" | "raw_string" => strip_quotes(raw),
        _ => raw.strip_prefix('\\').unwrap_or(raw),
    }
}

fn command_word<'s>(cx: &Cx<'_, 's>, command: Node<'_>) -> Option<&'s str> {
    let name = first_named_child(child_by_field(command, "name")?)?;
    Some(literal_word(cx, name))
}

fn dispatched_command<'s>(cx: &Cx<'_, 's>, command: Node<'_>) -> Option<&'s str> {
    let mut word = command_word(cx, command)?;
    let mut cursor = command.walk();
    let mut args = command.children_by_field_name("argument", &mut cursor);
    while matches!(word, "builtin" | "command") {
        word = args
            .by_ref()
            .map(|arg| literal_word(cx, arg))
            .find(|arg| !arg.starts_with('-'))?;
    }
    Some(word)
}

fn rebinds_checks(cx: &Cx<'_, '_>, command: Node<'_>) -> bool {
    match dispatched_command(cx, command) {
        Some("alias" | "eval") => true,
        Some("." | "source") => std::iter::successors(command.parent(), Node::parent)
            .any(|scope| scope.kind() == "function_definition"),
        _ => false,
    }
}

fn shadowed_command(cx: &Cx<'_, '_>, command: &str) -> bool {
    let declared = cx.file_names(FileSetKind::Module, || {
        let mut names = Vec::new();
        let mut dynamic_bindings = false;
        visit_commands(cx, |node| {
            if node.kind() == "command" {
                dynamic_bindings = dynamic_bindings || rebinds_checks(cx, node);
                return;
            }
            if let Some(name) = child_by_field(node, "name").map(|n| text(cx, n))
                && (matches!(name, "sleep" | "." | "source")
                    || EXIT_COMMANDS.contains(&name)
                    || SHUNIT_CHECKS.contains(&name))
                && !names.contains(&name)
            {
                names.push(name);
            }
        });
        if dynamic_bindings {
            names.extend(SHUNIT_CHECKS);
        }
        names
    });
    declared.contains(&command)
}

fn visible_function_shadow(cx: &Cx<'_, '_>, command: &str) -> bool {
    let named = |scope: Node<'_>| {
        scope.kind() == "function_definition"
            && child_by_field(scope, "name").is_some_and(|name| text(cx, name) == command)
    };
    let mut earlier = cx
        .levels
        .iter()
        .rev()
        .flat_map(|level| level.iter().rev().skip(1));
    cx.ancestors().any(named) || earlier.any(|&previous| named(previous))
}

impl LangHooks for BashHooks {
    fn shadow_filter(&self) -> ShadowKind {
        ShadowKind::Decls
    }

    fn forked_scope_kind(&self, kind: &str) -> bool {
        matches!(kind, "subshell" | "command_substitution")
    }

    fn decl_scope_parent(&self, depth: usize, node: Node<'_>, cx: &Cx<'_, '_>) -> usize {
        if node.kind() != "declaration_command" {
            return depth.saturating_sub(1);
        }
        let mut parent = depth.saturating_sub(1);
        let mut above = parent;
        for ancestor in cx.ancestors() {
            if ancestor.kind() == "function_definition" {
                parent = above;
                break;
            }
            above = above.saturating_sub(1);
        }
        parent
    }

    fn function<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>) -> Option<FunctionHead<'s>> {
        if n.kind() != "function_definition" {
            return None;
        }
        let name_node = child_by_field(n, "name")?;
        let name = text(cx, name_node);
        let redirected = cx
            .parent()
            .is_some_and(|parent| parent.kind() == "redirected_statement");
        let command = sole_command(n).filter(|_| !redirected);
        let (doc, doc_pos) = preceding_comments(cx, n, &["comment"], &[]);
        Some(FunctionHead {
            shadow_params: Vec::new(),
            name,
            name_pos: pos_of(name_node),
            visibility: Visibility::Exported,
            signature_forced: false,
            entry_point: false,
            in_test: false,
            is_overload: false,
            is_deprecated: false,
            is_decorated: false,
            is_trait_item: false,
            region: None,
            receiver: None,
            params: command
                .and_then(|call| positional_params(cx, name, call))
                .unwrap_or_default(),
            return_type: None,
            missing_annotations: Vec::new(),
            doc,
            doc_pos,
            sole_call: command.map(|call| call.id()),
        })
    }

    fn is_else_if(&self, _n: Node<'_>, _parent: Option<Node<'_>>) -> bool {
        false
    }

    fn redundant_else(&self, n: Node<'_>, cx: &Cx<'_, '_>) -> Option<Pos> {
        bash_redundant_else(cx, n)
    }

    fn blocking_sleep(&self, n: Node<'_>, cx: &Cx<'_, '_>) -> Option<Pos> {
        bash_blocking_sleep(cx, n)
    }

    fn barrel(&self, root: Node<'_>, cx: &Cx<'_, '_>) -> Option<Barrel> {
        barrel::barrel(cx, root)
    }

    fn assertion(&self, n: Node<'_>, cx: &Cx<'_, '_>) -> Option<Assertion> {
        calls::shunit_assertion(n, cx)
    }

    fn binds_flow_targets(&self, kind: &str) -> bool {
        kind == "for_statement"
    }

    fn decl_names<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>, out: &mut Vec<(&'s str, Pos)>) {
        decls::decl_names(cx, n, out);
    }

    fn write_roots<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>, out: &mut Vec<(&'s str, Pos)>) {
        let kind = n.kind();
        if cx.in_forked_scope() || (kind != "postfix_expression" && kind != "unary_expression") {
            return;
        }
        let own = trimmed(cx, n);
        if !own.contains("++") && !own.contains("--") {
            return;
        }
        let mut current = match first_named_child(n) {
            Some(first) => first,
            None => return,
        };
        loop {
            if current.kind() == "variable_name" {
                out.push((text(cx, current), pos_of(current)));
                return;
            }
            if current.kind() == "subscript" {
                match child_by_field(current, "name") {
                    Some(inner) => current = inner,
                    None => return,
                }
            } else {
                return;
            }
        }
    }

    fn call<'s>(&self, n: Node<'_>, cx: &Cx<'_, 's>) -> Option<CallHead<'s>> {
        if n.kind() != "command" {
            return None;
        }
        let name_node = child_by_field(n, "name")?;
        let mut callee_root = None;
        let mut is_simple_path = false;
        if let Some(inner) = first_named_child(name_node)
            && inner.kind() == "word"
            && is_bash_ident(text(cx, inner))
        {
            callee_root = Some(text(cx, inner));
            is_simple_path = true;
        }
        Some(CallHead {
            callee: text(cx, name_node),
            kind: CallKind::Plain,
            callee_root,
            is_simple_path,
            initializes_binding: is_binding_initializer(cx),
            args: bash_call_args(cx, n),
        })
    }

    fn struct_lit<'s>(
        &self,
        n: Node<'_>,
        cx: &Cx<'_, 's>,
    ) -> Option<sloplint_core::facts::FieldCopy<'s>> {
        if n.kind() != "array" {
            return None;
        }
        let mut parents = cx.ancestors();
        let assignment = parents.next()?;
        if assignment.kind() != "variable_assignment"
            || assignment.child(1)?.kind() != "="
            || !associative_declaration(cx, parents.next()?)
        {
            return None;
        }
        let target = child_by_field(assignment, "name")?;
        if target.kind() != "variable_name" {
            return None;
        }
        let mut source = None;
        let mut keys = std::collections::HashSet::new();
        let mut cursor = n.walk();
        for entry in n.named_children(&mut cursor) {
            if entry.kind() == "comment" {
                continue;
            }
            let (name, key) = copied_entry(cx, entry)?;
            if source.is_some_and(|previous| previous != name) || !keys.insert(key) {
                return None;
            }
            source = Some(name);
        }
        let source = source?;
        if source == text(cx, target) || !associative_source(cx, source) {
            return None;
        }
        Some(sloplint_core::facts::FieldCopy {
            pos: pos_of(n),
            fields: crate::hooks::narrow(keys.len()),
            source: Some(source),
        })
    }

    fn match_arm(&self, n: Node<'_>, cx: &Cx<'_, '_>) -> Option<WildcardArm> {
        if n.kind() != "case_item" {
            return None;
        }
        let mut cursor = n.walk();
        let wild = n
            .children_by_field_name("value", &mut cursor)
            .any(|v| trimmed(cx, v) == "*");
        wild.then_some(WildcardArm {
            pos: pos_of(n),
            enum_like: false,
            scrutinee: ScrutineeKind::Other,
            variant_count: 0,
            has_nullable_ctor: false,
        })
    }

    fn ambient<'s>(
        &self,
        n: Node<'_>,
        cx: &Cx<'_, 's>,
        in_function: bool,
        out: &mut Vec<(AmbientKind, &'s str, Pos)>,
    ) {
        if n.kind() == "declaration_command" && !in_function {
            let mut names = Vec::new();
            self.decl_names(n, cx, &mut names);
            for (name, pos) in names {
                out.push((AmbientKind::GlobalMutable, name, pos));
            }
            return;
        }
        if n.kind() == "command" && in_function {
            push_let_write(cx, n, out);
        }
    }

    fn dynamic(&self, n: Node<'_>, cx: &Cx<'_, '_>) -> Option<&'static str> {
        if n.kind() == "expansion" {
            if text(cx, n).starts_with("${!") {
                return Some("indirect expansion");
            }
            return None;
        }
        if n.kind() != "command" {
            return None;
        }
        let name = child_by_field(n, "name").map(|m| text(cx, m)).unwrap_or("");
        if name.contains('$') {
            return Some("computed command name");
        }
        if dispatched_command(cx, n) != Some("eval") {
            return None;
        }
        let word = command_word(cx, n);
        if word == Some("eval") && visible_function_shadow(cx, "eval") {
            return None;
        }
        if word == Some("command") {
            let mut cursor = n.walk();
            let informational = n
                .children_by_field_name("argument", &mut cursor)
                .map(|arg| literal_word(cx, arg))
                .take_while(|arg| arg.starts_with('-'))
                .any(|arg| {
                    arg.len() > 1 && !arg.starts_with("--") && arg[1..].contains(['v', 'V'])
                });
            if informational {
                return None;
            }
        }
        Some("eval")
    }
}
