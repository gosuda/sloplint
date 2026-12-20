use std::collections::{BTreeMap, HashMap};

use super::comments;
use crate::config::Strictness;
use crate::facts::{BodyComment, FileFacts, Pos};
use crate::finding::{Confidence, Finding, Level, Severity};
use crate::role::{RolePolicy, Shift};
use crate::rules::{
    Build, EmptyOptions, Family, FileRule, Preset, RuleInfo, Settings, parse_options,
};

mod ordinal;

pub(crate) const INFO: RuleInfo = RuleInfo {
    id: "slop/step-comment",
    family: Family::Slop,
    summary: "ordered step comments inside a function body",
    why: "Step labels repeat the order of the code and can go stale when operations move.",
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
        let mut groups = comments::groups(facts).rev().peekable();
        while let Some(mut group) = groups.next() {
            let Some(function) = group.first().and_then(|comment| comment.function) else {
                continue;
            };
            let mut run = Run::default();
            run.include(group);
            while let Some(previous) = groups.next_if(|prev| adjacent(facts.source, prev, group)) {
                run.include(previous);
                group = previous;
            }
            let Some((pos, heading)) = run.single() else {
                continue;
            };
            let mut count = 1;
            for (key, rank) in heading.readings() {
                let starts = series.entry((function, key)).or_insert_with(Vec::new);
                count = count.max(prepend(starts, rank));
            }
            if count >= 2 {
                steps.insert(function, (pos, count));
            }
        }
        for (pos, count) in steps.into_values() {
            out.push(Finding::at(
                facts,
                pos,
                INFO.id,
                Severity::Minor,
                format!("function body has {count} ordered step comments"),
                "remove the ordering labels or name the operations; keep explanations of why"
                    .to_string(),
            ));
        }
    }
}

fn prepend(starts: &mut Vec<u8>, rank: u8) -> usize {
    let longer = starts.partition_point(|&start| start > rank);
    if let Some(start) = starts.get_mut(longer) {
        *start = rank;
    } else {
        starts.push(rank);
    }
    longer + 1
}

fn adjacent(source: &str, before: &[BodyComment<'_>], after: &[BodyComment<'_>]) -> bool {
    let (Some(left), Some(right)) = (before.last(), after.first()) else {
        return false;
    };
    let end = left.pos.byte as usize + left.text.len();
    left.function == right.function && source[end..right.pos.byte as usize].trim().is_empty()
}

#[derive(Default)]
struct Run<'s> {
    candidate: Option<(Pos, ordinal::Heading<'s>)>,
    headings: usize,
}

impl<'s> Run<'s> {
    fn include(&mut self, group: &[BodyComment<'s>]) {
        if group
            .first()
            .is_some_and(|c| comments::is_directive(c.text))
        {
            return;
        }
        for paragraph in group.chunk_by(|left, right| {
            left.end_line.saturating_add(1) == right.pos.line
                && comments::lines(left.text).next().is_some()
                && comments::lines(right.text).next().is_some()
        }) {
            self.paragraph(paragraph);
        }
    }

    fn paragraph(&mut self, paragraph: &[BodyComment<'s>]) {
        let lines = paragraph
            .iter()
            .flat_map(|comment| comments::lines(comment.text).map(move |line| (comment.pos, line)));
        for (index, (pos, line)) in lines.enumerate() {
            let Some(heading) = ordinal::parse(line) else {
                continue;
            };
            self.headings += 1;
            if index == 0 && !comments::protected(line) && !comments::decoration(line) {
                self.candidate = Some((pos, heading));
            }
        }
    }

    fn single(self) -> Option<(Pos, ordinal::Heading<'s>)> {
        self.candidate.filter(|_| self.headings == 1)
    }
}

pub(super) fn is_heading(text: &str) -> bool {
    ordinal::parse(text).is_some()
}
