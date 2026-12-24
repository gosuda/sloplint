use sloplint_core::lang::{ALL_LANGS, Lang};
use sloplint_core::rules::custom::message_placeholders;
use sloplint_core::{ConfigError, CustomHit, CustomRuleSpec};
use tree_sitter::{Query, QueryCursor, StreamingIterator, Tree};

use crate::hooks::{narrow, pos_of, slice};
use crate::spec::spec;

const MATCH_LIMIT: u32 = 16_384;
const MAX_HITS_PER_RULE: usize = 1_024;

/// Predicates the engine evaluates. Any other `#name` is stored as metadata
/// and ignored, which silently changes what a rule matches.
const SUPPORTED_PREDICATES: &[&str] = &[
    "eq?",
    "not-eq?",
    "any-eq?",
    "any-not-eq?",
    "match?",
    "not-match?",
    "any-match?",
    "any-not-match?",
    "any-of?",
    "not-any-of?",
    "set!",
    "is?",
    "is-not?",
];

pub struct CustomRules {
    entries: Vec<(Lang, CompiledQuery)>,
}

struct CompiledQuery {
    rule: u32,
    id: Box<str>,
    query: Query,
}

pub(crate) struct CustomHits<'s> {
    pub(crate) hits: Vec<CustomHit<'s>>,
    pub(crate) capped: Vec<&'s str>,
}

impl CustomRules {
    pub fn compile(specs: &[CustomRuleSpec]) -> Result<CustomRules, ConfigError> {
        let mut entries = Vec::new();
        for (index, rule) in specs.iter().enumerate() {
            let langs = langs_for_key(&rule.language);
            if langs.is_empty() {
                return Err(ConfigError::UnknownLanguage {
                    value: rule.language.clone(),
                });
            }
            for lang in langs {
                let query = compile_query(lang, rule)?;
                entries.push((
                    lang,
                    CompiledQuery {
                        rule: narrow(index),
                        id: rule.id.as_str().into(),
                        query,
                    },
                ));
            }
        }
        Ok(CustomRules { entries })
    }

    pub(crate) fn run<'s>(&'s self, tree: &Tree, source: &'s str, lang: Lang) -> CustomHits<'s> {
        let mut queries = self
            .entries
            .iter()
            .filter(|(entry_lang, _)| *entry_lang == lang)
            .map(|(_, entry)| entry)
            .peekable();
        if queries.peek().is_none() {
            return CustomHits {
                hits: Vec::new(),
                capped: Vec::new(),
            };
        }
        let mut hits = Vec::new();
        let mut capped = Vec::new();
        for entry in queries {
            if capped_hits(entry, tree, source, &mut hits) {
                capped.push(&*entry.id);
            }
        }
        CustomHits { hits, capped }
    }
}

fn capped_hits<'s>(
    entry: &'s CompiledQuery,
    tree: &Tree,
    source: &'s str,
    hits: &mut Vec<CustomHit<'s>>,
) -> bool {
    let names = entry.query.capture_names();
    let start = hits.len();
    let mut cursor = QueryCursor::new();
    cursor.set_match_limit(MATCH_LIMIT);
    let mut matches = cursor.matches(&entry.query, tree.root_node(), source.as_bytes());
    while hits.len() - start <= MAX_HITS_PER_RULE {
        let Some(found) = matches.next() else { break };
        if let Some(hit) = hit_from_match(names, found.captures(), entry.rule, source) {
            hits.push(hit);
        }
    }
    let over_hit_cap = hits.len() - start > MAX_HITS_PER_RULE;
    hits.truncate(start + MAX_HITS_PER_RULE);
    over_hit_cap || cursor.did_exceed_match_limit()
}

fn langs_for_key(key: &str) -> Vec<Lang> {
    ALL_LANGS
        .iter()
        .copied()
        .filter(|lang| lang.config_key() == key)
        .collect()
}

fn compile_query(lang: Lang, rule: &CustomRuleSpec) -> Result<Query, ConfigError> {
    let language = spec(lang).language.clone();
    let query = Query::new(&language, &rule.query).map_err(|error| {
        custom_error(
            rule,
            &format!(
                "query error {:?} at row {} column {}: {}",
                error.kind, error.row, error.column, error.message
            ),
        )
    })?;
    let names = query.capture_names();
    validate_shape(&query, &rule.query, rule)?;
    let placeholders = message_placeholders(&rule.message)
        .map_err(|error| custom_error(rule, &error.to_string()))?;
    for placeholder in placeholders {
        if !names.contains(&placeholder.as_str()) {
            return Err(custom_error(
                rule,
                &format!("message placeholder {{{placeholder}}} names no capture in the query"),
            ));
        }
    }
    Ok(query)
}

#[derive(Default)]
struct Shape {
    matches: usize,
    predicates: Vec<String>,
}

fn validate_shape(query: &Query, text: &str, rule: &CustomRuleSpec) -> Result<(), ConfigError> {
    for index in 0..query.pattern_count() {
        let start = query.start_byte_for_pattern(index);
        let end = query.end_byte_for_pattern(index);
        let Some(slice) = text.get(start..end) else {
            continue;
        };
        let shape = scan(slice);
        if let Some(operator) = shape
            .predicates
            .iter()
            .find(|operator| !SUPPORTED_PREDICATES.contains(&operator.as_str()))
        {
            return Err(custom_error(
                rule,
                &format!(
                    "pattern {} uses the unsupported predicate #{operator}; supported predicates are {}",
                    index + 1,
                    SUPPORTED_PREDICATES.join(", ")
                ),
            ));
        }
        match shape.matches {
            1 => {}
            0 => {
                return Err(custom_error(
                    rule,
                    &format!(
                        "pattern {} captures no @match; every pattern needs exactly one location capture",
                        index + 1
                    ),
                ));
            }
            count => {
                return Err(custom_error(
                    rule,
                    &format!(
                        "pattern {} captures @match {count} times; every pattern needs exactly one location capture",
                        index + 1
                    ),
                ));
            }
        }
    }
    Ok(())
}

/// Count `@match` captures outside predicate forms and collect predicate operators.
///
/// A capture referenced by a predicate is not a location capture, so the scan
/// tracks the outermost `(#...)` form and ignores captures inside it. Strings
/// and `;` comments are skipped so a query literal never looks like syntax.
fn scan(text: &str) -> Shape {
    let bytes = text.as_bytes();
    let mut shape = Shape::default();
    let mut depth = 0usize;
    let mut predicate_at: Option<usize> = None;
    let mut index = 0usize;
    while index < bytes.len() {
        match bytes[index] {
            b';' => {
                while index < bytes.len() && bytes[index] != b'\n' {
                    index += 1;
                }
            }
            b'"' => {
                index += 1;
                while index < bytes.len() {
                    if bytes[index] == b'\\' {
                        index += 2;
                        continue;
                    }
                    if bytes[index] == b'"' {
                        index += 1;
                        break;
                    }
                    index += 1;
                }
            }
            b'(' => {
                depth += 1;
                if predicate_at.is_none() {
                    let mut next = index + 1;
                    while next < bytes.len() && bytes[next].is_ascii_whitespace() {
                        next += 1;
                    }
                    if next < bytes.len() && bytes[next] == b'#' {
                        predicate_at = Some(depth);
                        let word = word_at(bytes, next + 1);
                        if let Some(word) = text.get(next + 1..word) {
                            shape.predicates.push(word.to_string());
                        }
                        index = word;
                        continue;
                    }
                }
                index += 1;
            }
            b')' => {
                if predicate_at == Some(depth) {
                    predicate_at = None;
                }
                depth = depth.saturating_sub(1);
                index += 1;
            }
            b'@' if predicate_at.is_none() => {
                let end = word_at(bytes, index + 1);
                if text.get(index + 1..end) == Some("match") {
                    shape.matches += 1;
                }
                index = end;
            }
            _ => index += 1,
        }
    }
    shape
}

/// Byte offset just past an identifier made of query word characters.
fn word_at(bytes: &[u8], from: usize) -> usize {
    let mut end = from;
    while end < bytes.len()
        && (bytes[end].is_ascii_alphanumeric()
            || matches!(bytes[end], b'_' | b'-' | b'.' | b'?' | b'!'))
    {
        end += 1;
    }
    end
}

fn custom_error(rule: &CustomRuleSpec, message: &str) -> ConfigError {
    ConfigError::CustomRule {
        id: rule.id.clone(),
        message: message.to_string(),
    }
}

fn hit_from_match<'s>(
    names: &[&'s str],
    captures: &[tree_sitter::QueryCapture<'_>],
    rule: u32,
    source: &'s str,
) -> Option<CustomHit<'s>> {
    let mut pos = None;
    let mut pairs = Vec::new();
    for capture in captures {
        let name = names[capture.index as usize];
        let text = slice(source, capture.node.start_byte(), capture.node.end_byte());
        if name == "match" {
            pos.get_or_insert_with(|| pos_of(capture.node));
        }
        pairs.push((name, text));
    }
    Some(CustomHit {
        rule,
        pos: pos?,
        captures: pairs,
    })
}
