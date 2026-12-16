//! Module imports, member selections and module re-exports.
//!
//! `Import-Module` and `using module` name a module, a path or a computed
//! value. Only literal names become external roots; inbox modules, paths and
//! computed values never do. A selection lists members or an explicit pattern;
//! an import without one stays a namespace import, never a wildcard.

use std::borrow::Cow;

use sloplint_core::facts::{Barrel, Import, ImportKind, ImportScope};
use tree_sitter::Node;

use crate::hooks::{
    Cx, FileSetKind, child_by_field, code_children, first_of_kind, named_children,
    only_named_child_matching, pos_of, strip_quotes, text,
};

use super::calls::{ps_arg_value, static_word};
use super::funcs::single_named;

/// Modules shipped in `$PSHOME/Modules` by PowerShell 7 or Windows PowerShell 5.1.
const INBOX_MODULES: &[&str] = &[
    "CimCmdlets",
    "ISE",
    "Microsoft.PowerShell.Archive",
    "Microsoft.PowerShell.Core",
    "Microsoft.PowerShell.Diagnostics",
    "Microsoft.PowerShell.Host",
    "Microsoft.PowerShell.LocalAccounts",
    "Microsoft.PowerShell.Management",
    "Microsoft.PowerShell.ODataUtils",
    "Microsoft.PowerShell.PSResourceGet",
    "Microsoft.PowerShell.Security",
    "Microsoft.PowerShell.ThreadJob",
    "Microsoft.PowerShell.Utility",
    "Microsoft.WSMan.Management",
    "PackageManagement",
    "PowerShellGet",
    "PSDesiredStateConfiguration",
    "PSDiagnostics",
    "PSReadLine",
    "PSScheduledJob",
    "PSWorkflow",
    "PSWorkflowUtility",
    "ThreadJob",
];

const MODULE_FILES: &[&str] = &[".psm1", ".psd1", ".ps1", ".dll", ".cdxml"];

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Param {
    Source,
    Selector,
    Value,
    Switch,
}

const COMMON_PARAMETERS: &[(&str, Param)] = &[
    ("-Verbose", Param::Switch),
    ("-vb", Param::Switch),
    ("-Debug", Param::Switch),
    ("-db", Param::Switch),
    ("-ErrorAction", Param::Value),
    ("-ea", Param::Value),
    ("-WarningAction", Param::Value),
    ("-wa", Param::Value),
    ("-InformationAction", Param::Value),
    ("-infa", Param::Value),
    ("-ProgressAction", Param::Value),
    ("-proga", Param::Value),
    ("-ErrorVariable", Param::Value),
    ("-ev", Param::Value),
    ("-WarningVariable", Param::Value),
    ("-wv", Param::Value),
    ("-InformationVariable", Param::Value),
    ("-iv", Param::Value),
    ("-OutVariable", Param::Value),
    ("-ov", Param::Value),
    ("-OutBuffer", Param::Value),
    ("-ob", Param::Value),
    ("-PipelineVariable", Param::Value),
    ("-pv", Param::Value),
];

const IMPORT_PARAMETERS: &[(&str, Param)] = &[
    ("-Name", Param::Source),
    ("-Function", Param::Selector),
    ("-Cmdlet", Param::Selector),
    ("-Variable", Param::Selector),
    ("-Alias", Param::Selector),
    ("-FullyQualifiedName", Param::Value),
    ("-Assembly", Param::Value),
    ("-ModuleInfo", Param::Value),
    ("-PSSession", Param::Value),
    ("-CimSession", Param::Value),
    ("-CimResourceUri", Param::Value),
    ("-CimNamespace", Param::Value),
    ("-Prefix", Param::Value),
    ("-MinimumVersion", Param::Value),
    ("-MaximumVersion", Param::Value),
    ("-RequiredVersion", Param::Value),
    ("-Version", Param::Value),
    ("-ArgumentList", Param::Value),
    ("-Args", Param::Value),
    ("-Scope", Param::Value),
    ("-Global", Param::Switch),
    ("-Force", Param::Switch),
    ("-SkipEditionCheck", Param::Switch),
    ("-PassThru", Param::Switch),
    ("-AsCustomObject", Param::Switch),
    ("-DisableNameChecking", Param::Switch),
    ("-NoClobber", Param::Switch),
    ("-UseWindowsPowerShell", Param::Switch),
    ("-UseWinPS", Param::Switch),
];

enum Source<'s> {
    Name(&'s str),
    Path(&'s str),
    ScriptRelative { raw: &'s str, rel: &'s str },
}

struct ModuleImport<'s> {
    sources: Vec<Source<'s>>,
    names: Vec<&'s str>,
}

pub(super) fn ends_with_ignore_case(text: &str, suffix: &str) -> bool {
    text.len()
        .checked_sub(suffix.len())
        .and_then(|start| text.get(start..))
        .is_some_and(|tail| tail.eq_ignore_ascii_case(suffix))
}

pub(super) fn is_pattern(word: &str) -> bool {
    word.contains(['*', '?', '['])
}

pub(super) fn invokes(command: &str, cmdlet: &str) -> bool {
    match command.rsplit_once('\\') {
        Some((module, name)) => {
            module.eq_ignore_ascii_case("Microsoft.PowerShell.Core")
                && name.eq_ignore_ascii_case(cmdlet)
        }
        None => command.eq_ignore_ascii_case(cmdlet),
    }
}

pub(super) fn command_name<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> Option<&'s str> {
    if n.kind() != "command" {
        return None;
    }
    let name = child_by_field(n, "command_name")?;
    (name.kind() == "command_name").then(|| text(cx, name))
}

pub(super) fn arguments(command: Node<'_>) -> Vec<Node<'_>> {
    let Some(list) = child_by_field(command, "command_elements") else {
        return Vec::new();
    };
    named_children(list)
        .into_iter()
        .filter(|n| !matches!(n.kind(), "comment" | "command_argument_sep" | "redirection"))
        .collect()
}

/// An exact name or alias wins; otherwise every parameter the prefix
/// abbreviates must bind the same way, or the command is not understood.
fn parameter(spelled: &str, table: &[(&str, Param)]) -> Option<Param> {
    let known = table.iter().chain(COMMON_PARAMETERS);
    if let Some(&(_, param)) = known
        .clone()
        .find(|(name, _)| name.eq_ignore_ascii_case(spelled))
    {
        return Some(param);
    }
    let mut found = None;
    for &(name, param) in known {
        let abbreviates = name
            .get(..spelled.len())
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case(spelled));
        if abbreviates && found.replace(param).is_some_and(|seen| seen != param) {
            return None;
        }
    }
    found
}

/// Selector and source values in order; `None` keys a positional argument.
pub(super) fn bind<'a>(
    cx: &Cx<'_, '_>,
    command: Node<'a>,
    table: &[(&str, Param)],
) -> Option<Vec<(Option<Param>, Node<'a>)>> {
    let mut bound = Vec::new();
    let mut args = arguments(command).into_iter();
    while let Some(arg) = args.next() {
        if arg.kind() != "command_parameter" {
            bound.push((None, arg));
            continue;
        }
        let attached = cx.src.as_bytes().get(arg.end_byte()) == Some(&b':');
        let param = parameter(text(cx, arg), table)?;
        if param == Param::Switch && !attached {
            continue;
        }
        let value = args.next()?;
        if matches!(param, Param::Source | Param::Selector) {
            bound.push((Some(param), value));
        }
    }
    Some(bound)
}

pub(super) fn elements(n: Node<'_>) -> Vec<Node<'_>> {
    let mut pending = vec![n];
    let mut out = Vec::new();
    while let Some(item) = pending.pop() {
        let value = ps_arg_value(item);
        if matches!(
            value.kind(),
            "array_literal_expression" | "array_expression" | "statement_list"
        ) {
            pending.extend(code_children(value).into_iter().rev());
        } else {
            out.push(value);
        }
    }
    out
}

pub(super) fn static_words<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> impl Iterator<Item = &'s str> {
    elements(n)
        .into_iter()
        .filter_map(move |element| static_word(cx, element))
}

fn strip_ignore_case<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    let head = text.get(..prefix.len())?;
    head.eq_ignore_ascii_case(prefix)
        .then(|| &text[prefix.len()..])
}

fn script_relative<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> Option<Source<'s>> {
    let value = ps_arg_value(n);
    let raw = match value.kind() {
        "generic_token" => text(cx, value),
        "string_literal" => text(cx, value).strip_circumfix('"', '"')?,
        _ => return None,
    };
    let rest = strip_ignore_case(raw, "$PSScriptRoot")
        .or_else(|| strip_ignore_case(raw, "${PSScriptRoot}"))?;
    let rel = rest.strip_prefix(['/', '\\'])?;
    (!rel.is_empty() && !rel.contains(['$', '`', '"', '\'']))
        .then_some(Source::ScriptRelative { raw, rel })
}

fn source<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> Option<Source<'s>> {
    if n.kind() == "string_literal"
        && let Some(literal) = text(cx, n).strip_circumfix('\'', '\'')
        && literal.contains('$')
        && literal.contains(['/', '\\'])
        && !is_pattern(literal)
    {
        return Some(Source::Path(literal));
    }
    let Some(word) = static_word(cx, n) else {
        return script_relative(cx, n);
    };
    if is_pattern(word) {
        return None;
    }
    let path = word.contains(['/', '\\', ':'])
        || word.starts_with(['.', '~'])
        || MODULE_FILES
            .iter()
            .any(|ext| ends_with_ignore_case(word, ext));
    Some(if path {
        Source::Path(word)
    } else {
        Source::Name(word)
    })
}

fn using_target<'a>(cx: &Cx<'_, '_>, directive: Node<'a>) -> Option<Node<'a>> {
    let spec = child_by_field(directive, "module")?;
    if spec.kind() != "hash_literal_expression" {
        return Some(spec);
    }
    let body = first_of_kind(spec, &["hash_literal_body"])?;
    let entry = only_named_child_matching(body, |node| {
        first_of_kind(node, &["key_expression"])
            .is_some_and(|key| strip_quotes(text(cx, key)).eq_ignore_ascii_case("ModuleName"))
    })?;
    let value = first_of_kind(entry, &["pipeline"])?;
    let literal = ps_arg_value(value);
    (literal.kind() == "string_literal").then_some(literal)
}

fn module_import<'s>(cx: &Cx<'_, 's>, n: Node<'_>) -> Option<ModuleImport<'s>> {
    if n.kind() == "using_statement" {
        let spec = using_target(cx, n)?;
        return Some(ModuleImport {
            sources: vec![source(cx, spec)?],
            names: Vec::new(),
        });
    }
    let command = command_name(cx, n)?;
    if !invokes(command, "Import-Module") && !command.eq_ignore_ascii_case("ipmo") {
        return None;
    }
    let bound = bind(cx, n, IMPORT_PARAMETERS)?;
    let mut given = bound
        .iter()
        .filter(|(param, _)| matches!(param, None | Some(Param::Source)));
    let (_, spec) = given.next()?;
    if given.next().is_some() {
        return None;
    }
    let sources: Vec<Source<'s>> = elements(*spec)
        .into_iter()
        .filter_map(|element| source(cx, element))
        .collect();
    if sources.is_empty() {
        return None;
    }
    let names = bound
        .iter()
        .filter(|(param, _)| *param == Some(Param::Selector))
        .flat_map(|&(_, value)| static_words(cx, value))
        .collect();
    Some(ModuleImport { sources, names })
}

fn module_names<'s>(cx: &Cx<'_, 's>) -> Vec<&'s str> {
    let mut names = Vec::new();
    let mut stack = Vec::from_iter(cx.root());
    while let Some(node) = stack.pop() {
        if let Some(found) = module_import(cx, node) {
            names.extend(found.sources.iter().filter_map(|source| match *source {
                Source::Name(name) => Some(name),
                _ => None,
            }));
        }
        stack.extend(named_children(node).into_iter().rev());
    }
    names
}

/// Module names compare without case, so every spelling maps to the file's first one.
fn external_root<'s>(cx: &Cx<'_, 's>, name: &'s str) -> Option<&'s str> {
    if INBOX_MODULES
        .iter()
        .any(|inbox| inbox.eq_ignore_ascii_case(name))
    {
        return None;
    }
    let spellings = cx.file_names(FileSetKind::Module, || module_names(cx));
    Some(
        spellings
            .iter()
            .copied()
            .find(|seen| seen.eq_ignore_ascii_case(name))
            .unwrap_or(name),
    )
}

fn import_scope(cx: &Cx<'_, '_>) -> ImportScope {
    let deferred = cx.ancestors().any(|node| {
        matches!(
            node.kind(),
            "function_statement" | "class_method_definition" | "script_block_expression"
        )
    });
    if deferred {
        ImportScope::FunctionLocal
    } else {
        ImportScope::Module
    }
}

pub(super) fn push_imports<'s>(cx: &Cx<'_, 's>, n: Node<'_>, out: &mut Vec<Import<'s>>) {
    let Some(found) = module_import(cx, n) else {
        return;
    };
    let pos = pos_of(n);
    let scope = import_scope(cx);
    let file = cx.path.rsplit('/').next().unwrap_or(cx.path);
    let in_test = ends_with_ignore_case(file, ".Tests.ps1");
    for source in &found.sources {
        let (module, external) = match *source {
            Source::Name(name) => (name, external_root(cx, name)),
            Source::Path(path) => (path, None),
            Source::ScriptRelative { raw, .. } => (raw, None),
        };
        let fact = |name, kind| Import {
            pos,
            module: Cow::Borrowed(module),
            name,
            alias: None,
            kind,
            scope,
            in_test,
            is_reexport: false,
            external_root: external,
        };
        if found.names.is_empty() {
            out.push(fact(module, ImportKind::Namespace));
        }
        for &name in &found.names {
            let kind = if is_pattern(name) {
                ImportKind::Wildcard
            } else {
                ImportKind::Named
            };
            out.push(fact(name, kind));
        }
    }
}

fn join(dir: &str, rel: &str) -> Option<String> {
    let mut parts: Vec<&str> = dir.split('/').filter(|part| !part.is_empty()).collect();
    for segment in rel.split(['/', '\\']) {
        match segment {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            _ => parts.push(segment),
        }
    }
    Some(parts.join("/"))
}

fn module_file(dir: &str, source: &Source<'_>) -> Vec<String> {
    let Source::ScriptRelative { rel, .. } = *source else {
        return Vec::new();
    };
    if rel.contains(':') || !ends_with_ignore_case(rel, ".psm1") {
        return Vec::new();
    }
    join(dir, rel).into_iter().collect()
}

pub(super) fn sole_command(statement: Node<'_>) -> Option<Node<'_>> {
    let mut node = statement;
    while matches!(node.kind(), "pipeline" | "pipeline_chain") {
        node = single_named(node)?;
    }
    (node.kind() == "command").then_some(node)
}

/// A script module made only of module imports and `Export-ModuleMember`
/// re-exports a member it selected by name from an imported module.
pub(super) fn barrel(cx: &Cx<'_, '_>, root: Node<'_>) -> Option<Barrel> {
    if !ends_with_ignore_case(cx.path, ".psm1") {
        return None;
    }
    let list = named_children(root)
        .into_iter()
        .find(|child| child.kind() == "statement_list")?;
    let dir = cx.path.rsplit_once('/').map_or("", |(dir, _)| dir);
    let mut imported: Vec<(&str, Vec<String>)> = Vec::new();
    let mut exported = Vec::new();
    for statement in code_children(list) {
        let command = sole_command(statement)?;
        let Some(found) = module_import(cx, command) else {
            exported.extend(super::exports::exported_names(cx, command)?);
            continue;
        };
        for source in &found.sources {
            let file = module_file(dir, source);
            for &name in found.names.iter().filter(|name| !is_pattern(name)) {
                imported.push((name, file.clone()));
            }
        }
    }
    let mut targets: Vec<Vec<String>> = Vec::new();
    for name in exported {
        let Some((_, file)) = imported
            .iter()
            .rev()
            .find(|(seen, _)| seen.eq_ignore_ascii_case(name))
        else {
            continue;
        };
        if !targets.contains(file) {
            targets.push(file.clone());
        }
    }
    (!targets.is_empty()).then_some(Barrel { targets })
}
