use std::collections::BTreeSet;

use crate::config::Strictness;
use crate::facts::{FileFacts, Function};
use crate::finding::{Confidence, Finding, Level, Severity};
use crate::lang::Lang;
use crate::role::{RolePolicy, Shift};
use crate::rules::{
    Build, EmptyOptions, Family, FileRule, Preset, RuleInfo, Settings, parse_options,
};
use crate::text::identifier_words;

const STOPWORDS: [&str; 32] = [
    "a", "an", "the", "of", "to", "for", "in", "on", "at", "by", "with", "and", "or", "is", "are",
    "be", "this", "that", "it", "its", "returns", "return", "given", "from", "into", "function",
    "method", "fn", "func", "def", "self", "cls",
];

pub(crate) const INFO: RuleInfo = RuleInfo {
    id: "slop/echo-comment",
    family: Family::Slop,
    summary: "doc comments that restate the function name",
    why: "A comment that repeats the name adds tokens and no information.",
    confidence: Confidence::Medium,
    roles: RolePolicy {
        entry: Shift::Keep,
        test: Shift::Lower1,
        support: Shift::Keep,
        bench: Shift::Lower1,
        example: Shift::Keep,
    },
    preset,
    build: Build::File(build),
};

fn preset(strictness: Strictness) -> Preset {
    let level = match strictness {
        Strictness::Minimal | Strictness::Basic => Level::Off,
        Strictness::Standard | Strictness::Strict => Level::At(Severity::Minor),
    };
    Preset {
        level,
        options: toml::Table::new(),
    }
}

fn build(options: toml::Table, _settings: &Settings) -> Result<Box<dyn FileRule>, String> {
    parse_options::<EmptyOptions>(options)?;
    Ok(Box::new(EchoComment))
}

struct EchoComment;

impl FileRule for EchoComment {
    fn check(&self, facts: &FileFacts<'_>, out: &mut Vec<Finding>) {
        for function in &facts.functions {
            if !is_echo(facts.lang, function) {
                continue;
            }
            out.push(Finding::at(
                facts,
                function.doc_pos.unwrap_or(function.pos),
                INFO.id,
                Severity::Minor,
                format!(
                    "doc comment restates the name `{}`",
                    function.name
                ),
                "delete the comment, or replace it with what the name cannot say: preconditions, errors, invariants, or why it exists".to_string(),
            ));
        }
    }
}

pub(super) fn is_echo(lang: Lang, function: &Function<'_>) -> bool {
    if matches!(lang, Lang::Tlaplus | Lang::Racket)
        || function.in_test
        || function.doc.is_empty()
        || first_ident(function.doc[0]) == Some(function.name)
    {
        return false;
    }
    let name_words = word_set([function.name]);
    let doc_words = doc_word_set(&function.doc, &name_words);
    !doc_words.is_empty() && doc_words == name_words
}

fn word_set<'a>(texts: impl IntoIterator<Item = &'a str>) -> BTreeSet<String> {
    texts
        .into_iter()
        .flat_map(identifier_words)
        .filter(|word| !STOPWORDS.contains(&word.as_str()))
        .map(|word| stem(&word))
        .collect()
}

const SHORT_LEADING_VERBS: [&str; 4] = ["adds", "gets", "sets", "uses"];

// `stem` leaves short words alone because `news` is not `new`.
// Only a leading verb is safe to shorten, and only its first occurrence.
fn doc_word_set(doc: &[&str], name_words: &BTreeSet<String>) -> BTreeSet<String> {
    let mut words = word_set(doc.iter().copied());
    let mut doc_words = doc.iter().copied().flat_map(identifier_words);
    let Some(lead) = doc_words.next() else {
        return words;
    };
    if matches!(lead.as_str(), "return" | "returns") && name_words.contains("get") {
        words.insert("get".to_string());
    } else if SHORT_LEADING_VERBS.contains(&lead.as_str())
        && let Some(verb) = lead.strip_suffix('s')
        && name_words.contains(verb)
    {
        if !doc_words.any(|word| word == lead) {
            words.remove(&lead);
        }
        words.insert(verb.to_string());
    }
    words
}

fn stem(word: &str) -> String {
    for suffix in ["ing", "ed", "s", "es"] {
        if let Some(base) = word.strip_suffix(suffix)
            && base.chars().count() >= 4
            && (suffix != "s" || (!word.ends_with("ss") && !word.ends_with("sses")))
        {
            return base.to_string();
        }
    }
    word.to_string()
}

fn first_ident(doc: &str) -> Option<&str> {
    doc.split(|c: char| !(c.is_alphanumeric() || c == '_'))
        .find(|part| !part.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::facts::{FileFacts, Function, Visibility};
    use crate::finding::line_starts;
    use crate::lang::Lang;

    fn function<'s>(name: &'s str, doc: Vec<&'s str>) -> Function<'s> {
        build_function(name, doc, false)
    }

    fn test_function<'s>(name: &'s str, doc: Vec<&'s str>) -> Function<'s> {
        build_function(name, doc, true)
    }

    fn build_function<'s>(name: &'s str, doc: Vec<&'s str>, in_test: bool) -> Function<'s> {
        Function {
            name,
            pos: crate::facts::Pos { line: 1, byte: 0 },
            doc,
            doc_pos: None,
            visibility: Visibility::Private,
            signature_forced: false,
            entry_point: false,
            in_test,
            is_overload: false,
            is_deprecated: false,
            is_decorated: false,
            is_trait_item: false,
            is_method: false,
            receiver: None,
            end_line: 1,
            has_value_return: false,
            params: Vec::new(),
            return_type: None,
            untyped_throws: false,
            missing_annotations: Vec::new(),
            cognitive: 0,
            max_depth: 0,
            body_start_byte: 0,
            end_byte: u32::MAX,
            shadow_params: Vec::new(),
            deepest_line: 0,
            sole_call: None,
        }
    }

    fn facts<'s>(source: &'s str, functions: Vec<Function<'s>>) -> FileFacts<'s> {
        FileFacts {
            lang: Lang::Rust,
            path: "src/lib.rs",
            source,
            line_starts: line_starts(source),
            line_identities: std::collections::HashMap::new(),
            role: crate::role::CodeRole::Library,
            regions: Vec::new(),
            package: String::new(),
            is_generated: false,
            line_count: 1,
            functions,
            calls: Vec::new(),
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
            field_copy_origins: std::collections::HashMap::new(),
            dynamic_symbols: Vec::new(),
            ambient: Vec::new(),
            comments: Vec::new(),
            body_comments: Vec::new(),
            type_module: None,
            barrel: None,
            has_inline_tests: false,
        }
    }

    fn flagged(rule: &EchoComment, source: &str, functions: Vec<Function<'_>>) -> usize {
        let owned = facts(source, functions);
        let mut out = Vec::new();
        rule.check(&owned, &mut out);
        out.len()
    }

    #[test]
    fn exact_restatement_flags() {
        let rule = EchoComment;
        let count = flagged(
            &rule,
            "fn process_order() {}\n",
            vec![function("process_order", vec!["Process the order."])],
        );
        assert_eq!(count, 1, "an exact restatement must flag");
    }

    #[test]
    fn one_extra_word_stays_silent() {
        let rule = EchoComment;
        let count = flagged(
            &rule,
            "fn process_order() {}\n",
            vec![function("process_order", vec!["Process the order simply."])],
        );
        assert_eq!(
            count, 0,
            "one filler word breaks set equality and must stay silent"
        );
    }

    #[test]
    fn name_prefix_sentence_stays_silent() {
        let rule = EchoComment;
        let count = flagged(
            &rule,
            "fn FormatFrame() {}\n",
            vec![function(
                "FormatFrame",
                vec!["FormatFrame formats the given frame."],
            )],
        );
        assert_eq!(
            count, 0,
            "a comment led by the function name must stay silent"
        );
    }

    #[test]
    fn test_function_stays_silent() {
        let rule = EchoComment;
        let count = flagged(
            &rule,
            "fn process_order() {}\n",
            vec![test_function("process_order", vec!["Process the order."])],
        );
        assert_eq!(count, 0, "in_test functions must stay silent");
    }

    #[test]
    fn returns_on_a_getter_flags() {
        let rule = EchoComment;
        let count = flagged(
            &rule,
            "fn get_name() {}\n",
            vec![function("get_name", vec!["Returns the name."])],
        );
        assert_eq!(count, 1, "`Returns the name.` restates `get_name`");
    }

    #[test]
    fn returns_with_more_detail_stays_silent() {
        let rule = EchoComment;
        for (name, doc) in [
            ("get_name", "Returns the display name."),
            ("get_name", "Returns the name or null."),
            ("set_name", "Returns the name."),
        ] {
            let count = flagged(&rule, "", vec![function(name, vec![doc])]);
            assert_eq!(count, 0, "`{doc}` does not restate `{name}`");
        }
    }

    #[test]
    fn short_stem_source_stays_silent() {
        let rule = EchoComment;
        let count = flagged(
            &rule,
            "fn _basic_auth_str() {}\n",
            vec![function(
                "_basic_auth_str",
                vec!["Returns a Basic Auth string."],
            )],
        );
        assert_eq!(count, 0, "string must not stem to str");
    }

    #[test]
    fn short_leading_verb_matches_its_third_person_form() {
        let rule = EchoComment;
        for (name, doc) in [
            ("getName", "/** Gets the name. */"),
            ("setName", "/**\n * Sets the name.\n */"),
            ("list_add", "Adds to the list."),
            ("runs", "Runs."),
        ] {
            let count = flagged(&rule, "", vec![function(name, vec![doc])]);
            assert_eq!(count, 1, "`{doc}` restates `{name}`");
        }
    }

    #[test]
    fn other_short_words_and_sentences_stay_silent() {
        let rule = EchoComment;
        for (name, doc) in [
            ("getLen", "Gets the lens."),
            ("addNew", "Adds news."),
            ("newFeed", "News feed."),
            ("setSize", "Sets the size of the sets."),
            ("getKeys", "Gets the key."),
            ("ha", "Has."),
            ("getName", "Sets the name."),
            ("getName", "Gets the name or null."),
        ] {
            let count = flagged(&rule, "", vec![function(name, vec![doc])]);
            assert_eq!(count, 0, "`{doc}` does not restate `{name}`");
        }
    }

    #[test]
    fn stem_suffix_cases() {
        assert_eq!(stem("parses"), "parse");
        assert_eq!(stem("string"), "string");
        assert_eq!(stem("processes"), "process");
        assert_eq!(stem("classes"), "class");
        assert_eq!(stem("class"), "class");
    }
}
