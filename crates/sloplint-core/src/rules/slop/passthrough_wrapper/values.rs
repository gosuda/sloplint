use std::collections::HashSet;

use crate::facts::{AmbientKind, FileFacts, Pos};
use crate::lang::Lang;

use super::{FunctionNames, ValueEvent, binding, name_key};

pub(super) fn bare_values<'s>(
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
