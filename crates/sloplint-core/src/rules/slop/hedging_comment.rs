use super::{comments, step_comment};
use crate::facts::FileFacts;
use crate::finding::{Finding, Severity};
use crate::rules::{Build, EmptyOptions, FileRule, RuleInfo, Settings, parse_options};

pub(crate) const INFO: RuleInfo = RuleInfo {
    id: "slop/hedging-comment",
    summary: "comments that say the author is unsure the code works",
    why: "A guess left in a comment hands the unverified part to the next reader.",
    build: Build::File(build),
    ..step_comment::INFO
};

fn build(options: toml::Table, _settings: &Settings) -> Result<Box<dyn FileRule>, String> {
    parse_options::<EmptyOptions>(options)?;
    Ok(Box::new(HedgingComment))
}

struct HedgingComment;

impl FileRule for HedgingComment {
    fn check(&self, facts: &FileFacts<'_>, out: &mut Vec<Finding>) {
        for group in comments::groups(facts) {
            if comments::is_directive(group[0].text) {
                continue;
            }
            let hedge = group
                .iter()
                .find(|comment| comment.text.lines().any(hedges));
            if let Some(comment) = hedge {
                out.push(Finding::at(
                    facts,
                    comment.pos,
                    INFO.id,
                    Severity::Info,
                    "comment guesses that the code works".to_owned(),
                    "verify the behavior, then state it or remove the comment".to_owned(),
                ));
            }
        }
    }
}

fn hedges(line: &str) -> bool {
    const PHRASES: &[&[&str]] = &[
        &["this", "should", "work"],
        &["should", "work", "fine"],
        &["should", "work", "now"],
        &["hopefully", "this"],
        &["hopefully", "works"],
        &["seems", "to", "work"],
        &["not", "sure", "if", "this"],
        &["not", "sure", "why", "this", "works"],
        &["might", "be", "a", "better", "way"],
        &["may", "be", "a", "better", "way"],
        &["adjust", "as", "needed"],
    ];
    if line.contains(['`', '"']) {
        return false;
    }
    let words: Vec<_> = line
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect();
    PHRASES.iter().any(|phrase| {
        words
            .windows(phrase.len())
            .enumerate()
            .any(|(start, window)| {
                let described = start
                    .checked_sub(1)
                    .is_some_and(|before| words[before].eq_ignore_ascii_case("how"));
                !described
                    && window
                        .iter()
                        .zip(*phrase)
                        .all(|(word, expected)| word.eq_ignore_ascii_case(expected))
            })
    })
}
