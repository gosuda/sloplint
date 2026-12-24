use super::{comments, step_comment};
use crate::facts::FileFacts;
use crate::finding::{Finding, Severity};
use crate::rules::{Build, EmptyOptions, FileRule, RuleInfo, Settings, parse_options};

pub(crate) const INFO: RuleInfo = RuleInfo {
    id: "slop/deferral-comment",
    summary: "comments that admit the code is a temporary or simplified stand-in",
    why: "A stand-in with no tracked follow-up tends to ship as the final implementation.",
    build: Build::File(build),
    ..step_comment::INFO
};

fn build(options: toml::Table, _settings: &Settings) -> Result<Box<dyn FileRule>, String> {
    parse_options::<EmptyOptions>(options)?;
    Ok(Box::new(DeferralComment))
}

struct DeferralComment;

impl FileRule for DeferralComment {
    fn check(&self, facts: &FileFacts<'_>, out: &mut Vec<Finding>) {
        for group in comments::groups(facts) {
            if comments::is_directive(group[0].text) {
                continue;
            }
            let mut deferral = None;
            let mut tracks = false;
            let mut opens = true;
            let mut previous_end = None;
            for comment in group {
                opens |=
                    previous_end.is_some_and(|end: u32| end.saturating_add(1) < comment.pos.line);
                previous_end = Some(comment.end_line);
                for line in comment.text.lines() {
                    if !line.contains(char::is_alphanumeric) {
                        opens = true;
                        continue;
                    }
                    if deferral.is_none() && defers(line, opens) {
                        deferral = Some(comment.pos);
                    }
                    tracks |= tracked(line);
                    opens = line
                        .trim_end_matches(|c: char| {
                            c.is_whitespace()
                                || matches!(c, '*' | '/' | ')' | '-' | '#' | '>' | '|' | ']')
                        })
                        .ends_with(['.', '!', '?', ':']);
                }
            }
            let tracked = tracks;
            if let Some(pos) = deferral.filter(|_| !tracked) {
                out.push(Finding::at(
                    facts,
                    pos,
                    INFO.id,
                    Severity::Info,
                    "comment defers the real implementation".to_owned(),
                    "finish the work, or link the issue that tracks it".to_owned(),
                ));
            }
        }
    }
}

fn defers(line: &str, opens: bool) -> bool {
    const PHRASES: &[&[&str]] = &[
        &["in", "a", "real", "implementation"],
        &["in", "a", "real", "app"],
        &["in", "a", "real", "application"],
        &["in", "a", "real", "system"],
        &["in", "a", "real", "scenario"],
        &["in", "a", "real", "project"],
        &["in", "a", "production", "implementation"],
        &["in", "a", "production", "app"],
        &["in", "a", "production", "application"],
        &["in", "a", "production", "system"],
        &["is", "a", "simplified"],
        &["just", "a", "simplified"],
        &["placeholder", "implementation"],
        &["dummy", "implementation"],
        &["stub", "implementation"],
        &["temporary", "implementation"],
        &["temporary", "solution"],
        &["temporary", "hack"],
        &["quick", "and", "dirty"],
        &["replace", "this", "with"],
        &["replace", "with", "real"],
        &["replace", "with", "actual"],
    ];
    if line.contains(['`', '"']) {
        return false;
    }
    let words: Vec<_> = line
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect();
    let leads = words
        .first()
        .zip(words.get(1))
        .is_some_and(|(first, second)| {
            first.eq_ignore_ascii_case("for") && second.eq_ignore_ascii_case("now")
        });
    opens && leads
        || line.contains(". For now")
        || PHRASES.iter().any(|phrase| {
            words.windows(phrase.len()).any(|window| {
                window
                    .iter()
                    .zip(*phrase)
                    .all(|(word, expected)| word.eq_ignore_ascii_case(expected))
            })
        })
}

fn tracked(line: &str) -> bool {
    line.contains("://")
        || line
            .split(|c: char| c.is_whitespace() || matches!(c, '(' | ')' | '[' | ']' | ',' | ':'))
            .any(|token| {
                let token = token.trim_end_matches(['.', ';']);
                let number =
                    |digits: &str| !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit());
                token
                    .rsplit_once('#')
                    .is_some_and(|(_, digits)| number(digits))
                    || token.split_once('-').is_some_and(|(key, digits)| {
                        key.len() >= 2
                            && key.bytes().all(|b| b.is_ascii_uppercase())
                            && number(digits)
                    })
            })
}
