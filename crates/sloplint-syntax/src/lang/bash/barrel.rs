use sloplint_core::facts::Barrel;
use tree_sitter::Node;

use crate::hooks::{Cx, child_by_field, named_children, text};

use super::is_bash_ident;

/// A script made only of comments, at most one script-directory assignment,
/// and `source`/`.` commands whose single argument is anchored at that
/// directory re-exports the sourced files. The anchor is proven only for
/// `$(dirname -- "${BASH_SOURCE[0]}")`, inline or assigned once before use;
/// `./` spellings are cwd-relative at runtime and never resolve here. The
/// first sourced file can change the directory or anchor, so only the first target is certain. The
/// variable name must contain `dir`, and source arguments must be
/// double-quoted so the literal suffix cannot split, glob, or expand.
pub(super) fn barrel(cx: &Cx<'_, '_>, root: Node<'_>) -> Option<Barrel> {
    let dir = cx.path.rsplit_once('/').map_or("", |(dir, _)| dir);
    let mut target = None;
    let mut anchor = None;
    for statement in named_children(root) {
        match statement.kind() {
            "comment" | "hash_bang_line" => {}
            "variable_assignment" if anchor.is_none() => {
                anchor = Some(anchor_assignment(cx, statement)?);
            }
            "command" => {
                let (variable, suffix) = source_target(cx, statement)?;
                if variable.is_some() && variable != anchor {
                    return None;
                }
                if target.is_none() {
                    target = Some(resolve_suffix(dir, suffix)?);
                }
            }
            _ => return None,
        }
    }
    target.map(|path| Barrel {
        targets: vec![vec![path]],
    })
}

fn anchor_assignment<'s>(cx: &Cx<'_, 's>, node: Node<'_>) -> Option<&'s str> {
    let name_node = child_by_field(node, "name")?;
    if name_node.kind() != "variable_name" {
        return None;
    }
    let name = text(cx, name_node);
    if !is_bash_ident(name)
        || !name
            .as_bytes()
            .windows(3)
            .any(|window| window.eq_ignore_ascii_case(b"dir"))
    {
        return None;
    }
    if node.child_count() < 3 || text(cx, node.child(1)?) != "=" {
        return None;
    }
    let value =
        child_by_field(node, "value").or_else(|| named_children(node).into_iter().nth(1))?;
    let anchored = match value.kind() {
        "command_substitution" => is_anchored_dir(cx, value),
        "string" => {
            let children = named_children(value);
            let [only] = children.as_slice() else {
                return None;
            };
            only.kind() == "command_substitution" && is_anchored_dir(cx, *only)
        }
        _ => false,
    };
    anchored.then_some(name)
}

fn command_name<'s>(cx: &Cx<'_, 's>, command: Node<'_>) -> Option<&'s str> {
    child_by_field(command, "name").map(|name| text(cx, name))
}

fn is_anchored_dir(cx: &Cx<'_, '_>, substitution: Node<'_>) -> bool {
    if substitution.kind() != "command_substitution" {
        return false;
    }
    let children = named_children(substitution);
    let [command] = children.as_slice() else {
        return false;
    };
    if command.kind() != "command"
        || command_name(cx, *command) != Some("dirname")
        || child_by_field(*command, "redirect").is_some()
        || named_children(*command)
            .iter()
            .any(|child| child.kind() == "variable_assignment")
    {
        return false;
    }
    let mut cursor = command.walk();
    let args: Vec<Node<'_>> = command
        .children_by_field_name("argument", &mut cursor)
        .collect();
    let anchored_arg = |arg: Node<'_>| {
        if arg.kind() != "string" {
            return false;
        }
        let children = named_children(arg);
        let [only] = children.as_slice() else {
            return false;
        };
        is_bash_source_zero(cx, *only)
    };
    match args.as_slice() {
        [only] => anchored_arg(*only),
        [flag, only] => flag.kind() == "word" && text(cx, *flag) == "--" && anchored_arg(*only),
        _ => false,
    }
}

fn is_bash_source_zero(cx: &Cx<'_, '_>, node: Node<'_>) -> bool {
    if node.kind() != "expansion" || node.child_count() != 3 {
        return false;
    }
    let children = named_children(node);
    let [subscript] = children.as_slice() else {
        return false;
    };
    subscript.kind() == "subscript"
        && child_by_field(*subscript, "name").is_some_and(|name| text(cx, name) == "BASH_SOURCE")
        && child_by_field(*subscript, "index").is_some_and(|index| text(cx, index) == "0")
}

fn expansion_var<'s>(cx: &Cx<'_, 's>, node: Node<'_>) -> Option<&'s str> {
    let well_formed = match node.kind() {
        "simple_expansion" => true,
        "expansion" => node.child_count() == 3,
        _ => false,
    };
    if !well_formed {
        return None;
    }
    let children = named_children(node);
    let [name] = children.as_slice() else {
        return None;
    };
    (name.kind() == "variable_name").then(|| text(cx, *name))
}

fn literal_suffix<'s>(cx: &Cx<'_, 's>, node: Node<'_>) -> Option<&'s str> {
    if node.kind() != "string_content" {
        return None;
    }
    let suffix = text(cx, node);
    (!suffix.starts_with("//")
        && suffix.len() > 1
        && !suffix.ends_with('/')
        && !suffix.contains(['\\', '$', '`', '"', '!', '\n', '\r']))
    .then_some(suffix)
}

fn resolve_suffix(dir: &str, suffix: &str) -> Option<String> {
    let relative = suffix.strip_prefix('/')?;
    if relative.is_empty() || relative.starts_with('/') {
        return None;
    }
    let segments: Vec<&str> = relative.split('/').collect();
    if segments.iter().any(|segment| segment.is_empty())
        || matches!(segments.last().copied(), Some("." | ".."))
    {
        return None;
    }
    let mut parts: Vec<&str> = dir
        .split_terminator('/')
        .filter(|part| !part.is_empty() && *part != ".")
        .collect();
    for segment in segments {
        match segment {
            "." => {}
            ".." => {
                parts.pop()?;
            }
            _ => parts.push(segment),
        }
    }
    (!parts.is_empty()).then(|| parts.join("/"))
}

fn source_target<'s>(cx: &Cx<'_, 's>, command: Node<'_>) -> Option<(Option<&'s str>, &'s str)> {
    if child_by_field(command, "redirect").is_some()
        || named_children(command)
            .iter()
            .any(|child| child.kind() == "variable_assignment")
    {
        return None;
    }
    if !matches!(command_name(cx, command), Some("." | "source")) {
        return None;
    }
    let mut cursor = command.walk();
    let args: Vec<Node<'_>> = command
        .children_by_field_name("argument", &mut cursor)
        .collect();
    let [arg] = args.as_slice() else {
        return None;
    };
    if arg.kind() != "string" {
        return None;
    }
    let operands = named_children(*arg);
    let [head, suffix_node] = operands.as_slice() else {
        return None;
    };
    let suffix = literal_suffix(cx, *suffix_node)?;
    let variable = if head.kind() == "command_substitution" {
        is_anchored_dir(cx, *head).then_some(None)?
    } else {
        Some(expansion_var(cx, *head)?)
    };
    Some((variable, suffix))
}
