use std::ops::Range;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use sloplint_core::finding::Level;
use sloplint_core::lang::Lang;
use sloplint_core::rules::custom::{CustomPaths, custom_level, message_placeholders};
use sloplint_core::{Config, ConfigError, CustomHit, CustomRuleSpec};
use tree_sitter::{CaptureQuantifier, Query, QueryCursor, StreamingIterator, Tree};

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
    started: AtomicUsize,
}

struct CompiledQuery {
    /// Position in `custom_rules`, so hits keep naming their rule when others are off.
    rule: u32,
    id: Box<str>,
    paths: Arc<CustomPaths>,
    query: Query,
}

pub(crate) struct CustomHits<'s> {
    pub(crate) hits: Vec<CustomHit<'s>>,
    pub(crate) capped: Vec<&'s str>,
}

impl CustomRules {
    /// Every rule in `specs`, each limited to its `include` and `exclude` paths.
    pub fn compile(specs: &[CustomRuleSpec]) -> Result<CustomRules, ConfigError> {
        Self::build(specs, |_| true)
    }

    /// The rules of a configured run: every query is validated, and one the
    /// config turns off never starts.
    pub fn from_config(config: &Config) -> Result<CustomRules, ConfigError> {
        Self::build(&config.custom_rules, |rule| {
            custom_level(config, rule) != Level::Off
        })
    }

    fn build(
        specs: &[CustomRuleSpec],
        enabled: impl Fn(&CustomRuleSpec) -> bool,
    ) -> Result<CustomRules, ConfigError> {
        let mut entries = Vec::new();
        for (index, rule) in specs.iter().enumerate() {
            let (langs, name_grammar) = resolve_grammars(rule)?;
            let paths = Arc::new(CustomPaths::new(index, rule)?);
            for lang in langs {
                let query = compile_query(lang, rule, name_grammar)?;
                if enabled(rule) {
                    entries.push((
                        lang,
                        CompiledQuery {
                            rule: narrow(index),
                            id: rule.id.as_str().into(),
                            paths: Arc::clone(&paths),
                            query,
                        },
                    ));
                }
            }
        }
        Ok(CustomRules {
            entries,
            started: AtomicUsize::new(0),
        })
    }

    pub fn query_starts(&self) -> usize {
        self.started.load(Ordering::Relaxed)
    }

    pub fn reset_query_starts(&self) {
        self.started.store(0, Ordering::Relaxed);
    }

    pub(crate) fn run<'s>(
        &'s self,
        tree: &Tree,
        source: &'s str,
        lang: Lang,
        synthetic: &[Range<usize>],
        path: &str,
    ) -> CustomHits<'s> {
        let mut hits = Vec::new();
        let mut capped = Vec::new();
        for (entry_lang, entry) in &self.entries {
            if *entry_lang == lang && entry.paths.admits(path) {
                self.started.fetch_add(1, Ordering::Relaxed);
                if capped_hits(entry, tree, source, synthetic, &mut hits) {
                    capped.push(&*entry.id);
                }
            }
        }
        CustomHits { hits, capped }
    }
}

fn resolve_grammars(rule: &CustomRuleSpec) -> Result<(Vec<Lang>, bool), ConfigError> {
    if let Some(grammar) = &rule.grammar {
        let Some(target) = Lang::from_grammar_key(grammar) else {
            return Err(custom_error(rule, &format!("unknown grammar `{grammar}`")));
        };
        if target.config_key() != rule.language {
            let valid: Vec<&str> = Lang::grammars_for_config_key(&rule.language)
                .iter()
                .map(|lang| lang.grammar_key())
                .collect();
            return Err(custom_error(
                rule,
                &format!(
                    "grammar `{grammar}` is incompatible with language `{}` (expected {})",
                    rule.language,
                    valid.join(" or ")
                ),
            ));
        }
        return Ok((vec![target], true));
    }
    let langs = Lang::grammars_for_config_key(&rule.language);
    if langs.is_empty() {
        return Err(ConfigError::UnknownLanguage {
            value: rule.language.clone(),
        });
    }
    Ok((langs.to_vec(), langs.len() > 1))
}

fn capped_hits<'s>(
    entry: &'s CompiledQuery,
    tree: &Tree,
    source: &'s str,
    synthetic: &[Range<usize>],
    hits: &mut Vec<CustomHit<'s>>,
) -> bool {
    let names = entry.query.capture_names();
    let start = hits.len();
    let mut cursor = QueryCursor::new();
    cursor.set_match_limit(MATCH_LIMIT);
    let mut matches = cursor.matches(&entry.query, tree.root_node(), source.as_bytes());
    while hits.len() - start <= MAX_HITS_PER_RULE {
        let Some(found) = matches.next() else { break };
        if !synthetic.is_empty() && touches_synthetic_identifier(found.captures(), synthetic) {
            continue;
        }
        if let Some(hit) = hit_from_match(names, found.captures(), entry.rule, source) {
            hits.push(hit);
        }
    }
    let over_hit_cap = hits.len() - start > MAX_HITS_PER_RULE;
    hits.truncate(start + MAX_HITS_PER_RULE);
    over_hit_cap || cursor.did_exceed_match_limit()
}

fn touches_synthetic_identifier(
    captures: &[tree_sitter::QueryCapture<'_>],
    synthetic: &[Range<usize>],
) -> bool {
    captures.iter().any(|capture| {
        capture.node.kind() == "identifier" && synthetic.contains(&capture.node.byte_range())
    })
}

fn compile_query(
    lang: Lang,
    rule: &CustomRuleSpec,
    name_grammar: bool,
) -> Result<Query, ConfigError> {
    let language = spec(lang).language.clone();
    let query = Query::new(&language, &rule.query).map_err(|error| {
        let detail = if name_grammar {
            format!(
                "query error {:?} in grammar `{}` at row {} column {}: {}",
                error.kind,
                lang.grammar_key(),
                error.row,
                error.column,
                error.message
            )
        } else {
            format!(
                "query error {:?} at row {} column {}: {}",
                error.kind, error.row, error.column, error.message
            )
        };
        custom_error(rule, &detail)
    })?;
    let names = query.capture_names();
    validate_shape(&query, rule)?;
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

struct PatternScan {
    match_captures: usize,
    quantified: bool,
}

fn pattern_source<'s>(query: &Query, rule: &'s CustomRuleSpec, index: usize) -> &'s str {
    let start = query.start_byte_for_pattern(index);
    let end = query.end_byte_for_pattern(index);
    rule.query.get(start..end).unwrap_or("")
}

fn scan_pattern(text: &str) -> PatternScan {
    let bytes = text.as_bytes();
    let mut scan = PatternScan {
        match_captures: 0,
        quantified: false,
    };
    let mut at = 0;
    while at < bytes.len() {
        match bytes[at] {
            b';' => at = skip_comment(bytes, at),
            b'"' => at = skip_string(bytes, at),
            b'(' => {
                let next = after_trivia(bytes, at + 1);
                if next < bytes.len() && bytes[next] == b'#' {
                    at = skip_parentheses(bytes, at);
                } else {
                    at += 1;
                }
            }
            b'@' => {
                let end = capture_end(bytes, at + 1);
                if &bytes[at + 1..end] == b"match" {
                    scan.match_captures += 1;
                }
                at = end;
            }
            b'+' | b'*' | b'?' => {
                scan.quantified = true;
                at += 1;
            }
            _ => at += 1,
        }
    }
    scan
}

fn skip_comment(bytes: &[u8], mut at: usize) -> usize {
    while at < bytes.len() && bytes[at] != b'\n' {
        at += 1;
    }
    at
}

fn skip_string(bytes: &[u8], mut at: usize) -> usize {
    at += 1;
    while at < bytes.len() {
        match bytes[at] {
            b'\\' => at += 2,
            b'"' => return at + 1,
            _ => at += 1,
        }
    }
    bytes.len()
}

fn after_trivia(bytes: &[u8], mut at: usize) -> usize {
    loop {
        while at < bytes.len() && bytes[at].is_ascii_whitespace() {
            at += 1;
        }
        if at < bytes.len() && bytes[at] == b';' {
            at = skip_comment(bytes, at);
        } else {
            return at;
        }
    }
}

fn skip_parentheses(bytes: &[u8], mut at: usize) -> usize {
    let mut depth = 0usize;
    while at < bytes.len() {
        match bytes[at] {
            b';' => at = skip_comment(bytes, at),
            b'"' => at = skip_string(bytes, at),
            b'(' => {
                depth += 1;
                at += 1;
            }
            b')' => {
                depth = depth.saturating_sub(1);
                at += 1;
                if depth == 0 {
                    return at;
                }
            }
            _ => at += 1,
        }
    }
    bytes.len()
}

fn capture_end(bytes: &[u8], mut at: usize) -> usize {
    while at < bytes.len()
        && (bytes[at].is_ascii_alphanumeric()
            || bytes[at] >= 0x80
            || matches!(bytes[at], b'_' | b'-' | b'.'))
    {
        at += 1;
    }
    at
}

fn validate_shape(query: &Query, rule: &CustomRuleSpec) -> Result<(), ConfigError> {
    if query.pattern_count() == 0 {
        return Err(custom_error(
            rule,
            "query has no patterns; every pattern needs exactly one location capture",
        ));
    }
    let match_index = query.capture_index_for_name("match");
    for index in 0..query.pattern_count() {
        if let Some(predicate) = query.general_predicates(index).first() {
            let operator = &*predicate.operator;
            return Err(custom_error(
                rule,
                &format!(
                    "pattern {} uses the unsupported predicate #{operator}; supported predicates are {}",
                    index + 1,
                    SUPPORTED_PREDICATES.join(", ")
                ),
            ));
        }
        let quantifier = match_index
            .and_then(|capture| {
                query
                    .capture_quantifiers(index)
                    .get(capture as usize)
                    .copied()
            })
            .unwrap_or(CaptureQuantifier::Zero);
        match quantifier {
            CaptureQuantifier::One => {}
            CaptureQuantifier::Zero => {
                return Err(custom_error(
                    rule,
                    &format!(
                        "pattern {} captures no @match; every pattern needs exactly one location capture",
                        index + 1
                    ),
                ));
            }
            CaptureQuantifier::ZeroOrOne
            | CaptureQuantifier::ZeroOrMore
            | CaptureQuantifier::OneOrMore => {
                let times = match quantifier {
                    CaptureQuantifier::ZeroOrOne => "zero or one".to_string(),
                    CaptureQuantifier::ZeroOrMore => "zero or more".to_string(),
                    CaptureQuantifier::OneOrMore => {
                        let scan = scan_pattern(pattern_source(query, rule, index));
                        if scan.match_captures > 1 && !scan.quantified {
                            scan.match_captures.to_string()
                        } else {
                            "one or more".to_string()
                        }
                    }
                    CaptureQuantifier::Zero | CaptureQuantifier::One => unreachable!(),
                };
                return Err(custom_error(
                    rule,
                    &format!(
                        "pattern {} captures @match {times} times; every pattern needs exactly one location capture",
                        index + 1
                    ),
                ));
            }
        }
    }
    Ok(())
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

#[cfg(test)]
mod tests {
    use sloplint_core::config::parse_config;
    use sloplint_core::lang::Lang;

    use super::CustomRules;
    use crate::{FileInput, Parsers, analyze};

    const SOURCE: &str = "fn main() {}\n";

    fn rule(id: &str, extra: &str) -> String {
        format!(
            "[[custom_rules]]\nid = \"{id}\"\nlanguage = \"rust\"\nseverity = \"minor\"\nmessage = \"fn\"\nwhy = \"w\"\nfix = \"f\"\nquery = \"(function_item) @match\"\n{extra}"
        )
    }

    #[test]
    fn path_filter_and_off_level_keep_a_query_from_starting() {
        let ineligible = [
            rule("custom/off", ""),
            rule("custom/outside", "include = [\"support/**\"]\n"),
            rule("custom/excluded", "exclude = [\"src/**\"]\n"),
        ];
        let included = rule("custom/inside", "include = [\"src/**\"]\n");
        let off = "[rules.\"custom/off\"]\nlevel = \"off\"\n";
        for included_first in [false, true] {
            let mut rules: Vec<&str> = ineligible.iter().map(String::as_str).collect();
            let position = if included_first { 0 } else { rules.len() };
            rules.insert(position, &included);
            let config = parse_config(&format!("{}{off}", rules.concat()), "sloplint.toml")
                .unwrap_or_else(|e| panic!("config: {e}"));
            let custom =
                CustomRules::from_config(&config).unwrap_or_else(|e| panic!("compile: {e}"));
            let input = FileInput {
                lang: Lang::Rust,
                path: "src/lib.rs",
                source: SOURCE,
                role: sloplint_core::role::CodeRole::Library,
            };
            custom.reset_query_starts();
            let analysis = analyze(&mut Parsers::new(), &input, &custom);
            assert_eq!(custom.query_starts(), 1, "included_first={included_first}");
            let hit_rules: Vec<u32> = analysis.custom_hits.iter().map(|hit| hit.rule).collect();
            assert_eq!(
                hit_rules,
                [position as u32],
                "a hit must name its rule's configured position"
            );
        }
    }
}
