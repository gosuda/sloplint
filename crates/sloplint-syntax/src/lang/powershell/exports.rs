use tree_sitter::Node;

use crate::hooks::{Cx, code_children, first_of_kind, named_children, text};

use super::calls::static_word;
use super::funcs::{ps_var_name, single_named};
use super::imports::{
    Param, arguments, bind, command_name, elements, invokes, is_pattern, sole_command, static_words,
};

const EXPORT_PARAMETERS: &[(&str, Param)] = &[
    ("-Function", Param::Selector),
    ("-Cmdlet", Param::Selector),
    ("-Variable", Param::Selector),
    ("-Alias", Param::Selector),
];

const EXPORT_FUNCTION_PARAMETERS: &[(&str, Param)] = &[
    ("-Function", Param::Source),
    ("-Cmdlet", Param::Selector),
    ("-Variable", Param::Selector),
    ("-Alias", Param::Selector),
];

pub(super) fn exported_names<'s>(cx: &Cx<'_, 's>, command: Node<'_>) -> Option<Vec<&'s str>> {
    if !invokes(command_name(cx, command)?, "Export-ModuleMember") {
        return None;
    }
    let bound = bind(cx, command, EXPORT_PARAMETERS)?;
    Some(
        bound
            .iter()
            .flat_map(|&(_, value)| static_words(cx, value))
            .filter(|name| !is_pattern(name))
            .collect(),
    )
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum PsModuleExports<'s> {
    Implicit,
    Listed(Vec<&'s str>),
    Unknown,
}

pub(super) fn module_exports<'s>(cx: &Cx<'_, 's>) -> PsModuleExports<'s> {
    let Some(root) = cx.root() else {
        return PsModuleExports::Unknown;
    };
    let Some(list) = named_children(root)
        .into_iter()
        .find(|child| child.kind() == "statement_list")
    else {
        return PsModuleExports::Unknown;
    };
    let mut seen_export = false;
    let mut names = Vec::new();
    let mut defined: Vec<&'s str> = Vec::new();
    for statement in code_children(list) {
        if statement.kind() != "function_statement" {
            continue;
        }
        if let Some(name_node) = first_of_kind(statement, &["function_name"]) {
            let raw = text(cx, name_node);
            defined.push(raw);
            let bare = ps_var_name(raw.trim_matches(['\'', '"']));
            if bare != raw {
                defined.push(bare);
            }
        }
    }
    for statement in code_children(list) {
        let mut unwrapped = statement;
        while matches!(unwrapped.kind(), "pipeline" | "pipeline_chain") {
            let Some(inner) = single_named(unwrapped) else {
                break;
            };
            unwrapped = inner;
        }
        if matches!(
            unwrapped.kind(),
            "function_statement"
                | "class_statement"
                | "enum_statement"
                | "using_statement"
                | "assignment_expression"
                | "variable"
                | "data_statement"
        ) {
            continue;
        }
        let Some(command) = sole_command(statement) else {
            return PsModuleExports::Unknown;
        };
        let Some(invoked) = command_name(cx, command) else {
            return PsModuleExports::Unknown;
        };
        if !invokes(invoked, "Export-ModuleMember") {
            let bare = ps_var_name(
                invoked
                    .rsplit('\\')
                    .next()
                    .unwrap_or(invoked)
                    .trim_matches(['\'', '"']),
            );
            if defined.iter().any(|name| name.eq_ignore_ascii_case(bare)) {
                return PsModuleExports::Unknown;
            }
            if ["Set-Alias", "sal", "New-Alias", "nal"]
                .iter()
                .any(|alias| bare.eq_ignore_ascii_case(alias))
            {
                for arg in arguments(command) {
                    if arg.kind() == "command_parameter" {
                        continue;
                    }
                    for element in elements(arg) {
                        let Some(word) = static_word(cx, element) else {
                            return PsModuleExports::Unknown;
                        };
                        if invokes(word, "Export-ModuleMember")
                            || defined.iter().any(|name| name.eq_ignore_ascii_case(word))
                        {
                            return PsModuleExports::Unknown;
                        }
                    }
                }
            }
            if ["Invoke-Expression", "iex", "Invoke-Command", "icm"]
                .iter()
                .any(|alias| bare.eq_ignore_ascii_case(alias))
                && text(cx, command)
                    .as_bytes()
                    .windows(b"Export-ModuleMember".len())
                    .any(|window| window.eq_ignore_ascii_case(b"Export-ModuleMember"))
            {
                return PsModuleExports::Unknown;
            }
            continue;
        }
        seen_export = true;
        let Some(bound) = bind(cx, command, EXPORT_FUNCTION_PARAMETERS) else {
            return PsModuleExports::Unknown;
        };
        for (param, value) in bound {
            if param == Some(Param::Selector) {
                continue;
            }
            for element in elements(value) {
                let Some(word) = static_word(cx, element) else {
                    return PsModuleExports::Unknown;
                };
                if is_pattern(word) {
                    return PsModuleExports::Unknown;
                }
                names.push(word);
            }
        }
    }
    if seen_export {
        PsModuleExports::Listed(names)
    } else {
        PsModuleExports::Implicit
    }
}
