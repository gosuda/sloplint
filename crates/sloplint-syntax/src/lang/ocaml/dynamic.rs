use tree_sitter::Node;

use super::funcs::pattern_names;
use crate::hooks::{
    Cx, child_by_field, find_named_child, first_of_kind, has_child_kind, named_children, text,
};

const LOADERS: &[(&str, &str)] = &[
    ("loadfile", "Dynlink.loadfile"),
    ("loadfile_private", "Dynlink.loadfile_private"),
];

#[derive(Clone, Copy, PartialEq, Eq)]
struct Path<'s> {
    module: Option<&'s str>,
    value: &'s str,
}

fn expression(mut node: Node<'_>) -> Option<Node<'_>> {
    while matches!(node.kind(), "parenthesized_expression" | "typed_expression") {
        node = child_by_field(node, "expression")?;
    }
    Some(node)
}

fn value_path<'s>(node: Node<'_>, cx: &Cx<'_, 's>) -> Option<Path<'s>> {
    let node = expression(node)?;
    if node.kind() != "value_path" {
        return None;
    }
    let module = match first_of_kind(node, &["module_path"]) {
        Some(path) if has_child_kind(path, "module_path") => return None,
        path => path.map(|path| text(cx, path)),
    };
    Some(Path {
        module,
        value: text(cx, first_of_kind(node, &["value_name"])?),
    })
}

fn module_name<'s>(mut node: Node<'_>, cx: &Cx<'_, 's>) -> Option<&'s str> {
    loop {
        node = match node.kind() {
            "module_path" if !has_child_kind(node, "module_path") => return Some(text(cx, node)),
            "parenthesized_module_expression" => {
                find_named_child(node, |child| child.kind() != "comment")?
            }
            "typed_module_expression" => child_by_field(node, "module")?,
            _ => return None,
        };
    }
}

fn named(node: Node<'_>, cx: &Cx<'_, '_>, kind: &str, name: &str) -> bool {
    first_of_kind(node, &[kind]).is_some_and(|found| text(cx, found) == name)
}

fn unpacks(pattern: Node<'_>, cx: &Cx<'_, '_>, module: &str) -> bool {
    let mut pending = vec![pattern];
    while let Some(node) = pending.pop() {
        if node.kind() != "package_pattern" {
            pending.extend(named_children(node));
        } else if named(node, cx, "module_name", module) {
            return true;
        }
    }
    false
}

fn pattern_binds(pattern: Option<Node<'_>>, cx: &Cx<'_, '_>, path: Path<'_>) -> bool {
    let Some(pattern) = pattern else {
        return false;
    };
    match path.module {
        Some(module) => unpacks(pattern, cx, module),
        None => {
            let mut names = Vec::new();
            pattern_names(cx, pattern, &mut names);
            names.iter().any(|&(name, _)| name == path.value)
        }
    }
}

fn values<'s>(definition: Node<'_>, cx: &Cx<'_, 's>, path: Path<'s>) -> Option<Path<'s>> {
    let Some(binding) = find_named_child(definition, |binding| {
        let pattern = child_by_field(binding, "pattern");
        binding.kind() == "let_binding" && pattern_binds(pattern, cx, path)
    }) else {
        return Some(path);
    };
    let alias = path.module.is_none()
        && child_by_field(binding, "pattern").is_some_and(|name| name.kind() == "value_name")
        && !has_child_kind(binding, "parameter");
    if !alias {
        return None;
    }
    value_path(child_by_field(binding, "body")?, cx)
}

fn modules<'s>(definition: Node<'_>, cx: &Cx<'_, 's>, path: Path<'s>) -> Option<Path<'s>> {
    let module = path.module?;
    let Some(binding) = find_named_child(definition, |binding| {
        binding.kind() == "module_binding" && named(binding, cx, "module_name", module)
    }) else {
        return Some(path);
    };
    if has_child_kind(binding, "module_parameter") {
        return None;
    }
    Some(Path {
        module: Some(module_name(child_by_field(binding, "body")?, cx)?),
        value: path.value,
    })
}

fn opened<'s>(module: Option<Node<'_>>, cx: &Cx<'_, 's>, path: Path<'s>) -> Option<Path<'s>> {
    if path.module.is_some() {
        return Some(path);
    }
    Some(Path {
        module: Some(module_name(module?, cx)?),
        value: path.value,
    })
}

fn sibling<'s>(node: Node<'_>, cx: &Cx<'_, 's>, path: Path<'s>) -> Option<Path<'s>> {
    let shadowed = match (node.kind(), path.module) {
        ("value_definition", _) => return values(node, cx, path),
        ("module_definition", Some(_)) => return modules(node, cx, path),
        ("open_module" | "include_module", None) => {
            return opened(child_by_field(node, "module"), cx, path);
        }
        ("parameter", _) => pattern_binds(child_by_field(node, "pattern"), cx, path),
        ("module_parameter", Some(module)) => named(node, cx, "module_name", module),
        ("value_pattern", None) => text(cx, node) == path.value,
        ("external", None) => named(node, cx, "value_name", path.value),
        _ => false,
    };
    (!shadowed).then_some(path)
}

fn enclosing<'s>(scope: Node<'_>, cx: &Cx<'_, 's>, path: Path<'s>) -> Option<Path<'s>> {
    match scope.kind() {
        "module_type_of" | "attribute_payload" => None,
        "match_case" => {
            (!pattern_binds(child_by_field(scope, "pattern"), cx, path)).then_some(path)
        }
        "value_definition" | "module_definition" if has_child_kind(scope, "rec") => {
            sibling(scope, cx, path).filter(|same| *same == path)
        }
        "local_open_expression" => opened(first_of_kind(scope, &["module_path"]), cx, path),
        _ => Some(path),
    }
}

fn module_value<'s>(cx: &Cx<'_, 's>, mut path: Path<'s>, module: &str) -> Option<&'s str> {
    for level in cx.levels.iter().rev() {
        let Some((&scope, previous)) = level.split_last() else {
            continue;
        };
        path = enclosing(scope, cx, path)?;
        for &node in previous.iter().rev() {
            path = sibling(node, cx, path)?;
        }
    }
    (path.module == Some(module)).then_some(path.value)
}

fn applied<'t>(node: Node<'t>, cx: &Cx<'_, '_>) -> Option<(Node<'t>, Node<'t>)> {
    if node.kind() == "application_expression" {
        let mut cursor = node.walk();
        let argument = node
            .children_by_field_name("argument", &mut cursor)
            .next()?;
        return Some((child_by_field(node, "function")?, argument));
    }
    if node.kind() != "infix_expression" {
        return None;
    }
    let left = child_by_field(node, "left")?;
    let right = child_by_field(node, "right")?;
    match text(cx, child_by_field(node, "operator")?) {
        "|>" => Some((right, left)),
        "@@" => Some((left, right)),
        _ => None,
    }
}

fn concatenates(node: Node<'_>, cx: &Cx<'_, '_>) -> bool {
    child_by_field(node, "operator").is_some_and(|operator| text(cx, operator) == "^")
}

fn static_path(node: Node<'_>, cx: &Cx<'_, '_>) -> bool {
    let Some(node) = expression(node) else {
        return false;
    };
    match node.kind() {
        "string" | "quoted_string" => true,
        "infix_expression" if concatenates(node, cx) => {
            child_by_field(node, "left").is_some_and(|left| static_path(left, cx))
                && child_by_field(node, "right").is_some_and(|right| static_path(right, cx))
        }
        _ => applied(node, cx).is_some_and(|(function, argument)| {
            value_path(function, cx).is_some_and(|adapt| {
                adapt.value == "adapt_filename"
                    && module_value(cx, adapt, "Dynlink") == Some(adapt.value)
            }) && static_path(argument, cx)
        }),
    }
}

fn static_paths(mut paths: Node<'_>, cx: &Cx<'_, '_>) -> bool {
    while let Some(list) = expression(paths) {
        match list.kind() {
            "empty_list" => return true,
            "list_expression" => {
                let mut cursor = list.walk();
                return list
                    .named_children(&mut cursor)
                    .all(|item| item.kind() == "comment" || static_path(item, cx));
            }
            "cons_expression" => {
                let (Some(head), Some(tail)) =
                    (child_by_field(list, "left"), child_by_field(list, "right"))
                else {
                    return false;
                };
                if !static_path(head, cx) {
                    return false;
                }
                paths = tail;
            }
            _ => return false,
        }
    }
    false
}

fn list_paths<'t>(site: Node<'t>, callback: Node<'_>, cx: &Cx<'_, '_>) -> Option<Node<'t>> {
    let mut cursor = site.walk();
    let mut arguments = site.children_by_field_name("argument", &mut cursor);
    if expression(arguments.next()?)?.id() != callback.id() {
        return None;
    }
    let paths = arguments.next()?;
    if paths.kind() == "labeled_argument" || arguments.next().is_some() {
        return None;
    }
    let function = value_path(child_by_field(site, "function")?, cx)?;
    if function.module != Some("List") || !matches!(function.value, "iter" | "map") {
        return None;
    }
    (module_value(cx, function, "List") == Some(function.value)).then_some(paths)
}

fn indirect_load(n: Node<'_>, cx: &Cx<'_, '_>) -> bool {
    let Some(site) = cx
        .ancestors()
        .find(|node| !matches!(node.kind(), "parenthesized_expression" | "typed_expression"))
    else {
        return false;
    };
    match site.kind() {
        "application_expression" => {
            list_paths(site, n, cx).is_some_and(|paths| !static_paths(paths, cx))
        }
        "infix_expression" => applied(site, cx).is_some_and(|(function, argument)| {
            expression(function).is_some_and(|function| function.id() == n.id())
                && !static_path(argument, cx)
        }),
        _ => false,
    }
}

pub(super) fn loader(n: Node<'_>, cx: &Cx<'_, '_>) -> Option<&'static str> {
    let function = match n.kind() {
        "application_expression" => child_by_field(n, "function")?,
        "value_path" => n,
        _ => return None,
    };
    let callee = value_path(function, cx)?;
    if !LOADERS.iter().any(|&(name, _)| name == callee.value) {
        return None;
    }
    let dynamic = if n.kind() == "application_expression" {
        !static_path(child_by_field(n, "argument")?, cx)
    } else {
        indirect_load(n, cx)
    };
    if !dynamic {
        return None;
    }
    let value = module_value(cx, callee, "Dynlink")?;
    LOADERS
        .iter()
        .find_map(|&(name, label)| (name == value).then_some(label))
}
