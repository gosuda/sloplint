use std::collections::{HashMap, HashSet};

use sloplint_core::facts::{ScrutineeKind, WildcardArm};
use tree_sitter::Node;

use crate::hooks::{
    Cx, any_named_child, child_by_field, find_named_child, has_child_kind, narrow,
    only_named_child_matching, pos_of, text,
};

pub(super) fn match_arm(n: Node<'_>, cx: &Cx<'_, '_>) -> Option<WildcardArm> {
    let switch = cx.parent()?;
    let field = match (switch.kind(), n.kind()) {
        ("type_switch_statement", "default_case") => "value",
        ("switch_expression", "switch_default_arm") if has_child_kind(switch, "type") => "tag",
        _ => return None,
    };
    let value = child_by_field(switch, field).filter(|v| v.kind() == "identifier")?;
    let name = text(cx, value);
    if name == "_" {
        return None;
    }
    let ty = parameter_type(cx, name)?;
    let mut members = union_members(cx, text(cx, ty))?;
    if shadowed(cx, name, ty, &members) {
        return None;
    }
    let variant_count = case_count(cx, switch, &mut members)?;
    (variant_count >= 2).then_some(WildcardArm {
        pos: pos_of(n),
        enum_like: true,
        scrutinee: ScrutineeKind::Ident,
        variant_count,
        has_nullable_ctor: false,
    })
}

fn parameter_type<'t>(cx: &Cx<'t, '_>, name: &str) -> Option<Node<'t>> {
    let function = cx.ancestors().find(|node| {
        matches!(
            node.kind(),
            "function_declaration" | "method_declaration" | "func_literal" | "lambda_expression"
        )
    })?;
    let mut parameter = None;
    for list in ["parameters", "result"]
        .into_iter()
        .filter_map(|field| child_by_field(function, field))
        .filter(|list| list.kind() == "parameter_list")
    {
        let mut cursor = list.walk();
        for param in list
            .named_children(&mut cursor)
            .filter(|param| param.kind() == "parameter_declaration" && binds(cx, *param, name))
        {
            if parameter.replace(param).is_some() {
                return None;
            }
        }
    }
    child_by_field(parameter?, "type").filter(|ty| ty.kind() == "type_identifier")
}

fn union_members<'s>(cx: &Cx<'_, 's>, name: &str) -> Option<HashSet<&'s str>> {
    let root = cx.root()?;
    let mut cursor = root.walk();
    let mut types = HashMap::new();
    for decl in root
        .named_children(&mut cursor)
        .filter(|n| n.kind() == "type_declaration")
    {
        let mut cursor = decl.walk();
        for spec in decl
            .named_children(&mut cursor)
            .filter(|n| n.kind() != "comment")
        {
            let id = text(cx, child_by_field(spec, "name")?);
            if id != "_" && types.insert(id, spec).is_some() {
                return None;
            }
        }
    }
    let spec = *types.get(name)?;
    if spec.kind() != "type_spec" || child_by_field(spec, "type_parameters").is_some() {
        return None;
    }
    let interface = child_by_field(spec, "type").filter(|ty| ty.kind() == "interface_type")?;
    let union = only_named_child_matching(interface, |n| {
        !matches!(n.kind(), "comment" | "method_elem")
    })?;
    if union.kind() != "type_elem" {
        return None;
    }
    let mut members = HashSet::new();
    let mut cursor = union.walk();
    for member in union
        .named_children(&mut cursor)
        .filter(|n| n.kind() != "comment")
    {
        let term = text(cx, member);
        if member.kind() != "type_identifier"
            || !concrete(cx, &types, term)
            || !members.insert(term)
        {
            return None;
        }
    }
    (members.len() >= 2).then_some(members)
}

fn concrete(cx: &Cx<'_, '_>, types: &HashMap<&str, Node<'_>>, name: &str) -> bool {
    const PRIMITIVES: &[&str] = &[
        "bool",
        "string",
        "byte",
        "rune",
        "int",
        "int8",
        "int16",
        "int32",
        "int64",
        "uint",
        "uint8",
        "uint16",
        "uint32",
        "uint64",
        "uintptr",
        "float32",
        "float64",
        "complex64",
        "complex128",
    ];
    let Some(&spec) = types.get(name) else {
        return PRIMITIVES.contains(&name);
    };
    if spec.kind() != "type_spec" || child_by_field(spec, "type_parameters").is_some() {
        return false;
    }
    child_by_field(spec, "type").is_some_and(|ty| match ty.kind() {
        "type_identifier" => {
            PRIMITIVES.contains(&text(cx, ty)) && !types.contains_key(text(cx, ty))
        }
        "struct_type" | "array_type" | "slice_type" | "map_type" | "channel_type"
        | "pointer_type" | "function_type" => true,
        _ => false,
    })
}

fn case_count(cx: &Cx<'_, '_>, switch: Node<'_>, members: &mut HashSet<&str>) -> Option<u32> {
    let total = members.len();
    let mut nil = false;
    let mut cursor = switch.walk();
    for case in switch
        .named_children(&mut cursor)
        .filter(|n| matches!(n.kind(), "type_case" | "switch_type_arm"))
    {
        let mut cursor = case.walk();
        for ty in case
            .children_by_field_name("type", &mut cursor)
            .filter(|ty| ty.is_named() && ty.kind() != "comment")
        {
            let term = text(cx, ty);
            if term == "nil" && !nil {
                nil = true;
            } else if ty.kind() != "type_identifier" || !members.remove(term) {
                return None;
            }
        }
    }
    Some(narrow(total - members.len()))
}

fn binds(cx: &Cx<'_, '_>, node: Node<'_>, name: &str) -> bool {
    any_named_child(node, |n| n.kind() == "identifier" && text(cx, n) == name)
}

fn shadows_value(cx: &Cx<'_, '_>, mut node: Node<'_>, name: &str) -> bool {
    while node.kind() == "labeled_statement" {
        let Some(stmt) = find_named_child(node, |n| !matches!(n.kind(), "label_name" | "comment"))
        else {
            return false;
        };
        node = stmt;
    }
    match node.kind() {
        "short_var_declaration" | "range_clause" | "receive_statement" => {
            has_child_kind(node, ":=")
                && child_by_field(node, "left").is_some_and(|left| binds(cx, left, name))
        }
        "var_spec" | "const_spec" => binds(cx, node, name),
        "var_declaration" | "var_spec_list" | "const_declaration" | "for_clause" => {
            any_named_child(node, |child| shadows_value(cx, child, name))
        }
        _ => false,
    }
}

fn shadowed(cx: &Cx<'_, '_>, name: &str, ty: Node<'_>, members: &HashSet<&str>) -> bool {
    let type_name = text(cx, ty);
    let hides_type = |id: Node<'_>| {
        let ident = text(cx, id);
        ident == type_name || members.contains(ident)
    };
    for (depth, pair) in cx.levels.windows(2).rev().enumerate() {
        let (Some(&scope), Some((_, earlier))) = (pair[0].last(), pair[1].split_last()) else {
            continue;
        };
        if scope.kind() == "source_file" {
            break;
        }
        let field = match scope.kind() {
            "type_switch_statement" if depth != 0 => Some("alias"),
            "const_for_statement" if has_child_kind(scope, ":=") => Some("left"),
            _ => None,
        };
        if scope.start_byte() > ty.start_byte()
            && field
                .and_then(|field| child_by_field(scope, field))
                .is_some_and(|target| binds(cx, target, name))
        {
            return true;
        }
        if earlier.iter().any(|&prev| match prev.kind() {
            "type_declaration" => any_named_child(prev, |spec| {
                child_by_field(spec, "name").is_some_and(hides_type)
            }),
            "type_parameter_list" => any_named_child(prev, |param| {
                any_named_child(param, |id| id.kind() == "identifier" && hides_type(id))
            }),
            _ => prev.start_byte() > ty.start_byte() && shadows_value(cx, prev, name),
        }) {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use crate::{CustomRules, FileInput, Parsers, analyze};
    use sloplint_core::lang::Lang;
    use sloplint_core::role::CodeRole;

    #[test]
    fn only_distinct_members_of_a_closed_union_count_as_variants() {
        let mut parsers = Parsers::new();
        let rules = CustomRules::compile(&[]).expect("empty rule set");
        for (terms, cases, expected) in [
            ("int | string | bool", "int, string, nil", Some(2)),
            ("int | string | bool", "int, nil", None),
            ("int | string | bool", "int, string, float64", None),
            ("int | string | bool", "int, string, int", None),
            ("int | string | ~bool", "int, string", None),
            ("int | string | any", "int, string", None),
        ] {
            for body in [
                format!("switch x.(type) {{\n case {cases}:\n default:\n }}"),
                format!("_ = switch x.(type) {{\n case {cases} => 1\n default => 0\n }}"),
            ] {
                let source = format!(
                    "package p\ntype U interface {{ {terms} }}\nfunc f(x U) {{\n {body}\n}}\n"
                );
                let input = FileInput {
                    lang: Lang::Logos,
                    path: "types.lgo",
                    source: &source,
                    role: CodeRole::Library,
                };
                let analysis = analyze(&mut parsers, &input, &rules);
                assert_eq!(analysis.parse_error, None, "{source}");
                let mut arms = analysis.facts.wildcard_arms.iter();
                assert_eq!(
                    arms.next().map(|arm| arm.variant_count),
                    expected,
                    "{source}"
                );
                assert_eq!(arms.next(), None, "{source}");
            }
        }
    }
}
