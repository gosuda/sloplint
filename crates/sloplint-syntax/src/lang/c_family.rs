use sloplint_core::facts::{
    AmbientKind, Arg, ArgShape, AssertShape, Assertion, Param, Pos, PrimitiveKind,
};
use sloplint_core::lang::Lang;
use std::borrow::Cow;
use tree_sitter::Node;

pub(crate) mod flow;
pub(super) mod functions;
pub(super) mod lookup;

use crate::hooks::{
    Cx, any_named_child, child_by_field, find_named_child, first_named_child,
    first_named_child_matching, named_children, narrow, only_named_child_matching, pos_of, slice,
    strip_quotes, text,
};

pub(crate) fn flat(t: &str) -> String {
    t.chars().filter(|c| !c.is_whitespace()).collect()
}
pub(crate) fn angles(t: &str) -> &str {
    t.strip_prefix('<')
        .unwrap_or(t)
        .strip_suffix('>')
        .unwrap_or(t)
}
pub(crate) fn include_module<'s>(cx: &Cx<'_, 's>, path: Node<'_>) -> Cow<'s, str> {
    let raw = text(cx, path);
    match path.kind() {
        "system_lib_string" => Cow::Borrowed(angles(raw)),
        "string_literal" => {
            let module = strip_quotes(raw);
            if !module.contains('/')
                && Lang::from_path(module).is_some_and(|lang| lang.namespace() == Lang::C)
            {
                return Cow::Owned(format!("./{module}"));
            }
            Cow::Borrowed(module)
        }
        _ => Cow::Borrowed(raw),
    }
}
pub(crate) fn word<'s>(cx: &Cx<'_, 's>, n: Node<'_>, kinds: &[&str], words: &[&str]) -> bool {
    any_named_child(n, |c| {
        kinds.contains(&c.kind()) && words.contains(&text(cx, c))
    })
}
/// `static` linkage spelled as a `storage_class_specifier` or as a
/// `macro_attribute` whose name implies it (CMSIS `__STATIC_INLINE`,
/// `__STATIC_FORCEINLINE` expand to `static inline`).
pub(crate) fn has_static<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> bool {
    word(cx, n, &["storage_class_specifier"], &["static"])
        || word(
            cx,
            n,
            &["macro_attribute"],
            &["__STATIC_INLINE", "__STATIC_FORCEINLINE"],
        )
}
pub(super) fn same_tokens<'t>(cx: &Cx<'_, '_>, left: Node<'t>, right: Node<'t>) -> bool {
    let tokens = |root: Node<'t>| {
        let mut cursor = root.walk();
        std::iter::successors(Some(root), move |_| {
            if cursor.goto_first_child() {
                return Some(cursor.node());
            }
            while !cursor.goto_next_sibling() {
                if !cursor.goto_parent() {
                    return None;
                }
            }
            Some(cursor.node())
        })
        .filter(|node| !node.is_extra() && node.child_count() == 0)
        .map(move |node| (node.kind_id(), text(cx, node)))
    };
    text(cx, left) == text(cx, right) || tokens(left).eq(tokens(right))
}
pub(crate) fn inner(n: Node<'_>) -> Option<Node<'_>> {
    child_by_field(n, "declarator").or_else(|| {
        find_named_child(n, |child| {
            !child.is_extra()
                && !matches!(
                    child.kind(),
                    "macro_attribute"
                        | "ms_call_modifier"
                        | "type_qualifier"
                        | "attribute_specifier"
                )
        })
    })
}
pub(crate) fn unwrap<'n>(n: Node<'n>, wrap: &[&str]) -> Node<'n> {
    let mut current = n;
    loop {
        if !wrap.contains(&current.kind()) {
            break;
        }
        let Some(found) = inner(current) else {
            break;
        };
        current = found;
    }
    current
}
pub(crate) fn leaf<'n>(n: Node<'n>, wrap: &[&str]) -> Node<'n> {
    unwrap(
        match n.kind() {
            "init_declarator" => child_by_field(n, "declarator").unwrap_or(n),
            _ => n,
        },
        wrap,
    )
}
pub(crate) fn span<'s>(cx: &Cx<'_, 's>, ty: Node<'_>, end: Node<'_>) -> &'s str {
    let shown = slice(cx.src, ty.start_byte(), end.start_byte()).trim();
    if !shown.is_empty() {
        shown
    } else {
        text(cx, ty)
    }
}
pub(crate) fn param_target<'n>(d: Node<'n>, wrap: &[&str]) -> (Option<Node<'n>>, bool) {
    let mut current = d;
    let mut callable = false;
    loop {
        if current.kind() == "function_declarator" {
            callable = true;
        } else if !wrap.contains(&current.kind()) {
            break;
        }
        let Some(found) = inner(current) else {
            break;
        };
        current = found;
    }
    (
        (current.kind() == "identifier").then_some(current),
        callable,
    )
}

pub(crate) struct CDeclarators {
    pub(crate) wrap: &'static [&'static str],
    pub(crate) envs: &'static [&'static str],
}

pub(crate) static C_DECLARATORS: CDeclarators = CDeclarators {
    wrap: &[
        "pointer_declarator",
        "block_pointer_declarator",
        "array_declarator",
        "parenthesized_declarator",
        "attributed_declarator",
    ],
    envs: &["getenv", "secure_getenv", "_dupenv_s"],
};

pub(crate) static CPP_DECLARATORS: CDeclarators = CDeclarators {
    wrap: &[
        "reference_declarator",
        "pointer_declarator",
        "array_declarator",
        "parenthesized_declarator",
        "attributed_declarator",
    ],
    envs: &[
        "getenv",
        "std::getenv",
        "::getenv",
        "secure_getenv",
        "_dupenv_s",
    ],
};

pub(crate) fn func_parts(n: Node<'_>) -> Option<(Node<'_>, Node<'_>)> {
    let mut current = child_by_field(n, "declarator")?;
    let mut function = None;
    loop {
        match current.kind() {
            "identifier" => return function.map(|fd| (fd, current)),
            "function_declarator" => function = Some(current),
            kind if !C_DECLARATORS.wrap.contains(&kind) => return None,
            _ => {}
        }
        current = inner(current)?;
    }
}

pub(crate) fn params<'s>(
    cx: &Cx<'_, 's>,
    fd: Node<'_>,
    decls: &CDeclarators,
    decl_kinds: &[&str],
) -> Vec<Param<'s>> {
    let mut out = Vec::new();
    let Some(list) = child_by_field(fd, "parameters") else {
        return out;
    };
    for c in named_children(list) {
        if !decl_kinds.contains(&c.kind()) {
            continue;
        }
        if let Some(found) = param(cx, c, decls) {
            out.push(found);
        }
    }
    out
}

pub(crate) fn init_value(cx: &Cx<'_, '_>, n: Node<'_>) -> bool {
    if let Some(value) = cx
        .parent()
        .filter(|parent| parent.kind() == "init_declarator")
        .and_then(|parent| child_by_field(parent, "value"))
    {
        return value.id() == n.id();
    }
    // A braced-macro member read tags `int fd = f();` as a
    // `field_declaration` whose initializer is `default_value` — the
    // call still initializes a binding (likewise a real member
    // default). One field declaration repeats `declarator` +
    // `default_value` per variable (`int a = f(), b = g();`), so every
    // `default_value` child counts, not just the first.
    if let Some(parent) = cx
        .parent()
        .filter(|parent| parent.kind() == "field_declaration")
    {
        let mut cursor = parent.walk();
        return parent
            .children_by_field_name("default_value", &mut cursor)
            .any(|value| value.id() == n.id());
    }
    false
}

pub(crate) fn primitive_kind_of(ty: Option<&str>) -> PrimitiveKind {
    let text = ty.unwrap_or("");
    let stars = text.bytes().filter(|&b| b == b'*').count();
    primitive_with_pointers(text, stars)
}

fn primitive_with_pointers(text: &str, stars: usize) -> PrimitiveKind {
    if text.bytes().any(|b| b == b'<') {
        return PrimitiveKind::Other;
    }
    let pointer = stars > 0;
    let mut base = "";
    let mut signed = false;
    for tok in text.split(|c: char| !c.is_ascii_alphanumeric() && c != '_') {
        if tok.is_empty() {
            continue;
        }
        if tok == "unsigned" || tok == "signed" {
            signed = true;
        }
        base = tok;
    }
    match base {
        "bool" | "_Bool" | "BOOL" if !pointer => PrimitiveKind::Bool,
        "string" => PrimitiveKind::Str,
        "NSString" if stars <= 1 => PrimitiveKind::Str,
        "char" if pointer && stars == 1 && !signed => PrimitiveKind::Str,
        "short" | "int" | "long" | "signed" | "unsigned" | "size_t" | "ssize_t" | "NSInteger"
        | "NSUInteger" | "int8_t" | "int16_t" | "int32_t" | "int64_t" | "uint8_t" | "uint16_t"
        | "uint32_t" | "uint64_t"
            if !pointer =>
        {
            PrimitiveKind::Int
        }
        "float" | "double" | "CGFloat" if !pointer => PrimitiveKind::Float,
        _ => PrimitiveKind::Other,
    }
}

pub(crate) fn is_simple_callee(n: Node<'_>) -> bool {
    let mut current = n;
    loop {
        match current.kind() {
            "identifier" => return true,
            "field_expression" => match child_by_field(current, "argument") {
                Some(argument) => current = argument,
                None => return false,
            },
            _ => return false,
        }
    }
}

pub(crate) fn defaulted_param<'s>(
    cx: &Cx<'_, 's>,
    p: Node<'_>,
    name: &'s str,
    ty: Option<&'s str>,
) -> Param<'s> {
    Param {
        name,
        ty,
        primitive_kind: primitive_kind_of(ty),
        has_default: child_by_field(p, "default_value").is_some(),
        bool_default: child_by_field(p, "default_value")
            .is_some_and(|d| text(cx, d) == "true" || text(cx, d) == "false"),
        keyword_only: false,
        is_variadic: false,
    }
}

pub(crate) fn param<'s>(cx: &Cx<'_, 's>, p: Node<'_>, decls: &CDeclarators) -> Option<Param<'s>> {
    let ty_node = child_by_field(p, "type")?;
    let declarator = child_by_field(p, "declarator");
    let (named, callable) = declarator.map_or((None, false), |d| param_target(d, decls.wrap));
    let name = named.map(|l| text(cx, l)).unwrap_or("");
    let ty = match (named, declarator) {
        (Some(found), _) if !callable => span(cx, ty_node, found),
        (_, Some(d)) => slice(cx.src, p.start_byte(), d.end_byte()),
        (_, None) => text(cx, ty_node),
    };
    if name.is_empty() && ty == "void" {
        return None;
    }
    Some(defaulted_param(cx, p, name, Some(ty)))
}

pub(crate) fn const_pointer(cx: &Cx<'_, '_>, d: Node<'_>, wrap: &[&str]) -> bool {
    let mut current = match d.kind() {
        "init_declarator" => child_by_field(d, "declarator").unwrap_or(d),
        _ => d,
    };
    let mut innermost_const = false;
    while wrap.contains(&current.kind()) {
        if current.kind() == "pointer_declarator" {
            innermost_const = any_named_child(current, |c| {
                c.kind() == "type_qualifier" && text(cx, c) == "const"
            });
        }
        let Some(found) = inner(current) else {
            break;
        };
        current = found;
    }
    innermost_const
}
fn push_structured_binding<'s>(cx: &Cx<'_, 's>, n: Node<'_>, out: &mut Vec<(&'s str, Pos)>) {
    for id in named_children(n) {
        if id.kind() == "identifier" {
            out.push((text(cx, id), pos_of(id)));
        }
    }
}
pub(crate) fn decl_info<'s>(
    cx: &Cx<'_, 's>,
    n: Node<'_>,
    wrap: &[&str],
) -> (Vec<(&'s str, Pos)>, bool) {
    let mut cursor = n.walk();
    let mut out = Vec::new();
    let mut func = false;
    for d in n.children_by_field_name("declarator", &mut cursor) {
        let found = leaf(d, wrap);
        if found.kind() == "function_declarator" {
            func = true;
        } else if found.kind() == "structured_binding_declarator" {
            push_structured_binding(cx, found, &mut out);
        } else {
            let ordinary_field = found.kind() == "field_identifier"
                && !std::iter::successors(d.next_sibling(), Node::next_sibling)
                    .find(|n| !n.is_extra())
                    .is_some_and(|n| n.kind() == "bitfield_clause");
            if (found.kind() == "identifier" || ordinary_field) && !const_pointer(cx, d, wrap) {
                out.push((text(cx, found), pos_of(found)));
            }
        }
    }
    (out, func)
}
pub(crate) fn root_of<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> Option<(&'s str, Pos)> {
    let mut current = n;
    loop {
        match current.kind() {
            "identifier" => return Some((text(cx, current), pos_of(current))),
            "field_expression" | "subscript_expression" | "pointer_expression" => {
                let next = child_by_field(current, "argument")?;
                current = next
            }
            "parenthesized_expression" => {
                let next = first_named_child(current)?;
                current = next
            }
            _ => return None,
        }
    }
}
pub(crate) fn env_ambient<'s>(
    cx: &Cx<'_, 's>,
    n: Node<'_>,
    out: &mut Vec<(AmbientKind, &'s str, Pos)>,
    envs: &[&str],
) {
    let Some(func) = child_by_field(n, "function") else {
        return;
    };
    let raw = text(cx, func);
    if raw.bytes().any(|b| b == b'(' || b == b')') {
        return;
    }
    if envs.contains(&raw)
        || raw.bytes().any(|b| b.is_ascii_whitespace()) && envs.contains(&flat(raw).as_str())
    {
        out.push((AmbientKind::EnvRead, raw, pos_of(n)));
    }
}
pub(crate) fn bin_op<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> Option<&'s str> {
    if n.child_count() != 3 {
        return None;
    }
    n.child(1).map(|op| text(cx, op))
}
pub(crate) fn first_arg(n: Node<'_>) -> Option<Node<'_>> {
    child_by_field(n, "arguments").and_then(|a| find_named_child(a, |c| c.kind() != "comment"))
}
pub(crate) fn plain_assert(cx: &Cx<'_, '_>, n: Node<'_>) -> Assertion {
    let first = first_arg(n);
    let mut has_message = false;
    let mut comparison = false;
    if let Some(found) = first.filter(|a| a.kind() == "binary_expression") {
        let op = bin_op(cx, found).unwrap_or("");
        if op == "&&" {
            has_message =
                child_by_field(found, "right").is_some_and(|r| r.kind() == "string_literal");
        }
        comparison = op == "==" || op == "!=";
    }
    let shape = if comparison {
        AssertShape::TopEqNe
    } else if first.is_some_and(|a| a.kind() == "identifier") {
        AssertShape::BareName
    } else {
        AssertShape::Other
    };
    Assertion {
        pos: pos_of(n),
        has_message,
        comparison,
        shape,
        in_typecheck: false,
        value_is_bool_literal: false,
    }
}
pub(crate) fn pair_source<'s>(cx: &Cx<'_, 's>, pair: Node<'_>) -> Option<&'s str> {
    if pair.kind() != "initializer_pair" {
        return None;
    }
    let value = child_by_field(pair, "value")?;
    if value.kind() != "field_expression" {
        return None;
    }
    let designator = designator_of(cx, pair)?;
    let field = child_by_field(value, "field")?;
    if designator != text(cx, field) {
        return None;
    }
    let arg = child_by_field(value, "argument")?;
    if arg.kind() != "identifier" {
        return None;
    }
    Some(text(cx, arg))
}
pub(crate) fn designator_of<'s>(cx: &Cx<'_, 's>, pair: Node<'_>) -> Option<&'s str> {
    for c in named_children(pair) {
        if c.kind() == "field_designator" {
            let found = first_named_child_matching(c, &["field_identifier"])?;
            return Some(text(cx, found));
        }
        if c.kind() == "field_identifier" {
            return Some(text(cx, c));
        }
    }
    None
}
pub(crate) fn in_function(cx: &Cx<'_, '_>) -> bool {
    cx.ancestors().any(|a| a.kind() == "function_definition")
}
pub(crate) fn collect_fragments<'s>(
    cx: &Cx<'_, 's>,
    n: Node<'_>,
    kinds: &[&str],
    out: &mut Vec<&'s str>,
) {
    for i in 0..n.child_count() {
        if let Some(found) = n.child(i)
            && kinds.contains(&found.kind())
        {
            out.push(text(cx, found));
        }
    }
}
pub(crate) fn sole_call(body: Node<'_>) -> Option<usize> {
    if body.kind() != "compound_statement" {
        return None;
    }
    let stmt = only_named_child_matching(body, |c| c.kind() != "comment")?;
    if stmt.kind() != "expression_statement" && stmt.kind() != "return_statement" {
        return None;
    }
    let expr = child_by_field(stmt, "expression").or_else(|| first_named_child(stmt))?;
    (expr.kind() == "call_expression").then_some(expr.id())
}
pub(crate) fn call_args<'s>(
    cx: &Cx<'_, 's>,
    args_node: Node<'_>,
    shape: fn(&Cx<'_, 's>, Node<'_>) -> ArgShape<'s>,
) -> Vec<Arg<'s>> {
    let mut args = Vec::new();
    for c in named_children(args_node) {
        if c.kind() == "comment" {
            continue;
        }
        args.push(Arg {
            shape: shape(cx, c),
            start_line: narrow(c.start_position().row) + 1,
            end_line: narrow(c.end_position().row) + 1,
        });
    }
    args
}
pub(crate) fn dynamic_name_argument(n: Node<'_>, index: usize) -> Option<Node<'_>> {
    let args = child_by_field(n, "arguments")?;
    let mut position = 0;
    for c in named_children(args) {
        if c.kind() == "comment" {
            continue;
        }
        if position == index {
            return Some(c);
        }
        position += 1;
    }
    None
}
pub(crate) fn is_plain_dynamic_name(n: Node<'_>) -> bool {
    let target = strip_parens(n);
    if matches!(target.kind(), "string_literal" | "raw_string_literal") {
        return true;
    }
    if boxed_string(target) {
        return true;
    }
    if target.kind() != "concatenated_string" {
        return false;
    }
    let mut found = false;
    for c in named_children(target) {
        if c.kind() == "comment" {
            continue;
        }
        let inner = strip_parens(c);
        if matches!(inner.kind(), "string_literal" | "raw_string_literal") {
            found = true;
            continue;
        }
        if boxed_string(inner) {
            found = true;
            continue;
        }
        return false;
    }
    found
}
fn strip_parens(n: Node<'_>) -> Node<'_> {
    let mut current = n;
    while current.kind() == "parenthesized_expression" {
        let Some(next) = first_named_child(current) else {
            break;
        };
        current = next;
    }
    current
}
fn boxed_string(n: Node<'_>) -> bool {
    if n.kind() != "at_expression" {
        return false;
    }
    first_named_child(n).is_some_and(|inner| inner.kind() == "string_literal")
}

#[test]
fn quoted_includes_but_not_system_includes_cover_same_directory_modules() {
    use crate::{CustomRules, FileInput, Parsers, analyze};
    use sloplint_core::facts::WorldFacts;
    use sloplint_core::module_keys::import_keys;
    use sloplint_core::role::CodeRole;

    let rules = CustomRules::compile(&[]).expect("empty rule set");
    let mut parsers = Parsers::new();
    for (lang, path, source, local) in [
        (
            Lang::C,
            "src/smoke_test.c",
            "#include \"calc.h\"\n#include <time.h>\n",
            "src/calc",
        ),
        (
            Lang::Cpp,
            "src/smoke_test.cpp",
            "#include \"format.v2.hpp\"\n#include <time.h>\n",
            "src/format.v2",
        ),
        (
            Lang::ObjC,
            "src/WidgetTests.m",
            "#import \"Bridge.h\"\n#import <time.h>\n",
            "src/Bridge",
        ),
    ] {
        let input = FileInput {
            lang,
            path,
            source,
            role: CodeRole::Test,
        };
        let analysis = analyze(&mut parsers, &input, &rules);
        assert_eq!(analysis.parse_error, None, "{path}");
        let world = WorldFacts::from_facts(&analysis.facts);
        let keys: Vec<_> = world
            .imports
            .iter()
            .flat_map(|spec| import_keys(lang, path, spec))
            .collect();
        assert!(keys.iter().any(|key| key == local), "{path}: {keys:?}");
        assert!(
            !keys.iter().any(|key| key == "src/time"),
            "{path}: {keys:?}"
        );
    }
}
