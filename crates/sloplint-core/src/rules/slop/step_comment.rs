use std::collections::BTreeMap;

use crate::config::Strictness;
use crate::facts::{BodyComment, FileFacts, Pos};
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
        let mut steps: BTreeMap<u32, (Pos, u32)> = BTreeMap::new();
        let mut previous: Option<&BodyComment<'_>> = None;
        for comment in &facts.body_comments {
            // A directive above the first step must not turn it into a list item.
            if comment.text.contains(suppress::MARKER) {
                continue;
            }
            // A label right under another comment is an item of a written list.
            let continues = previous.is_some_and(|p| {
                p.function == comment.function && p.end_line + 1 == comment.pos.line
            });
            previous = Some(comment);
            if continues || !is_step_label(comment.text) {
                continue;
            }
            steps.entry(comment.function).or_insert((comment.pos, 0)).1 += 1;
        }
        for (pos, count) in steps.into_values() {
            if count < 2 {
                continue;
            }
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

/// `Step 2`, `step2`, `2.` or `2)` followed by a word.
fn is_step_label(comment: &str) -> bool {
    let Some(line) = comment
        .lines()
        .map(|line| line.trim_start_matches(|c: char| !c.is_alphanumeric()))
        .find(|line| !line.is_empty())
    else {
        return false;
    };
    if let Some(head) = line.get(..4)
        && head.eq_ignore_ascii_case("step")
    {
        return line[4..]
            .trim_start()
            .starts_with(|c: char| c.is_ascii_digit());
    }
    let rest = line.trim_start_matches(|c: char| c.is_ascii_digit());
    let mut after = rest.chars();
    (1..=2).contains(&(line.len() - rest.len()))
        && matches!(after.next(), Some('.' | ')'))
        && after.next() == Some(' ')
        && after.next().is_some_and(char::is_alphabetic)
}
