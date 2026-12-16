use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};

use crate::config::Strictness;
use crate::facts::{
    AmbientKind, ArgShape, Call, CallKind, FileFacts, Function, FunctionBinding, FunctionSymbols,
    Pos,
};
use crate::finding::{Confidence, Finding, Level, Severity};
use crate::lang::{Lang, NimIdent};
use crate::role::{RolePolicy, Shift};
use crate::rules::EmptyOptions;
use crate::rules::{Build, Family, FileRule, Preset, RuleInfo, Settings, parse_options};

const RECEIVER_ROOTS: [&str; 7] = ["self", "this", "cls", "super", "base", "parent", "static"];

pub(crate) const INFO: RuleInfo = RuleInfo {
    id: "slop/passthrough-wrapper",
    family: Family::Slop,
    summary: "functions whose body only forwards its parameters to another call",
    why: "A wrapper that only forwards adds a hop and hides nothing.",
    confidence: Confidence::Low,
    roles: RolePolicy {
        entry: Shift::Keep,
        test: Shift::Off,
        support: Shift::Keep,
        bench: Shift::Off,
        example: Shift::Lower1,
    },
    preset,
    build: Build::File(build),
};

fn preset(strictness: Strictness) -> Preset {
    let level = match strictness {
        Strictness::Minimal | Strictness::Basic | Strictness::Standard => Level::Off,
        Strictness::Strict => Level::At(Severity::Info),
    };
    Preset {
        level,
        options: toml::Table::new(),
    }
}
fn build(options: toml::Table, _settings: &Settings) -> Result<Box<dyn FileRule>, String> {
    parse_options::<EmptyOptions>(options)?;
    Ok(Box::new(PassthroughWrapper))
}

struct PassthroughWrapper;

impl FileRule for PassthroughWrapper {
    fn check(&self, facts: &FileFacts<'_>, out: &mut Vec<Finding>) {
        if matches!(facts.lang, Lang::Alloy) {
            return;
        }
        if facts.lang == Lang::Logos {
            return;
        }
        let index = forward_index(facts);
        for function in &facts.functions {
            let Some(callee) = forwarded_callee(facts, &index, function) else {
                continue;
            };
            out.push(Finding::at(
                facts,
                function.pos,
                INFO.id,
                Severity::Minor,
                format!(
                    "`{}` only forwards its parameters to `{callee}`",
                    function.name
                ),
                format!(
                    "call `{callee}` directly at the call sites of `{}` and delete `{}`",
                    function.name, function.name
                ),
            ));
        }
    }
}

#[derive(Clone, Copy, Eq, Hash, PartialEq)]
enum NameKey<'a> {
    Raw(&'a str),
    Nim(NimIdent<'a>),
}

fn name_key(lang: Lang, name: &str) -> NameKey<'_> {
    if lang == Lang::Nim {
        NameKey::Nim(NimIdent(name))
    } else {
        NameKey::Raw(name)
    }
}

type FunctionNames<'a> = HashMap<NameKey<'a>, Option<Pos>>;
/// Reads and twins that keep a wrapper. A name without a declaration covers
/// every same-named function; a declaration covers only its group.
type Referents<'a> = HashSet<(NameKey<'a>, Option<Pos>)>;

enum ValueEvent<'a> {
    Enter(&'a Function<'a>),
    Bind(NameKey<'a>, Pos),
    Scope(NameKey<'a>, Pos),
    Declare(NameKey<'a>, Pos),
    Read(NameKey<'a>),
}
fn byte_pos(facts: &FileFacts<'_>, byte: u32) -> Pos {
    let line = facts.line_starts.partition_point(|&start| start <= byte);
    Pos {
        line: u32::try_from(line).expect("line count fits u32"),
        byte,
    }
}

fn binding(facts: &FileFacts<'_>, byte: u32) -> Option<FunctionBinding> {
    match &facts.function_symbols {
        FunctionSymbols::Scoped(bindings) => bindings.get(&byte).copied(),
        FunctionSymbols::Lexical | FunctionSymbols::Resolved(_) => None,
    }
}

/// Positions of the functions a value use or a twin keeps.
fn forward_index(facts: &FileFacts<'_>) -> HashSet<Pos> {
    if let FunctionSymbols::Resolved(resolved) = &facts.function_symbols {
        return resolved
            .references
            .iter()
            .filter_map(|reference| reference.declaration)
            .chain(resolved.redeclarations.iter().copied())
            .collect();
    }
    let mut names = FunctionNames::new();
    for function in facts
        .functions
        .iter()
        .filter(|f| !f.in_test && !f.name.is_empty())
    {
        names
            .entry(name_key(facts.lang, function.name))
            .and_modify(|pos| *pos = None)
            .or_insert(Some(function.pos));
    }
    let mut events = Vec::new();
    for call in &facts.calls {
        for arg in &call.args {
            if let ArgShape::Ident(name) | ArgShape::NamedIdent(name) = &arg.shape
                && let key = name_key(facts.lang, name)
                && names.contains_key(&key)
            {
                let pos = facts.source.substr_range(name).map_or(
                    Pos {
                        line: arg.start_line,
                        byte: call.pos.byte,
                    },
                    |range| {
                        byte_pos(
                            facts,
                            u32::try_from(range.start).expect("source offset fits u32"),
                        )
                    },
                );
                events.push((pos, ValueEvent::Read(key)));
            }
        }
    }
    if facts
        .functions
        .iter()
        .any(|f| f.sole_call.is_some() && cheap_eligible(f))
    {
        bare_values(facts, &names, &mut events);
    }
    let mut referents = unshadowed(facts, &names, events);
    let mut groups = HashSet::new();
    for function in &facts.functions {
        if function.in_test
            || !matches!(names.get(&name_key(facts.lang, function.name)), Some(None))
        {
            continue;
        }
        let group = binding(facts, function.pos.byte).map(|bound| bound.declaration);
        if group.is_none() || !groups.insert(group) {
            referents.insert((name_key(facts.lang, function.name), group));
        }
    }
    let mut kept: HashSet<Pos> = facts
        .functions
        .iter()
        .filter(|f| {
            referents.contains(&(name_key(facts.lang, f.name), None))
                || binding(facts, f.pos.byte).is_some_and(|bound| {
                    referents.contains(&(name_key(facts.lang, f.name), Some(bound.declaration)))
                })
        })
        .map(|f| f.pos)
        .collect();
    if matches!(facts.lang, Lang::CSharp | Lang::Lean | Lang::Racket)
        && let FunctionSymbols::Scoped(bindings) = &facts.function_symbols
    {
        let declarations: HashSet<u32> = facts
            .functions
            .iter()
            .map(|function| function.pos.byte)
            .collect();
        kept.extend(
            bindings
                .iter()
                .filter(|(byte, bound)| {
                    **byte != bound.declaration.byte && !declarations.contains(byte)
                })
                .map(|(_, bound)| bound.declaration),
        );
        for function in &facts.functions {
            if binding(facts, function.pos.byte)
                .is_some_and(|bound| kept.contains(&bound.declaration))
            {
                kept.insert(function.pos);
            }
        }
    }
    kept
}

fn bare_values<'s>(
    facts: &'s FileFacts<'_>,
    names: &FunctionNames<'_>,
    events: &mut Vec<(Pos, ValueEvent<'s>)>,
) {
    let mut declarations = HashSet::new();
    if facts.lang == Lang::Python {
        declarations.extend(
            facts
                .ambient
                .iter()
                .filter(|site| {
                    site.kind == AmbientKind::GlobalWrite
                        && names.contains_key(&name_key(facts.lang, site.name))
                })
                .map(|site| site.pos.byte as usize),
        );
    }
    if matches!(facts.lang, Lang::Python | Lang::Starlark) {
        declarations.extend(
            facts
                .functions
                .iter()
                .flat_map(|function| &function.params)
                .filter(|param| names.contains_key(&name_key(facts.lang, param.name)))
                .filter_map(|param| {
                    facts
                        .source
                        .substr_range(param.name)
                        .map(|range| range.start)
                }),
        );
    }
    if matches!(facts.lang, Lang::Rust | Lang::Go) {
        declarations.extend(
            facts
                .bindings
                .iter()
                .filter(|b| names.contains_key(&name_key(facts.lang, b.name)))
                .map(|b| b.pos.byte as usize),
        );
    }
    let dict_keys = matches!(facts.lang, Lang::Python | Lang::Starlark);
    let mut accepts_value = false;
    let mut after_equals = false;
    let mut after_dot = false;
    let mut lambda_params: Vec<usize> = Vec::new();
    let mut open: Vec<char> = Vec::new();
    for (index, line) in facts.source.lines().enumerate() {
        let mut rest = line.trim_start();
        while !rest.is_empty() {
            if rest.starts_with("//") || rest.starts_with("--") || rest.starts_with('#') {
                break;
            }
            let len = rest
                .find(|c: char| !c.is_alphanumeric() && c != '_')
                .unwrap_or(rest.len());
            if len == 0 {
                let mut chars = rest.chars();
                let Some(ch) = chars.next() else { break };
                if dict_keys {
                    match ch {
                        '(' | '[' | '{' => open.push(ch),
                        ')' | ']' | '}' => {
                            open.pop();
                        }
                        _ => {}
                    }
                    after_dot = ch == '.';
                    if ch == ':'
                        && lambda_params
                            .last()
                            .is_some_and(|&depth| depth == open.len())
                    {
                        lambda_params.pop();
                    }
                }
                if ch == '&'
                    && accepts_value
                    && binding(
                        facts,
                        facts.line_starts[index]
                            + u32::try_from(line.len() - chars.as_str().trim_start().len())
                                .expect("line offset fits u32"),
                    )
                    .is_some()
                {
                    rest = chars.as_str().trim_start();
                    continue;
                }
                accepts_value = matches!(ch, '=' | ':' | '[' | ',' | '{' | '(' | '>');
                after_equals = ch == '=';
                if matches!(ch, '"' | '\'' | '`') {
                    while let Some(c) = chars.next() {
                        if c == ch {
                            break;
                        }
                        if c == '\\' {
                            chars.next();
                        }
                    }
                }
                rest = chars.as_str().trim_start();
                continue;
            }
            let offset = line.len() - rest.len();
            let word = &rest[..len];
            rest = rest[len..].trim_start();
            let follows_equals = after_equals;
            after_equals = false;
            let follows_dot = after_dot;
            after_dot = false;
            if dict_keys && word == "lambda" {
                lambda_params.push(open.len());
            }
            let dict_key = dict_keys
                && open.last() == Some(&'{')
                && !follows_dot
                && !lambda_params
                    .last()
                    .is_some_and(|&depth| depth == open.len())
                && rest.starts_with(':');
            let key = name_key(facts.lang, word);
            if names.contains_key(&key)
                && (dict_key
                    || (accepts_value
                        && (rest.is_empty()
                            || rest.starts_with([';', ',', ')', '}', ']'])
                            || (matches!(facts.lang, Lang::Python | Lang::Starlark)
                                && follows_equals
                                && rest.starts_with(':')))))
                && (declarations.is_empty()
                    || !declarations.contains(&(facts.line_starts[index] as usize + offset)))
            {
                events.push((
                    Pos {
                        line: u32::try_from(index).expect("line index fits u32") + 1,
                        byte: facts.line_starts[index]
                            + u32::try_from(offset).expect("line offset fits u32"),
                    },
                    ValueEvent::Read(key),
                ));
            }
            accepts_value = matches!(word, "return" | "yield");
        }
    }
}

fn unshadowed<'s>(
    facts: &'s FileFacts<'s>,
    names: &FunctionNames<'_>,
    mut events: Vec<(Pos, ValueEvent<'s>)>,
) -> Referents<'s> {
    let mut free = HashSet::new();
    if events.is_empty() {
        return free;
    }
    for f in &facts.functions {
        events.push((f.pos, ValueEvent::Enter(f)));
        if facts.lang == Lang::Starlark {
            let start = byte_pos(facts, f.body_start_byte);
            let end = Pos {
                line: f.end_line,
                byte: f.end_byte,
            };
            for param in &f.params {
                let key = name_key(facts.lang, param.name);
                if names.contains_key(&key) {
                    events.push((start, ValueEvent::Bind(key, end)));
                }
            }
        }
        for &name in &f.shadow_params {
            let key = name_key(facts.lang, name);
            let Some(declaration) = names.get(&key) else {
                continue;
            };
            let binding = facts.source.substr_range(name).map(|range| range.start);
            if declaration.is_some_and(|site| binding == Some(site.byte as usize)) {
                continue;
            }
            let start = if facts.lang.namespace() == Lang::JavaScript
                && binding.is_some_and(|byte| byte >= f.body_start_byte as usize)
            {
                byte_pos(facts, f.body_start_byte)
            } else {
                f.pos
            };
            let end = Pos {
                line: f.end_line,
                byte: f.end_byte,
            };
            events.push((start, ValueEvent::Bind(key, end)));
        }
    }
    for binding in &facts.bindings {
        let key = name_key(facts.lang, binding.name);
        let Some(declaration) = names.get(&key) else {
            continue;
        };
        let declares = *declaration == Some(binding.pos);
        let (start, end) = match &binding.visibility_bytes {
            Some(range) => (byte_pos(facts, range.start), byte_pos(facts, range.end)),
            None if declares => continue,
            None => (
                binding.pos,
                Pos {
                    line: binding.end_line,
                    byte: 0,
                },
            ),
        };
        let event = if declares {
            ValueEvent::Declare(key, end)
        } else {
            ValueEvent::Bind(key, end)
        };
        events.push((start, event));
    }
    for scope in &facts.closure_scopes {
        for &name in &scope.names {
            let key = name_key(facts.lang, name);
            if names.contains_key(&key) {
                events.push((scope.start, ValueEvent::Scope(key, scope.end)));
            }
        }
    }
    events.sort_unstable_by_key(|&(pos, ref event)| {
        let (rank, end, declares) = match event {
            ValueEvent::Enter(f) => (
                0,
                Pos {
                    line: f.end_line,
                    byte: f.end_byte,
                },
                false,
            ),
            ValueEvent::Bind(_, end) => (1, *end, false),
            ValueEvent::Scope(_, end) => (1, *end, false),
            ValueEvent::Declare(_, end) => (1, *end, true),
            ValueEvent::Read(_) => (2, pos, false),
        };
        (pos, rank, Reverse(end), declares)
    });
    if facts.lang == Lang::Python {
        return python_values(facts, names, events);
    }
    let mut open: Vec<(Pos, usize)> = Vec::new();
    let mut scopes = HashMap::<_, Vec<(Pos, bool)>>::new();
    let mut homes = HashMap::new();
    for (id, (pos, event)) in events.into_iter().enumerate() {
        while open.last().is_some_and(|&(end, _)| end <= pos) {
            open.pop();
        }
        let parent = open.last().map_or(0, |&(_, root)| root);
        let enclosed = |end: Pos| open.last().map_or(end, |&(outer, _)| outer.min(end));
        match event {
            ValueEvent::Enter(f) => {
                let captures = match facts.lang {
                    Lang::Rust | Lang::Php | Lang::Ruby => f.name.is_empty(),
                    Lang::Odin | Lang::Zig => false,
                    _ => true,
                };
                let root = if captures { parent } else { id + 1 };
                let end = Pos {
                    line: f.end_line,
                    byte: f.end_byte,
                };
                open.push((end, root));
                if !matches!(facts.lang, Lang::Python | Lang::Starlark) {
                    for param in &f.params {
                        let key = name_key(facts.lang, param.name);
                        if names.contains_key(&key) {
                            scopes.entry((root, key)).or_default().push((end, false));
                        }
                    }
                }
            }
            ValueEvent::Bind(name, end) => {
                let end = enclosed(end);
                scopes.entry((parent, name)).or_default().push((end, false));
            }
            ValueEvent::Scope(name, end) => {
                scopes.entry((parent, name)).or_default().push((end, false))
            }
            ValueEvent::Declare(name, end) => {
                let end = enclosed(end);
                homes.insert(name, parent);
                scopes.entry((parent, name)).or_default().push((end, true));
            }
            ValueEvent::Read(name) => {
                let bound = binding(facts, pos.byte);
                let innermost = scopes.get_mut(&(parent, name)).and_then(|stack| {
                    while stack.last().is_some_and(|&(end, _)| end <= pos) {
                        stack.pop();
                    }
                    stack.last().map(|&(_, declares)| declares)
                });
                if bound.is_some_and(|bound| bound.qualified)
                    || innermost.unwrap_or_else(|| homes.get(&name) != Some(&parent))
                {
                    free.insert((name, bound.map(|bound| bound.declaration)));
                }
            }
        }
    }
    free
}

fn python_values<'s>(
    facts: &'s FileFacts<'s>,
    names: &FunctionNames<'_>,
    events: Vec<(Pos, ValueEvent<'s>)>,
) -> Referents<'s> {
    enum Binding {
        Local,
        Global,
    }
    let mut declarations = HashMap::<_, Vec<_>>::new();
    let mut open: Vec<&Function<'_>> = Vec::new();
    for (pos, event) in &events {
        while open.last().is_some_and(|f| {
            Pos {
                line: f.end_line,
                byte: f.end_byte,
            } <= *pos
        }) {
            open.pop();
        }
        if let ValueEvent::Enter(f) = event {
            open.push(f);
        } else if let ValueEvent::Bind(name, _) = event
            && let Some(owner) = open.last()
        {
            declarations
                .entry(owner.pos)
                .or_default()
                .push((*name, Binding::Local));
        }
    }
    for site in &facts.ambient {
        if site.kind == AmbientKind::GlobalWrite
            && names.contains_key(&name_key(facts.lang, site.name))
            && let Some(index) = site.in_function
            && let Some(owner) = facts.functions.get(index as usize)
        {
            declarations
                .entry(owner.pos)
                .or_default()
                .push((name_key(facts.lang, site.name), Binding::Global));
        }
    }
    let mut active = HashMap::<NameKey<'s>, Vec<(Pos, Pos, Binding)>>::new();
    let mut scoped: HashMap<NameKey<'s>, Vec<Pos>> = HashMap::new();
    let mut free = HashSet::new();
    for (pos, event) in events {
        match event {
            ValueEvent::Enter(f) => {
                let params = f
                    .params
                    .iter()
                    .filter(|p| names.contains_key(&name_key(facts.lang, p.name)))
                    .map(|p| (name_key(facts.lang, p.name), Binding::Local));
                let bindings = declarations.remove(&f.pos).into_iter().flatten();
                let start = byte_pos(facts, f.body_start_byte);
                let end = Pos {
                    line: f.end_line,
                    byte: f.end_byte,
                };
                for (name, binding) in params.chain(bindings) {
                    active.entry(name).or_default().push((start, end, binding));
                }
            }
            ValueEvent::Read(name) => {
                let scoped_stack = scoped.entry(name).or_default();
                while scoped_stack.last().is_some_and(|&end| end <= pos) {
                    scoped_stack.pop();
                }
                if scoped_stack.is_empty() {
                    let stack = active.entry(name).or_default();
                    while stack.last().is_some_and(|entry| entry.1 <= pos) {
                        stack.pop();
                    }
                    let covering = stack
                        .iter()
                        .rev()
                        .find(|entry| entry.0 <= pos && entry.1 > pos);
                    if !matches!(covering, Some((_, _, Binding::Local))) {
                        free.insert((name, None));
                    }
                }
            }
            ValueEvent::Scope(name, end) => scoped.entry(name).or_default().push(end),
            ValueEvent::Bind(..) | ValueEvent::Declare(..) => {}
        }
    }
    free
}

fn forwarded_callee<'s>(
    facts: &FileFacts<'s>,
    index: &HashSet<Pos>,
    function: &Function<'s>,
) -> Option<&'s str> {
    if !cheap_eligible(function) {
        return None;
    }
    let sole_call = usize::try_from(function.sole_call?).ok()?;
    let call = facts.calls.get(sole_call)?;
    if !call.is_simple_path {
        return None;
    }
    if call.args.len() != function.params.len() || !forwards_every_param(call, function, facts.lang)
    {
        return None;
    }
    let root = call.callee_root?;
    if blocked_root(function, root, facts.lang, call) {
        return None;
    }
    if index.contains(&function.pos) {
        return None;
    }
    Some(call.callee)
}

fn cheap_eligible(function: &Function<'_>) -> bool {
    !function.name.is_empty()
        && !function.signature_forced
        && !function.params.is_empty()
        && function
            .params
            .iter()
            .all(|param| !param.has_default && !param.is_variadic)
        && !function.in_test
        && !function.is_deprecated
        && !function.is_decorated
        && !function.is_trait_item
}

fn blocked_root(function: &Function<'_>, root: &str, lang: Lang, call: &Call<'_>) -> bool {
    if lang == Lang::Php && !call.callee.starts_with('$') {
        let scoped = call
            .callee
            .strip_prefix(root)
            .is_some_and(|tail| !tail.is_empty() && !tail.starts_with('\\'));
        return (call.kind == CallKind::New || scoped)
            && RECEIVER_ROOTS
                .iter()
                .any(|receiver| root.eq_ignore_ascii_case(receiver));
    }
    let root_key = name_key(lang, root);
    RECEIVER_ROOTS.contains(&root)
        || (lang == Lang::Nim
            && RECEIVER_ROOTS
                .iter()
                .any(|receiver| name_key(lang, receiver) == root_key))
        || function
            .receiver
            .is_some_and(|receiver| name_key(lang, receiver) == root_key)
        || function
            .shadow_params
            .iter()
            .any(|shadow| name_key(lang, shadow) == root_key)
        || function
            .params
            .iter()
            .any(|param| name_key(lang, param.name) == root_key)
}

fn forwards_every_param(call: &Call<'_>, function: &Function<'_>, lang: Lang) -> bool {
    call.args
        .iter()
        .zip(function.params.iter())
        .all(|(arg, param)| matches!(&arg.shape, ArgShape::Ident(name) if name_key(lang, name) == name_key(lang, param.name)))
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::facts::{Ambient, AmbientKind, Arg, Param, Pos, PrimitiveKind, Visibility};
    use crate::finding::line_starts;
    use crate::lang::Lang;
    fn param<'s>(name: &'s str) -> Param<'s> {
        Param {
            name,
            ty: None,
            primitive_kind: PrimitiveKind::Other,
            has_default: false,
            bool_default: false,
            keyword_only: false,
            is_variadic: false,
        }
    }

    fn fun<'s>(name: &'s str, params: Vec<Param<'s>>, sole_call: Option<u32>) -> Function<'s> {
        Function {
            name,
            pos: Pos { line: 1, byte: 0 },
            doc: Vec::new(),
            doc_pos: None,
            visibility: Visibility::Private,
            signature_forced: false,
            entry_point: false,
            in_test: false,
            is_overload: false,
            is_deprecated: false,
            is_decorated: false,
            is_trait_item: false,
            is_method: false,
            receiver: None,
            end_line: 1,
            has_value_return: false,
            params,
            return_type: None,
            untyped_throws: false,
            missing_annotations: Vec::new(),
            cognitive: 0,
            max_depth: 0,
            body_start_byte: 0,
            end_byte: u32::MAX,
            shadow_params: Vec::new(),
            deepest_line: 0,
            sole_call,
        }
    }

    fn ident_arg(name: &str) -> Arg<'_> {
        Arg {
            shape: ArgShape::Ident(name),
            start_line: 1,
            end_line: 1,
        }
    }

    fn named_ident_arg(name: &str) -> Arg<'_> {
        Arg {
            shape: ArgShape::NamedIdent(name),
            start_line: 1,
            end_line: 1,
        }
    }

    fn call<'s>(
        callee: &'s str,
        root: Option<&'s str>,
        simple: bool,
        args: Vec<Arg<'s>>,
    ) -> Call<'s> {
        Call {
            pos: Pos { line: 1, byte: 0 },
            callee,
            kind: CallKind::Plain,
            callee_root: root,
            is_simple_path: simple,
            initializes_binding: false,
            args,
        }
    }

    fn facts<'s>(
        source: &'s str,
        functions: Vec<Function<'s>>,
        calls: Vec<Call<'s>>,
    ) -> FileFacts<'s> {
        FileFacts {
            lang: Lang::Rust,
            path: "src/lib.rs",
            source,
            line_starts: line_starts(source),
            role: crate::role::CodeRole::Library,
            regions: Vec::new(),
            package: String::new(),
            is_generated: false,
            line_count: 1,
            functions,
            calls,
            bindings: Vec::new(),
            imports: Vec::new(),
            types: Vec::new(),
            impls: Vec::new(),
            wildcard_arms: Vec::new(),
            handlers: Vec::new(),
            closure_scopes: Vec::new(),
            function_symbols: Default::default(),
            redundant_elses: Vec::new(),
            blocking_sleeps: Vec::new(),
            assertions: Vec::new(),
            field_copies: Vec::new(),
            dynamic_symbols: Vec::new(),
            ambient: Vec::new(),
            type_module: None,
            barrel: None,
            has_inline_tests: false,
        }
    }

    fn flagged(source: &str, functions: Vec<Function<'_>>, calls: Vec<Call<'_>>) -> usize {
        let strict = preset(Strictness::Strict);
        let rule = build(strict.options, &Settings::default()).expect("strict preset builds");
        let owned = facts(source, functions, calls);
        let mut out = Vec::new();
        rule.check(&owned, &mut out);
        out.len()
    }

    fn forward_facts<'s>() -> (Vec<Function<'s>>, Vec<Call<'s>>) {
        let functions = vec![fun("greet", vec![param("name")], Some(0))];
        let calls = vec![call(
            "render_greeting",
            Some("render_greeting"),
            true,
            vec![ident_arg("name")],
        )];
        (functions, calls)
    }

    #[test]
    fn strict_only_at_info() {
        assert_eq!(
            preset(Strictness::Minimal).level,
            Level::Off,
            "minimal stays off"
        );
        assert_eq!(
            preset(Strictness::Basic).level,
            Level::Off,
            "basic stays off"
        );
        assert_eq!(
            preset(Strictness::Standard).level,
            Level::Off,
            "standard stays off"
        );
        assert_eq!(
            preset(Strictness::Strict).level,
            Level::At(Severity::Info),
            "strict stays info"
        );
        assert_eq!(INFO.confidence, Confidence::Low, "confidence stays low");
        let (functions, calls) = forward_facts();
        assert_eq!(
            flagged("fn greet() {}\n", functions, calls),
            1,
            "positive input flags once at strict"
        );
    }

    #[test]
    fn chained_call_stays_silent() {
        let functions = vec![fun("file_name", vec![param("path")], Some(0))];
        let calls = vec![call("rsplit", None, false, vec![ident_arg("path")])];
        assert_eq!(flagged("fn file_name() {}\n", functions, calls), 0);
    }

    #[test]
    fn missing_root_stays_silent() {
        let functions = vec![fun("greet", vec![param("name")], Some(0))];
        let calls = vec![call("render_greeting", None, true, vec![ident_arg("name")])];
        assert_eq!(flagged("fn greet() {}\n", functions, calls), 0);
    }

    #[test]
    fn self_delegation_stays_silent() {
        let functions = vec![fun("get", vec![param("key")], Some(0))];
        let calls = vec![call(
            "self.map.get",
            Some("self"),
            true,
            vec![ident_arg("key")],
        )];
        assert_eq!(flagged("fn get() {}\n", functions, calls), 0);
    }

    fn simple_path_findings(lang: Lang, kind: CallKind, callee: &str, root: &str) -> usize {
        let mut target = call(callee, Some(root), true, vec![ident_arg("value")]);
        target.kind = kind;
        let wrapper = fun("wrap", vec![param("value")], Some(0));
        let mut file = facts("wrap\n", vec![wrapper], vec![target]);
        file.lang = lang;
        let mut out = Vec::new();
        PassthroughWrapper.check(&file, &mut out);
        out.len()
    }

    #[test]
    fn php_free_functions_and_namespaces_are_not_receivers() {
        for (callee, root) in [
            ("cls", "cls"),
            ("super", "super"),
            ("base", "base"),
            ("BASE", "BASE"),
            ("value", "value"),
            (r"base\ink", "base"),
            (r"\base\ink", "base"),
            (r"base\One/* :: */\ink", "base"),
            (r"\self", "self"),
        ] {
            assert_eq!(
                simple_path_findings(Lang::Php, CallKind::Plain, callee, root),
                1,
                "{callee}"
            );
        }
    }

    #[test]
    fn php_class_roots_fold_case_but_variable_roots_do_not() {
        use CallKind::{New, Plain};
        for (kind, callee, root, expected) in [
            (Plain, "self::ink", "self", 0),
            (Plain, "SELF::ink", "SELF", 0),
            (Plain, "PaRent::ink", "PaRent", 0),
            (Plain, "Static /* local */ :: ink", "Static", 0),
            (Plain, "Selfish::ink", "Selfish", 1),
            (Plain, "$this->pen->ink", "this", 0),
            (Plain, "$THIS->ink", "THIS", 1),
            (Plain, "$value::ink", "value", 0),
            (Plain, "value::ink", "value", 1),
            (New, "SELF", "SELF", 0),
            (New, "Ink", "Ink", 1),
        ] {
            assert_eq!(
                simple_path_findings(Lang::Php, kind, callee, root),
                expected,
                "{kind:?} {callee}"
            );
        }
    }

    #[test]
    fn non_php_receiver_words_still_match_exactly() {
        for lang in [Lang::Cpp, Lang::Ruby, Lang::Java] {
            for (callee, expected) in [("base", 0), ("BASE", 1)] {
                assert_eq!(
                    simple_path_findings(lang, CallKind::Plain, callee, callee),
                    expected,
                    "{lang:?} {callee}"
                );
            }
        }
    }

    #[test]
    fn param_root_stays_silent() {
        let functions = vec![fun("wrap", vec![param("path")], Some(0))];
        let calls = vec![call(
            "path.parse",
            Some("path"),
            true,
            vec![ident_arg("path")],
        )];
        assert_eq!(flagged("fn wrap() {}\n", functions, calls), 0);
    }

    #[test]
    fn deprecated_forward_stays_silent() {
        let (mut functions, calls) = forward_facts();
        functions[0].is_deprecated = true;
        assert_eq!(flagged("fn greet() {}\n", functions, calls), 0);
    }

    #[test]
    fn trait_item_stays_silent() {
        let (mut functions, calls) = forward_facts();
        functions[0].is_trait_item = true;
        assert_eq!(flagged("fn greet() {}\n", functions, calls), 0);
    }

    #[test]
    fn decorated_forward_stays_silent() {
        let (mut functions, calls) = forward_facts();
        functions[0].is_decorated = true;
        assert_eq!(flagged("fn greet() {}\n", functions, calls), 0);
    }

    #[test]
    fn test_forward_stays_silent() {
        let (mut functions, calls) = forward_facts();
        functions[0].in_test = true;
        assert_eq!(flagged("fn greet() {}\n", functions, calls), 0);
    }

    #[test]
    fn twin_name_stays_silent() {
        let (mut functions, calls) = forward_facts();
        functions.push(fun("greet", vec![param("name")], None));
        assert_eq!(flagged("fn greet() {}\n", functions, calls), 0);
    }

    #[test]
    fn twin_name_in_a_test_does_not_hide_the_wrapper() {
        let (mut functions, calls) = forward_facts();
        let mut test_twin = fun("greet", vec![param("name")], None);
        test_twin.in_test = true;
        functions.push(test_twin);
        assert_eq!(flagged("fn greet() {}\n", functions, calls), 1);
    }
    #[test]
    fn unnamed_callback_stays_silent() {
        let (mut functions, calls) = forward_facts();
        functions[0].name = "";
        assert_eq!(
            flagged("xs.map((x) => parse(x))\n", functions, calls),
            0,
            "an unnamed callback that forwards one call is not a wrapper"
        );
    }

    #[test]
    fn default_param_stays_silent() {
        let (mut functions, calls) = forward_facts();
        functions[0].params[0].has_default = true;
        assert_eq!(
            flagged(
                "function greet(name = \"world\") { return render(name); }\n",
                functions,
                calls
            ),
            0,
            "a default would be dropped at the call sites"
        );
    }

    #[test]
    fn variadic_param_stays_silent() {
        let (mut functions, calls) = forward_facts();
        functions[0].params[0].is_variadic = true;
        assert_eq!(
            flagged("function g(...xs) { return f(xs); }\n", functions, calls),
            0,
            "callers would have to pass an array"
        );
    }

    #[test]
    fn value_use_stays_silent() {
        let (functions, mut calls) = forward_facts();
        calls.push(call(
            "register",
            Some("register"),
            true,
            vec![ident_arg("greet")],
        ));
        assert_eq!(flagged("fn greet() {}\n", functions, calls), 0);
    }

    #[test]
    fn named_value_use_stays_silent() {
        let (functions, mut calls) = forward_facts();
        calls.push(call(
            "register",
            Some("register"),
            true,
            vec![named_ident_arg("greet")],
        ));
        assert_eq!(
            flagged("fn greet() {}\n", functions, calls),
            0,
            "a wrapper passed as a named callback is still referenced"
        );
    }

    #[test]
    fn shadowed_param_named_value_still_flags() {
        let mut render = fun("render", vec![param("s")], Some(0));
        render.pos = Pos { line: 2, byte: 0 };
        render.end_line = 4;
        let mut show = fun("show", vec![param("render")], None);
        show.pos = Pos { line: 6, byte: 0 };
        show.end_line = 9;
        let format_call = Call {
            pos: Pos { line: 3, byte: 0 },
            callee: "format",
            kind: CallKind::Plain,
            callee_root: Some("format"),
            is_simple_path: true,
            initializes_binding: false,
            args: vec![Arg {
                shape: ArgShape::Ident("s"),
                start_line: 3,
                end_line: 3,
            }],
        };
        let display_call = Call {
            pos: Pos { line: 7, byte: 0 },
            callee: "display",
            kind: CallKind::Plain,
            callee_root: Some("display"),
            is_simple_path: true,
            initializes_binding: false,
            args: vec![Arg {
                shape: ArgShape::NamedIdent("render"),
                start_line: 7,
                end_line: 7,
            }],
        };
        assert_eq!(
            flagged(
                "fn render() {}\n",
                vec![render, show],
                vec![format_call, display_call]
            ),
            1,
            "a named value shadowed by a parameter is no use of the wrapper"
        );
    }

    #[test]
    fn shadowed_local_named_value_still_flags() {
        let mut render = fun("render", vec![param("s")], Some(0));
        render.pos = Pos { line: 2, byte: 0 };
        render.end_line = 4;
        let mut show = fun("show", Vec::new(), None);
        show.pos = Pos { line: 6, byte: 0 };
        show.end_line = 10;
        let format_call = Call {
            pos: Pos { line: 3, byte: 0 },
            callee: "format",
            kind: CallKind::Plain,
            callee_root: Some("format"),
            is_simple_path: true,
            initializes_binding: false,
            args: vec![Arg {
                shape: ArgShape::Ident("s"),
                start_line: 3,
                end_line: 3,
            }],
        };
        let display_call = Call {
            pos: Pos { line: 8, byte: 0 },
            callee: "display",
            kind: CallKind::Plain,
            callee_root: Some("display"),
            is_simple_path: true,
            initializes_binding: false,
            args: vec![Arg {
                shape: ArgShape::NamedIdent("render"),
                start_line: 8,
                end_line: 8,
            }],
        };
        let strict = preset(Strictness::Strict);
        let rule = build(strict.options, &Settings::default()).expect("strict preset builds");
        let mut owned = facts(
            "fn render() {}\n",
            vec![render, show],
            vec![format_call, display_call],
        );
        owned.bindings.push(crate::facts::MutBinding {
            name: "render",
            pos: Pos { line: 7, byte: 0 },
            end_line: 9,
            last_write_line: 7,
            first_write_line: 7,
            write_lines: 0,
            loop_depth: 0,
            visibility_bytes: None,
        });
        let mut out = Vec::new();
        rule.check(&owned, &mut out);
        assert_eq!(
            out.len(),
            1,
            "a named value shadowed by a local is no use of the wrapper"
        );
    }

    #[test]
    fn closed_scope_local_does_not_shadow_later_use() {
        let mut render = fun("render", vec![param("s")], Some(0));
        render.pos = Pos { line: 2, byte: 0 };
        render.end_line = 4;
        let mut show = fun("show", Vec::new(), None);
        show.pos = Pos { line: 6, byte: 0 };
        show.end_line = 11;
        let format_call = Call {
            pos: Pos { line: 3, byte: 0 },
            callee: "format",
            kind: CallKind::Plain,
            callee_root: Some("format"),
            is_simple_path: true,
            initializes_binding: false,
            args: vec![Arg {
                shape: ArgShape::Ident("s"),
                start_line: 3,
                end_line: 3,
            }],
        };
        // `render` here names the wrapper at line 10: the block-local
        // `render` declared at line 7 already left scope at line 9, so
        // it must not shadow the use — otherwise the wrapper looks
        // unused and flags.
        let display_call = Call {
            pos: Pos { line: 10, byte: 0 },
            callee: "display",
            kind: CallKind::Plain,
            callee_root: Some("display"),
            is_simple_path: true,
            initializes_binding: false,
            args: vec![Arg {
                shape: ArgShape::NamedIdent("render"),
                start_line: 10,
                end_line: 10,
            }],
        };
        let strict = preset(Strictness::Strict);
        let rule = build(strict.options, &Settings::default()).expect("strict preset builds");
        let mut owned = facts(
            "fn render() {}\n",
            vec![render, show],
            vec![format_call, display_call],
        );
        owned.bindings.push(crate::facts::MutBinding {
            name: "render",
            pos: Pos { line: 7, byte: 0 },
            end_line: 9,
            last_write_line: 7,
            first_write_line: 7,
            write_lines: 0,
            loop_depth: 0,
            visibility_bytes: None,
        });
        let mut out = Vec::new();
        rule.check(&owned, &mut out);
        assert_eq!(
            out.len(),
            0,
            "a use past the local's scope end is a use of the wrapper: {out:?}"
        );
    }

    #[test]
    fn closed_scope_local_on_the_same_line_does_not_shadow() {
        let mut render = fun("render", vec![param("s")], Some(0));
        render.pos = Pos { line: 2, byte: 0 };
        render.end_line = 4;
        let mut show = fun("show", Vec::new(), None);
        show.pos = Pos { line: 6, byte: 0 };
        show.end_line = 11;
        let format_call = Call {
            pos: Pos { line: 3, byte: 0 },
            callee: "format",
            kind: CallKind::Plain,
            callee_root: Some("format"),
            is_simple_path: true,
            initializes_binding: false,
            args: vec![Arg {
                shape: ArgShape::Ident("s"),
                start_line: 3,
                end_line: 3,
            }],
        };
        // `{ const render = ...; } display(render)` on one line: the
        // block-local `render` ends on line 9 and the arg sits on the
        // same line after the closing brace, so it names the wrapper.
        let display_call = Call {
            pos: Pos { line: 9, byte: 0 },
            callee: "display",
            kind: CallKind::Plain,
            callee_root: Some("display"),
            is_simple_path: true,
            initializes_binding: false,
            args: vec![Arg {
                shape: ArgShape::NamedIdent("render"),
                start_line: 9,
                end_line: 9,
            }],
        };
        let strict = preset(Strictness::Strict);
        let rule = build(strict.options, &Settings::default()).expect("strict preset builds");
        let mut owned = facts(
            "fn render() {}\n",
            vec![render, show],
            vec![format_call, display_call],
        );
        owned.bindings.push(crate::facts::MutBinding {
            name: "render",
            pos: Pos { line: 7, byte: 0 },
            end_line: 9,
            last_write_line: 7,
            first_write_line: 7,
            write_lines: 0,
            loop_depth: 0,
            visibility_bytes: None,
        });
        let mut out = Vec::new();
        rule.check(&owned, &mut out);
        assert_eq!(
            out.len(),
            0,
            "a use on the local's closing-brace line names the wrapper: {out:?}"
        );
    }

    fn render_facts<'s>() -> Vec<Function<'s>> {
        vec![fun("render", vec![param("s")], Some(0))]
    }

    fn render_call<'s>() -> Vec<Call<'s>> {
        vec![call("format", Some("format"), true, vec![ident_arg("s")])]
    }

    fn scope<'s>(name: &'s str, params: Vec<Param<'s>>, start: u32, end: u32) -> Function<'s> {
        Function {
            pos: Pos {
                line: start,
                byte: 0,
            },
            end_line: end,
            ..fun(name, params, None)
        }
    }

    fn render_local(line: u32) -> crate::facts::MutBinding<'static> {
        crate::facts::MutBinding {
            name: "render",
            pos: Pos { line, byte: 0 },
            end_line: u32::MAX,
            last_write_line: line,
            first_write_line: line,
            write_lines: 0,
            loop_depth: 0,
            visibility_bytes: None,
        }
    }

    #[test]
    fn nested_argument_uses_the_captured_parameter_or_the_wrapper() {
        for (name, expected) in [("render", 1), ("other", 0)] {
            let source = format!(
                "def render(s): return format(s)\ndef show({name}):\n    def inner():\n        return display(render  # callback\n        )\n"
            );
            let mut file = facts(&source, render_facts(), render_call());
            file.lang = Lang::Python;
            file.functions.extend([
                scope("show", vec![param(name)], 2, 5),
                scope("inner", vec![], 3, 5),
            ]);
            let arg = Arg {
                start_line: 4,
                end_line: 4,
                ..ident_arg("render")
            };
            file.calls.push(Call {
                pos: Pos { line: 4, byte: 0 },
                ..call("display", Some("display"), true, vec![arg])
            });
            let mut out = Vec::new();
            PassthroughWrapper.check(&file, &mut out);
            assert_eq!(out.len(), expected, "{source}");
        }
    }

    #[test]
    fn bare_value_captures_a_local_across_multiple_functions() {
        let source = "def render(s): return format(s)\ndef show():\n    render = current()\n    def middle():\n        def inner():\n            return render\n        return inner()\n    return middle()\n";
        let mut file = facts(source, render_facts(), render_call());
        file.lang = Lang::Python;
        file.functions.extend([
            scope("show", vec![], 2, 8),
            scope("middle", vec![], 4, 7),
            scope("inner", vec![], 5, 6),
        ]);
        file.bindings.push(render_local(3));
        let mut out = Vec::new();
        PassthroughWrapper.check(&file, &mut out);
        assert_eq!(out.len(), 1, "a captured local does not keep the wrapper");
    }

    #[test]
    fn python_later_assignment_binds_enclosing_functions_but_not_siblings() {
        for (assignment, sibling, expected) in [
            ("    render = int", None, 1),
            (
                "    def sibling(): render = int",
                Some(scope("sibling", vec![], 6, 6)),
                0,
            ),
        ] {
            let source = format!(
                "def render(s): return format(s)\ndef show():\n    def middle():\n        def inner():\n            return display(render)\n{assignment}\n    return middle()\n"
            );
            let mut file = facts(&source, render_facts(), render_call());
            file.lang = Lang::Python;
            file.functions.extend([
                scope("show", vec![], 2, 7),
                scope("middle", vec![], 3, 5),
                scope("inner", vec![], 4, 5),
            ]);
            file.functions.extend(sibling);
            file.bindings.push(render_local(6));
            let mut out = Vec::new();
            PassthroughWrapper.check(&file, &mut out);
            assert_eq!(out.len(), expected, "{source}");
        }
    }
    #[test]
    fn python_global_read_bypasses_captured_parameter() {
        for (body, child) in [
            ("return display(render)", None),
            (
                "def deeper(): return display(render)",
                Some(scope("deeper", vec![], 5, 5)),
            ),
        ] {
            let source = format!(
                "def render(s): return format(s)\ndef show(render: object):\n    def inner():\n        global render\n        {body}\n"
            );
            let mut file = facts(&source, render_facts(), render_call());
            file.lang = Lang::Python;
            file.functions.extend([
                scope("show", vec![param("render")], 2, 5),
                scope("inner", vec![], 3, 5),
            ]);
            file.functions.extend(child);
            file.ambient.push(Ambient {
                kind: AmbientKind::GlobalWrite,
                name: "render",
                pos: Pos {
                    line: 4,
                    byte: file.line_starts[3] + 15,
                },
                in_function: Some(2),
            });
            let mut out = Vec::new();
            PassthroughWrapper.check(&file, &mut out);
            assert!(out.is_empty(), "{source}: {out:?}");
        }
    }
    #[test]
    fn python_global_declaration_is_not_a_read_and_preserves_nearer_and_sibling_bindings() {
        let source = "def render(s): return format(s)\ndef show(render: object):\n    def inner():\n        global other, render\n        def deeper(render: object):\n            return display(render)\n    def sibling():\n        return display(render)\ndef declare():\n    global other, render\n";
        let mut file = facts(source, render_facts(), render_call());
        file.lang = Lang::Python;
        file.functions.extend([
            scope("show", vec![param("render")], 2, 8),
            scope("inner", vec![], 3, 6),
            scope("deeper", vec![param("render")], 5, 6),
            scope("sibling", vec![], 7, 8),
            scope("declare", vec![], 9, 10),
        ]);
        file.ambient.extend([
            Ambient {
                kind: AmbientKind::GlobalWrite,
                name: "render",
                pos: Pos {
                    line: 4,
                    byte: file.line_starts[3] + 22,
                },
                in_function: Some(2),
            },
            Ambient {
                kind: AmbientKind::GlobalWrite,
                name: "render",
                pos: Pos {
                    line: 10,
                    byte: file.line_starts[9] + 18,
                },
                in_function: Some(5),
            },
        ]);
        let mut out = Vec::new();
        PassthroughWrapper.check(&file, &mut out);
        assert_eq!(out.len(), 1, "{source}");
    }
    #[test]
    fn sibling_parameters_and_locals_expire_before_the_first_value_use() {
        let source = "def render(s): return format(s)\ndef show():\n    def first(render: object):\n        pass\n    def second():\n        render = current()\n    def last():\n        return render\n";
        let mut file = facts(source, render_facts(), render_call());
        file.lang = Lang::Python;
        file.functions.extend([
            scope("show", vec![], 2, 8),
            scope("first", vec![param("render")], 3, 4),
            scope("second", vec![], 5, 6),
            scope("last", vec![], 7, 8),
        ]);
        file.bindings.push(render_local(6));
        let mut out = Vec::new();
        PassthroughWrapper.check(&file, &mut out);
        assert!(
            out.is_empty(),
            "the last sibling returns the wrapper: {out:?}"
        );
    }

    #[test]
    fn a_local_outlives_its_same_line_closure_initializer() {
        let source = "fn render(s: &str) -> String { format(s) }\nfn show() {\n    let render = || 42;\n    display(render);\n}\n";
        let mut file = facts(source, render_facts(), render_call());
        let mut binding = render_local(3);
        binding.pos.byte = file.line_starts[2] + 8;
        binding.end_line = 5;
        let mut initializer = scope("", vec![], 3, 3);
        initializer.pos.byte = file.line_starts[2] + 17;
        file.functions
            .extend([scope("show", vec![], 2, 5), initializer]);
        file.bindings.push(binding);
        let mut out = Vec::new();
        PassthroughWrapper.check(&file, &mut out);
        assert_eq!(out.len(), 1, "display receives the local closure");
    }

    #[test]
    fn rust_same_line_closure_does_not_capture_a_sibling_function_parameter() {
        for (head, params, expected) in [
            ("||", vec![], 0),
            ("|render: fn(&str) -> String|", vec![param("render")], 1),
        ] {
            let source = format!(
                "fn render(s: &str) -> String {{ format(s) }}\nfn show() {{ fn first(render: fn(&str) -> String) {{}} let c = {head} display(render); }}\n"
            );
            let mut file = facts(&source, render_facts(), render_call());
            let mut first = scope("first", vec![param("render")], 2, 2);
            first.pos.byte = file.line_starts[1] + 15;
            first.end_byte = u32::try_from(source.find(" let c =").expect("first function end"))
                .expect("fixture offset fits u32");
            let mut closure = scope("", params, 2, 2);
            closure.pos.byte = u32::try_from(source.find(head).expect("closure start"))
                .expect("fixture offset fits u32");
            closure.end_byte = u32::try_from(source.find("; }").expect("closure end"))
                .expect("fixture offset fits u32");
            file.functions
                .extend([scope("show", vec![], 2, 2), first, closure]);
            let mut out = Vec::new();
            PassthroughWrapper.check(&file, &mut out);
            assert_eq!(out.len(), expected, "{source}");
        }
    }
    #[test]
    fn rust_closures_capture_but_nested_function_items_do_not() {
        for (declaration, name, expected) in [("let inner = ||", "", 1), ("fn inner()", "inner", 0)]
        {
            let source = format!(
                "fn render(s: &str) -> String {{ format(s) }}\nfn show(render: fn(&str) -> String) {{\n    {declaration} {{\n        display(render);\n    }};\n}}\n"
            );
            let mut functions = render_facts();
            functions.extend([
                scope("show", vec![param("render")], 2, 6),
                scope(name, vec![], 3, 5),
            ]);
            assert_eq!(
                flagged(&source, functions, render_call()),
                expected,
                "{source}"
            );
        }
    }

    #[test]
    fn bare_value_uses_stay_silent() {
        for source in [
            "fn render() {}\nlet f = render;\n",
            "fn render() {}\nfn pick() -> fn(&str) -> String {\n    return render;\n}\n",
            "fn render() {}\nhandlers.push(render);\n",
            "fn render() {}\nlet page = Page { draw: render };\n",
            "fn render() {}\nlet f =\n    render;\n",
        ] {
            assert_eq!(
                flagged(source, render_facts(), render_call()),
                0,
                "a bare reference keeps the wrapper: {source}"
            );
        }
    }

    #[test]
    fn call_member_and_comment_are_not_bare_value_uses() {
        for source in [
            "fn render() {}\nlet page = render(s);\n",
            "fn render() {}\nlet page = self.render;\n",
            "fn render() {}\n// let f = render;\n",
        ] {
            assert_eq!(
                flagged(source, render_facts(), render_call()),
                1,
                "nothing reads the wrapper as a value: {source}"
            );
        }
    }

    #[test]
    fn bare_use_shadowed_by_a_param_still_flags() {
        let mut show = fun("show", vec![param("render")], None);
        show.pos = Pos { line: 2, byte: 0 };
        show.end_line = 4;
        let functions = vec![fun("render", vec![param("s")], Some(0)), show];
        assert_eq!(
            flagged(
                "fn render(s) {}\nfn show(render) {\n    return render;\n}\n",
                functions,
                render_call()
            ),
            1,
            "a bare use of a same-named parameter is no use of the wrapper"
        );
    }

    #[test]
    fn bare_use_shadowed_by_a_closed_local_stays_silent() {
        let strict = preset(Strictness::Strict);
        let rule = build(strict.options, &Settings::default()).expect("strict preset builds");
        let mut owned = facts(
            "fn render() {}\n{\n    let mut render = x;\n}\nlet f = render;\n",
            render_facts(),
            render_call(),
        );
        owned.functions[0].pos = Pos { line: 1, byte: 0 };
        owned.functions[0].end_line = 1;
        owned.bindings.push(crate::facts::MutBinding {
            name: "render",
            pos: Pos { line: 3, byte: 0 },
            end_line: 3,
            last_write_line: 3,
            first_write_line: 3,
            write_lines: 0,
            loop_depth: 0,
            visibility_bytes: None,
        });
        let mut out = Vec::new();
        rule.check(&owned, &mut out);
        assert_eq!(out.len(), 0, "the use follows the local's scope: {out:?}");
    }

    #[test]
    fn receiver_rooted_call_stays_silent() {
        let mut functions = vec![fun("get", vec![param("key")], Some(0))];
        functions[0].receiver = Some("c");
        let calls = vec![call("c.items.get", Some("c"), true, vec![ident_arg("key")])];
        assert_eq!(flagged("func (c *Cache) Get() {}\n", functions, calls), 0);
    }

    #[test]
    fn other_object_root_still_flags() {
        let mut functions = vec![fun("get", vec![param("key")], Some(0))];
        functions[0].receiver = Some("c");
        let calls = vec![call("o.items.get", Some("o"), true, vec![ident_arg("key")])];
        assert_eq!(flagged("func (c *Cache) Get() {}\n", functions, calls), 1);
    }
    #[test]
    fn logos_forwarder_stays_silent() {
        let (functions, calls) = forward_facts();
        let strict = preset(Strictness::Strict);
        let rule = build(strict.options, &Settings::default()).expect("strict preset builds");
        let mut owned = facts("package probe\n", functions, calls);
        owned.lang = Lang::Logos;
        let mut out = Vec::new();
        rule.check(&owned, &mut out);
        assert!(
            out.is_empty(),
            "Logos exported-over-unexported forwarders stay silent: {out:?}"
        );
    }
}
