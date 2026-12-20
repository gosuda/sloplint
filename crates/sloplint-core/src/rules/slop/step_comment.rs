use std::collections::{BTreeMap, HashMap};
use std::hash::{Hash, Hasher};

use crate::config::Strictness;
use crate::facts::FileFacts;
use crate::finding::{Confidence, Finding, Level, Severity};
use crate::role::{RolePolicy, Shift};
use crate::rules::{
    Build, EmptyOptions, Family, FileRule, Preset, RuleInfo, Settings, parse_options,
};
use crate::suppress;

pub(crate) const INFO: RuleInfo = RuleInfo {
    id: "slop/step-comment",
    family: Family::Slop,
    summary: "numbered step comments inside a function body",
    why: "Adding or removing a step renumbers every later step, so a small edit touches unrelated lines.",
    confidence: Confidence::Low,
    roles: RolePolicy {
        entry: Shift::Keep,
        test: Shift::Off,
        support: Shift::Keep,
        bench: Shift::Off,
        example: Shift::Off,
    },
    preset,
    build: Build::File(build),
};

fn preset(strictness: Strictness) -> Preset {
    Preset {
        level: match strictness {
            Strictness::Minimal | Strictness::Basic | Strictness::Standard => Level::Off,
            Strictness::Strict => Level::At(Severity::Info),
        },
        options: toml::Table::new(),
    }
}

fn build(options: toml::Table, _settings: &Settings) -> Result<Box<dyn FileRule>, String> {
    parse_options::<EmptyOptions>(options)?;
    Ok(Box::new(StepComment))
}

struct StepComment;

impl FileRule for StepComment {
    fn check(&self, facts: &FileFacts<'_>, out: &mut Vec<Finding>) {
        let mut series = HashMap::new();
        let mut steps = BTreeMap::new();
        let mut comments = facts
            .body_comments
            .iter()
            .rev()
            .filter(|comment| !comment.text.contains(suppress::MARKER))
            .peekable();
        while let Some(comment) = comments.next() {
            if comments.peek().is_some_and(|previous| {
                previous.function == comment.function
                    && previous.end_line.checked_add(1) == Some(comment.pos.line)
            }) {
                continue;
            }
            let Some((label, ordinal)) = heading(comment.text) else {
                continue;
            };
            let lengths = series
                .entry((comment.function, label))
                .or_insert([0u8; 100]);
            let count = 1 + lengths[ordinal + 1..].iter().copied().max().unwrap_or(0);
            lengths[ordinal] = count;
            if count >= 2 {
                steps.insert(comment.function, (comment.pos, count));
            }
        }
        for (pos, count) in steps.into_values() {
            out.push(Finding::at(
                facts,
                pos,
                INFO.id,
                Severity::Minor,
                format!("function body has {count} numbered step comments"),
                "remove the step numbers, or extract each step into a well-named function"
                    .to_string(),
            ));
        }
    }
}

#[derive(Eq)]
struct Label<'a> {
    prefix: &'a str,
    suffix: &'a str,
}

impl PartialEq for Label<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.prefix.eq_ignore_ascii_case(other.prefix)
            && self.suffix.eq_ignore_ascii_case(other.suffix)
    }
}

impl Hash for Label<'_> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        for word in [self.prefix, self.suffix] {
            word.len().hash(state);
            for byte in word.bytes() {
                state.write_u8(byte.to_ascii_lowercase());
            }
        }
    }
}

fn heading(comment: &str) -> Option<(Label<'_>, usize)> {
    let line = comment
        .lines()
        .map(|line| line.trim_matches(|c: char| !c.is_alphanumeric()))
        .find(|line| !line.is_empty())?;
    let (prefix, after_prefix) = word(line);
    let rest = after_prefix.trim_start();
    let rest = rest.strip_prefix('#').unwrap_or(rest).trim_start();
    let digits = rest.bytes().take(3).take_while(u8::is_ascii_digit).count();
    if !(1..=2).contains(&digits) {
        return None;
    }
    let (number, after_number) = rest.split_at(digits);
    let (suffix, tail) = word(after_number);
    let title = tail.trim_start();
    let prefixed = !prefix.is_empty() && (suffix.is_empty() || after_prefix.len() == rest.len());
    let spaced_title = title.len() < tail.len() && starts_like_title(title);
    let weak_heading = prefixed && (tail.is_empty() || spaced_title);
    if weak_heading || has_delimited_title(title) {
        return Some((Label { prefix, suffix }, number.parse().ok()?));
    }
    None
}

fn starts_like_title(title: &str) -> bool {
    let mut chars = title.chars();
    chars.next().is_some_and(|first| {
        first.is_alphabetic()
            && !first.is_lowercase()
            && (!first.is_uppercase() || chars.next().is_some_and(char::is_lowercase))
    })
}

fn word(text: &str) -> (&str, &str) {
    let rest = text.trim_start_matches(char::is_alphabetic);
    text.split_at(text.len() - rest.len())
}

fn has_delimited_title(title: &str) -> bool {
    let mut chars = title.chars();
    match chars.next() {
        Some('.' | '-') if chars.as_str().starts_with(char::is_whitespace) => {}
        Some(')' | ']' | ':' | '：' | '、' | '。' | '–' | '—') => {}
        _ => return false,
    }
    chars.as_str().trim_start().starts_with(char::is_alphabetic)
}
