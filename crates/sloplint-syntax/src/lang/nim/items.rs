use sloplint_core::facts::{
    AmbientKind, CallKind, Handler, Pos, ScrutineeKind, Stmt, TypeDef, Visibility, WildcardArm,
};
use tree_sitter::Node;

use super::calls::callee_of;
use super::{COMMENT_KINDS, declared_names, module_level, name_text, operator_text};
use crate::hooks::{
    Cx, FileSetKind, TypeHead, child_by_field, ident_root, named_children, pos_of, text,
};

const ENV_READS: &[&str] = &["getEnv", "existsEnv"];

const ENV_WRITES: &[&str] = &["putEnv", "delEnv"];

const ENV_OBJECT: &str = "os.environ";

pub(super) fn decl_names<'s>(cx: &Cx<'_, 's>, n: Node<'_>, out: &mut Vec<(&'s str, Pos)>) {
    if n.kind() == "var_section" {
        out.extend(section_bindings(cx, n));
    }
}

pub(super) fn section_names<'t>(section: Node<'t>, out: &mut Vec<Node<'t>>) {
    for declaration in named_children(section) {
        for list in named_children(declaration) {
            if list.kind() == "symbol_declaration_list" {
                declared_names(list, out);
            }
        }
    }
}

pub(super) fn write_root<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> Option<(&'s str, Pos)> {
    let target = match n.kind() {
        "assignment" => child_by_field(n, "left")?,
        "infix_expression" if is_assignment_operator(cx, n) => child_by_field(n, "left")?,
        "call" => increment_target(cx, n)?,
        _ => return None,
    };
    ident_root(cx, target, &["left"])
}

fn increment_target<'t>(cx: &Cx<'_, '_>, n: Node<'t>) -> Option<Node<'t>> {
    let mut function = child_by_field(n, "function")?;
    if function.kind() == "bracket_expression" {
        function = child_by_field(function, "left")?;
    }
    let receiver = (function.kind() == "dot_expression")
        .then(|| child_by_field(function, "left"))
        .flatten();
    let name = match receiver {
        Some(_) => child_by_field(function, "right")?,
        None => function,
    };
    if !matches!(text(cx, name), "inc" | "dec") {
        return None;
    }
    match receiver {
        Some(left) if text(cx, left) != "system" => Some(left),
        _ => named_children(n)
            .into_iter()
            .find(|child| child.kind() == "argument_list")?
            .named_child(0),
    }
}

fn is_assignment_operator(cx: &Cx<'_, '_>, n: Node<'_>) -> bool {
    operator_text(cx, n)
        .is_some_and(|op| op.ends_with('=') && !op.starts_with(['<', '>', '!', '=', '~', '?']))
}

pub(super) fn typedef<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> Option<TypeHead<'s>> {
    let symbol = named_children(n)
        .into_iter()
        .find(|child| child.kind() == "type_symbol_declaration")?;
    let name = child_by_field(symbol, "name")?;
    let visibility = if name.kind() == "exported_symbol" {
        Visibility::Exported
    } else {
        Visibility::Private
    };
    Some(TypeHead {
        def: Some(TypeDef {
            name: name_text(cx, name),
            pos: pos_of(name),
            visibility,
            abstraction: named_children(n)
                .iter()
                .any(|child| child.kind() == "concept_declaration"),
        }),
        impls: Vec::new(),
        container: None,
    })
}

pub(super) fn wildcard_arm(cx: &Cx<'_, '_>, n: Node<'_>) -> Option<WildcardArm> {
    let case = cx.parent().filter(|parent| parent.kind() == "case")?;
    let mut variant_count = 0u32;
    for branch in named_children(case) {
        if branch.kind() != "of_branch" {
            continue;
        }
        let labels = child_by_field(branch, "values")?;
        for label in named_children(labels) {
            if COMMENT_KINDS.contains(&label.kind()) {
                continue;
            }
            if !super::calls::is_path(label) {
                return None;
            }
            variant_count += 1;
        }
    }
    let scrutinee = match child_by_field(case, "value")?.kind() {
        "identifier" => ScrutineeKind::Ident,
        "dot_expression" => ScrutineeKind::Field,
        _ => ScrutineeKind::Other,
    };
    (variant_count > 0).then_some(WildcardArm {
        pos: pos_of(n),
        enum_like: true,
        scrutinee,
        variant_count,
        has_nullable_ctor: false,
    })
}

pub(super) fn handler<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> Option<Handler<'s>> {
    if n.kind() != "except_branch" {
        return None;
    }
    let bound = child_by_field(n, "values")
        .and_then(|values| named_children(values).pop())
        .filter(|last| child_by_field(*last, "operator").is_some_and(|op| op.kind() == "as"))
        .and_then(|last| child_by_field(last, "right"))
        .map(|name| text(cx, name));
    let body = child_by_field(n, "consequence")?;
    let stmts = named_children(body)
        .into_iter()
        .filter(|stmt| !COMMENT_KINDS.contains(&stmt.kind()))
        .filter(|stmt| stmt.kind() != "discard_statement" || stmt.named_child_count() > 0)
        .map(|stmt| handler_stmt(cx, stmt, bound))
        .collect();
    Some(Handler {
        pos: pos_of(n),
        stmts,
        has_else: false,
        try_imports_only: false,
        in_cleanup: false,
    })
}

fn handler_stmt<'s>(cx: &Cx<'_, 's>, stmt: Node<'_>, bound: Option<&str>) -> Stmt<'s> {
    match stmt.kind() {
        "raise_statement" => match stmt.named_child(0) {
            None => Stmt::Rethrow,
            Some(raised) if bound == Some(text(cx, raised)) => Stmt::Rethrow,
            Some(_) => Stmt::Other,
        },
        "call" | "dot_generic_call" | "generalized_string" => {
            callee_of(cx, stmt).map_or(Stmt::Other, |(callee, ..)| Stmt::Call {
                callee,
                kind: CallKind::Plain,
            })
        }
        _ => Stmt::Other,
    }
}

pub(super) fn ambient<'s>(
    cx: &Cx<'_, 's>,
    n: Node<'_>,
    in_function: bool,
    out: &mut Vec<(AmbientKind, &'s str, Pos)>,
) {
    if n.kind() == "var_section" {
        if !in_function {
            out.extend(
                section_bindings(cx, n)
                    .into_iter()
                    .map(|(name, pos)| (AmbientKind::GlobalMutable, name, pos)),
            );
        }
        return;
    }
    if in_function
        && let Some((root, pos)) = write_root(cx, n)
        && module_globals(cx).contains(&root)
    {
        out.push((AmbientKind::GlobalWrite, root, pos));
    }
    if !matches!(n.kind(), "call" | "generalized_string") {
        return;
    }
    let Some((callee, ..)) = callee_of(cx, n) else {
        return;
    };
    let last = callee.rsplit('.').next().unwrap_or(callee);
    if ENV_READS.contains(&last) {
        out.push((AmbientKind::EnvRead, callee, pos_of(n)));
    } else if ENV_WRITES.contains(&last) {
        out.push((AmbientKind::GlobalWrite, ENV_OBJECT, pos_of(n)));
    }
}

fn section_bindings<'s>(cx: &Cx<'_, 's>, section: Node<'_>) -> Vec<(&'s str, Pos)> {
    let mut names = Vec::new();
    section_names(section, &mut names);
    names
        .into_iter()
        .map(|name| (name_text(cx, name), pos_of(name)))
        .collect()
}

fn module_globals<'a, 's>(cx: &'a Cx<'_, 's>) -> &'a [&'s str] {
    cx.file_names(FileSetKind::Scope, || {
        let Some(root) = cx.root() else {
            return Vec::new();
        };
        let mut sections = Vec::new();
        module_level(root, &["var_section"], &mut sections);
        sections
            .into_iter()
            .flat_map(|section| {
                section_bindings(cx, section)
                    .into_iter()
                    .map(|(name, _)| name)
            })
            .collect()
    })
}
