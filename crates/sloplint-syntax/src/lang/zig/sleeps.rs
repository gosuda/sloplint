//! `std.Io.sleep` on `std.testing.io`, resolved through `const` aliases.
//! Zig forbids shadowing, so the first `const` with a name is its binding.

use sloplint_core::facts::Pos;
use tree_sitter::Node;

use crate::hooks::{
    Cx, FileSetKind, child_by_field, find_named_child, first_named_child_matching, has_child_kind,
    only_named_child_matching, pos_of, rfind_named_child, text,
};

use super::calls::decl_value;
use super::imports::literal_import;
use super::items::init_pair;
use super::zig_executable;

const MAX_ALIASES: usize = 8;

fn const_name(node: Node<'_>) -> Option<Node<'_>> {
    if node.kind() != "variable_declaration" || !has_child_kind(node, "const") {
        return None;
    }
    first_named_child_matching(node, &["identifier"])
}

fn file_constants<'s>(cx: &Cx<'_, 's>, root: Node<'_>) -> Vec<&'s str> {
    let mut cursor = root.walk();
    let mut names: Vec<&'s str> = root
        .named_children(&mut cursor)
        .filter_map(const_name)
        .map(|name| text(cx, name))
        .collect();
    names.sort();
    names
}

fn binding<'t>(cx: &Cx<'t, '_>, name: &str) -> Option<Node<'t>> {
    let root = cx.root()?;
    let constants = cx.file_names(FileSetKind::SleepModules, || file_constants(cx, root));
    let first = constants.partition_point(|constant| *constant < name);
    let container = constants
        .get(first)
        .filter(|constant| **constant == name)
        .and_then(|constant| cx.src.substr_range(constant))
        .and_then(|span| {
            let mut cursor = root.walk();
            cursor.goto_first_child_for_byte(span.start)?;
            Some(cursor.node())
        });
    let scopes_below_file = cx.levels.get(2..).unwrap_or_default();
    let local = || {
        scopes_below_file
            .iter()
            .filter_map(|level| level.split_last().map(|(_, earlier)| earlier))
            .flatten()
            .copied()
            .find(|node| const_name(*node).is_some_and(|id| text(cx, id) == name))
    };
    decl_value(container.or_else(local)?)
}

fn resolved<'t>(cx: &Cx<'t, '_>, mut n: Node<'t>, aliases: &mut usize) -> Node<'t> {
    loop {
        let next = match n.kind() {
            "parenthesized_expression" => find_named_child(n, zig_executable),
            "identifier" if *aliases < MAX_ALIASES => {
                *aliases += 1;
                binding(cx, text(cx, n))
            }
            _ => None,
        };
        let Some(inner) = next else { return n };
        n = inner;
    }
}

fn field<'n, 's>(cx: &Cx<'_, 's>, n: Node<'n>) -> Option<(Option<Node<'n>>, &'s str)> {
    if n.kind() != "field_expression" {
        return None;
    }
    let member = child_by_field(n, "member")?;
    Some((child_by_field(n, "object"), text(cx, member)))
}

fn std_path<'t>(cx: &Cx<'t, '_>, mut n: Node<'t>, mut path: &[&str]) -> bool {
    let mut aliases = 0;
    loop {
        n = resolved(cx, n, &mut aliases);
        match n.kind() {
            "field_expression" => {
                let (Some((Some(object), member)), Some((last, prefix))) =
                    (field(cx, n), path.split_last())
                else {
                    return false;
                };
                if member != *last {
                    return false;
                }
                n = object;
                path = prefix;
            }
            "builtin_function" => {
                return path.is_empty() && matches!(literal_import(cx, n), Some(("std", _)));
            }
            _ => return false,
        }
    }
}

fn nonpositive<'t>(cx: &Cx<'t, '_>, value: Node<'t>) -> bool {
    let mut aliases = 0;
    let value = resolved(cx, value, &mut aliases);
    if value.kind() == "unary_expression" && has_child_kind(value, "-") {
        let operand = child_by_field(value, "argument");
        return operand.is_some_and(|n| resolved(cx, n, &mut aliases).kind() == "integer");
    }
    if value.kind() != "integer" {
        return false;
    }
    let raw = text(cx, value);
    let digits = match raw.as_bytes() {
        [b'0', b'x' | b'o' | b'b', ..] => &raw[2..],
        _ => raw,
    };
    digits.bytes().all(|byte| matches!(byte, b'0' | b'_'))
}

fn nanoseconds(list: Node<'_>) -> Option<(Node<'_>, Node<'_>)> {
    let item = only_named_child_matching(list, zig_executable)?;
    if item.kind() != "field_initializer" {
        return init_pair(item);
    }
    let name = first_named_child_matching(item, &["identifier"])?;
    Some((name, rfind_named_child(item, zig_executable)?))
}

fn no_delay<'t>(cx: &Cx<'t, '_>, duration: Node<'t>) -> bool {
    let mut aliases = 0;
    let duration = resolved(cx, duration, &mut aliases);
    if let Some(list) = first_named_child_matching(duration, &["initializer_list"]) {
        return nanoseconds(list).is_some_and(|(name, value)| {
            text(cx, name) == "nanoseconds" && nonpositive(cx, value)
        });
    }
    let function = child_by_field(duration, "function");
    let Some((owner, name)) = field(cx, function.unwrap_or(duration)) else {
        return false;
    };
    if owner.is_some_and(|ty| !std_path(cx, ty, &["Io", "Duration"])) {
        return false;
    }
    let Some(arguments) = child_by_field(duration, "arguments") else {
        return function.is_none() && name == "zero";
    };
    matches!(
        name,
        "fromSeconds" | "fromMilliseconds" | "fromMicroseconds" | "fromNanoseconds"
    ) && only_named_child_matching(arguments, zig_executable)
        .is_some_and(|value| nonpositive(cx, value))
}

pub(super) fn blocking_sleep(n: Node<'_>, cx: &Cx<'_, '_>) -> Option<Pos> {
    let function = child_by_field(n, "function")?;
    let (Some(receiver), "sleep") = field(cx, function)? else {
        return None;
    };
    let arguments = child_by_field(n, "arguments")?;
    let mut cursor = arguments.walk();
    let mut args = arguments
        .named_children(&mut cursor)
        .filter(|arg| zig_executable(*arg));
    let io = if std_path(cx, receiver, &["Io"]) {
        args.next()?
    } else {
        receiver
    };
    let (duration, clock) = (args.next()?, args.next()?);
    let mut aliases = 0;
    let clock = resolved(cx, clock, &mut aliases);
    let (clock_type, "awake" | "real" | "boot") = field(cx, clock)? else {
        return None;
    };
    if args.next().is_some()
        || !std_path(cx, io, &["testing", "io"])
        || clock_type.is_some_and(|ty| !std_path(cx, ty, &["Io", "Clock"]))
        || no_delay(cx, duration)
    {
        return None;
    }
    Some(pos_of(n))
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::{RecvTimeoutError, channel};
    use std::thread;
    use std::time::Duration;

    use sloplint_core::lang::Lang;
    use sloplint_core::role::CodeRole;

    use crate::{CustomRules, FileInput, Parsers, analyze};

    const CAP: Duration = Duration::from_secs(10);

    /// `constants` file constants, then the aliases, then one test whose
    /// `sites` sleeps reach them through a local alias.
    fn late_aliases(constants: usize, sites: usize) -> String {
        let mut source = String::new();
        for index in 0..constants {
            source.push_str(&format!("const sample{index} = {index};\n"));
        }
        source.push_str("const std = @import(\"std\");\n");
        source.push_str("const wait = std.Io.Duration.fromNanoseconds(5);\n");
        source.push_str("const clock = std.Io.Clock.awake;\n");
        source.push_str("test \"retry\" {\n    const pause = wait;\n");
        for _ in 0..sites {
            source.push_str("    try std.testing.io.sleep(pause, clock);\n");
        }
        source.push_str("}\n");
        source
    }

    #[test]
    fn sleep_aliases_stay_linear_in_file_constants() {
        let (constants, sites) = (1000, 1000);
        let source = late_aliases(constants, sites);
        let (sender, receiver) = channel();
        thread::Builder::new()
            .stack_size(2 * 1024 * 1024)
            .spawn(move || {
                let rules = CustomRules::compile(&[]).expect("empty custom rules compile");
                let input = FileInput {
                    lang: Lang::Zig,
                    path: "tests/retry.zig",
                    source: &source,
                    role: CodeRole::Test,
                };
                let analysis = analyze(&mut Parsers::new(), &input, &rules);
                assert!(analysis.parse_error.is_none(), "the input parses cleanly");
                let _ = sender.send(analysis.facts.blocking_sleeps.len());
            })
            .expect("spawn analysis thread");
        let found = match receiver.recv_timeout(CAP) {
            Ok(found) => found,
            Err(RecvTimeoutError::Timeout) => {
                panic!("{constants} constants and {sites} sleeps did not finish within {CAP:?}")
            }
            Err(RecvTimeoutError::Disconnected) => panic!("analysis thread failed"),
        };
        assert_eq!(found, sites, "every aliased sleep is a positive wait");
    }
}
