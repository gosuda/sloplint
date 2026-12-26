use std::borrow::Cow;
use std::cmp::Reverse;
use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use super::unique_patch_lines::{is_comment_line, is_strong_line, is_substantive, normalize_line};
use crate::config::Strictness;
use crate::facts::{FileFacts, Function, Pos};
use crate::finding::{Confidence, Finding, Level, Severity, source_column};
use crate::lang::Lang;
use crate::role::{RolePolicy, Shift, role_at, role_at_position};
use crate::rules::{Build, Family, FileRule, Preset, RuleInfo, Settings, parse_options};

const LOGOS_MIN_REPEATS: usize = 5;
const MIN_STRONG_LINES: usize = 3;
const FIX: &str =
    "fold the repeated block into a loop over a table or one helper so each edit site is unique";

pub(crate) const INFO: RuleInfo = RuleInfo {
    id: "agent/unique-patch-anchors",
    family: Family::Agent,
    summary: "identical multi-line blocks repeated across a file",
    why: "Repeated identical blocks make search-and-replace edits ambiguous.",
    confidence: Confidence::Low,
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

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Options {
    window: u32,
    min_repeats: u32,
}

struct UniquePatchAnchors {
    window: usize,
    min_repeats: usize,
}

fn preset(strictness: Strictness) -> Preset {
    let (level, window) = match strictness {
        Strictness::Minimal | Strictness::Basic | Strictness::Standard => (Level::Off, 8),
        Strictness::Strict => (Level::At(Severity::Info), 6),
    };
    let mut options = toml::Table::new();
    options.insert(
        "window".to_string(),
        toml::Value::Integer(i64::from(window)),
    );
    options.insert("min_repeats".to_string(), toml::Value::Integer(3));
    Preset { level, options }
}

fn build(options: toml::Table, _settings: &Settings) -> Result<Box<dyn FileRule>, String> {
    let parsed: Options = parse_options(options)?;
    if parsed.window < 2 {
        return Err(format!("window {} must be at least 2", parsed.window));
    }
    if parsed.min_repeats < 2 {
        return Err(format!(
            "min_repeats {} must be at least 2",
            parsed.min_repeats
        ));
    }
    Ok(Box::new(UniquePatchAnchors {
        window: usize::try_from(parsed.window).map_err(|error| error.to_string())?,
        min_repeats: usize::try_from(parsed.min_repeats).map_err(|error| error.to_string())?,
    }))
}

impl FileRule for UniquePatchAnchors {
    fn check(&self, facts: &FileFacts<'_>, out: &mut Vec<Finding>) {
        // TLA+, Quint, and Alloy repeat modeled transitions, proof steps, and
        // generated specification blocks that cannot be folded into code.
        if matches!(facts.lang, Lang::Tlaplus | Lang::Quint | Lang::Alloy) {
            return;
        }
        let min_repeats = self.effective_min_repeats(facts.lang);
        let mut segments = kept_segments(facts.source);
        mark_body_room(&mut segments, &facts.functions);
        for run in self.repeated_runs(&segments, min_repeats) {
            report(facts, &segments, &run, out);
        }
    }
}

impl UniquePatchAnchors {
    fn effective_min_repeats(&self, lang: Lang) -> usize {
        if lang == Lang::Logos {
            self.min_repeats.max(LOGOS_MIN_REPEATS)
        } else {
            self.min_repeats
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Occ {
    seg: usize,
    at: usize,
}

struct Entry<'s> {
    line: u32,
    text: Cow<'s, str>,
    strong: bool,
    substantive: bool,
    /// Kept lines of this segment, this one first, that one function body holds.
    room: usize,
}

enum Starts {
    One(Occ),
    Many(Vec<Occ>),
}

impl Starts {
    fn push(&mut self, occ: Occ) {
        match self {
            Starts::Many(occs) => occs.push(occ),
            Starts::One(first) => {
                let first = *first;
                *self = Starts::Many(vec![first, occ]);
            }
        }
    }
}

/// A repeated block: `starts` are copies of `span` kept lines, each inside one function body,
/// none overlapping another.
struct Run {
    starts: Vec<Occ>,
    span: usize,
}

impl UniquePatchAnchors {
    fn repeated_windows(&self, segments: &[Vec<Entry<'_>>]) -> HashMap<Vec<usize>, Starts> {
        let mut interned: HashMap<&str, usize> = HashMap::new();
        let mut groups: HashMap<Vec<usize>, Starts> = HashMap::new();
        let required_strong = self.window.min(MIN_STRONG_LINES);
        for (seg, entries) in segments.iter().enumerate() {
            if entries.len() < self.window {
                continue;
            }
            let ids: Vec<usize> = entries
                .iter()
                .map(|entry| {
                    let next = interned.len();
                    *interned.entry(entry.text.as_ref()).or_insert(next)
                })
                .collect();
            let mut strong = entries[..self.window]
                .iter()
                .filter(|entry| entry.strong)
                .count();
            let mut kept = entries[..self.window]
                .iter()
                .filter(|entry| entry.substantive)
                .count();
            for at in 0..=entries.len() - self.window {
                if at > 0 {
                    strong += usize::from(entries[at + self.window - 1].strong);
                    strong -= usize::from(entries[at - 1].strong);
                    kept += usize::from(entries[at + self.window - 1].substantive);
                    kept -= usize::from(entries[at - 1].substantive);
                }
                if strong < required_strong || kept == 0 {
                    continue;
                }
                groups
                    .entry(ids[at..at + self.window].to_vec())
                    .and_modify(|starts| starts.push(Occ { seg, at }))
                    .or_insert(Starts::One(Occ { seg, at }));
            }
        }
        groups
    }

    fn repeated_runs(&self, segments: &[Vec<Entry<'_>>], min_repeats: usize) -> Vec<Run> {
        let mut repeated: Vec<Vec<Occ>> = self
            .repeated_windows(segments)
            .into_values()
            .filter_map(|starts| match starts {
                Starts::Many(starts) if starts.len() >= min_repeats => Some(starts),
                _ => None,
            })
            .collect();
        for group in &mut repeated {
            group.sort_unstable();
        }
        repeated.sort_unstable_by_key(|starts| starts[0]);
        let mut runs = Vec::new();
        let mut chain = Vec::new();
        for index in 0..repeated.len() {
            if continues_run(&repeated, index) {
                continue;
            }
            chain.clear();
            chain.push(index);
            let mut current = index;
            while let Some(next) = group_starting_at(&repeated, shifted(repeated[current][0]))
                .filter(|&next| slides_into(&repeated[current], &repeated[next]))
            {
                chain.push(next);
                current = next;
            }
            // The longest block of this run that enough copies hold inside a function body, the
            // earliest on a tie. Lengthening a block only loses copies, so each offset only has
            // to beat the best length so far.
            let mut best = None;
            let mut extra = 0;
            for offset in 0..chain.len() {
                while offset + extra < chain.len() {
                    let span = self.window + extra;
                    let copies = &repeated[chain[offset]][..repeated[chain[offset + extra]].len()];
                    if body_copies(segments, copies, span).count() < min_repeats {
                        break;
                    }
                    best = Some((copies, span));
                    extra += 1;
                }
            }
            if let Some((copies, span)) = best {
                runs.push(Run {
                    starts: body_copies(segments, copies, span).collect(),
                    span,
                });
            }
        }
        runs
    }
}

fn report(facts: &FileFacts<'_>, segments: &[Vec<Entry<'_>>], run: &Run, out: &mut Vec<Finding>) {
    let starts: Vec<u32> = run
        .starts
        .iter()
        .map(|occ| segments[occ.seg][occ.at].line)
        .collect();
    let Some(least_lowered) = starts
        .iter()
        .copied()
        .min_by_key(|&line| Reverse(severity_at(facts, line)))
    else {
        return;
    };
    let lines = starts
        .iter()
        .map(u32::to_string)
        .collect::<Vec<_>>()
        .join(", ");
    let message = format!(
        "{} identical {}-line blocks (lines {lines})",
        starts.len(),
        run.span
    );
    out.push(Finding::at(
        facts,
        anchor(facts, least_lowered),
        INFO.id,
        Severity::Minor,
        message,
        FIX.to_string(),
    ));
}

fn severity_at(facts: &FileFacts<'_>, line: u32) -> Option<Severity> {
    INFO.roles
        .shift(role_at(facts.role, &facts.regions, line))
        .apply(Severity::Minor)
}

/// Where a block starting on `line` is reported: column 1, unless column 1 has another role
/// than the line's first code, as it does before an indented `#[test] fn`.
fn anchor(facts: &FileFacts<'_>, line: u32) -> Pos {
    let index = usize::try_from(line.saturating_sub(1)).unwrap_or(usize::MAX);
    let start = facts.line_starts.get(index).copied().unwrap_or(0);
    let rest = facts
        .source
        .get(usize::try_from(start).unwrap_or(usize::MAX)..)
        .unwrap_or("");
    let indent = u32::try_from(rest.len() - rest.trim_start().len()).unwrap_or(0);
    let code = Pos {
        line,
        byte: start.saturating_add(indent),
    };
    let column = source_column(&facts.line_starts, facts.source, code);
    let role_of = |column| role_at_position(facts.role, &facts.regions, line, column);
    if role_of(column) == role_of(1) {
        Pos { line, byte: 0 }
    } else {
        code
    }
}

fn shifted(occ: Occ) -> Occ {
    Occ {
        seg: occ.seg,
        at: occ.at + 1,
    }
}

fn group_starting_at(repeated: &[Vec<Occ>], target: Occ) -> Option<usize> {
    repeated
        .binary_search_by_key(&target, |starts| starts[0])
        .ok()
}

fn slides_into(earlier: &[Occ], later: &[Occ]) -> bool {
    later.len() <= earlier.len()
        && earlier
            .iter()
            .zip(later)
            .all(|(before, after)| before.seg == after.seg && before.at + 1 == after.at)
}

fn continues_run(repeated: &[Vec<Occ>], index: usize) -> bool {
    let starts = &repeated[index];
    starts[0]
        .at
        .checked_sub(1)
        .and_then(|at| {
            group_starting_at(
                repeated,
                Occ {
                    seg: starts[0].seg,
                    at,
                },
            )
        })
        .is_some_and(|earlier| slides_into(&repeated[earlier], starts))
}

/// The copies, in `(seg, at)` order, whose `span` kept lines sit inside one function body and
/// overlap no earlier accepted copy.
fn body_copies(
    segments: &[Vec<Entry<'_>>],
    starts: &[Occ],
    span: usize,
) -> impl Iterator<Item = Occ> {
    let mut free = Occ { seg: 0, at: 0 };
    starts.iter().copied().filter(move |&occ| {
        let accepted = occ >= free && span <= segments[occ.seg][occ.at].room;
        if accepted {
            free = Occ {
                seg: occ.seg,
                at: occ.at + span,
            };
        }
        accepted
    })
}

fn mark_body_room(segments: &mut [Vec<Entry<'_>>], functions: &[Function<'_>]) {
    let mut bodies: Vec<(u32, u32)> = functions
        .iter()
        .map(|function| (function.pos.line, function.end_line))
        .collect();
    bodies.sort_unstable();
    let mut bodies = bodies.into_iter().peekable();
    // Segments hold ascending lines, so one sweep finds how far the bodies open at a line reach.
    let mut reach = 0;
    for entries in segments {
        for at in 0..entries.len() {
            let line = entries[at].line;
            while let Some((_, end)) = bodies.next_if(|&(first, _)| first <= line) {
                reach = reach.max(end);
            }
            entries[at].room = entries[at..].partition_point(|entry| entry.line <= reach);
        }
    }
}

fn kept_segments(source: &str) -> Vec<Vec<Entry<'_>>> {
    let mut segments = vec![Vec::new()];
    for (index, line) in source.lines().enumerate() {
        let normalized = normalize_line(line);
        if normalized.is_empty() {
            segments.push(Vec::new());
            continue;
        }
        if is_comment_line(&normalized) {
            continue;
        }
        let number = u32::try_from(index + 1).unwrap_or(u32::MAX);
        let strong = is_strong_line(&normalized);
        let substantive = is_substantive(&normalized);
        if let Some(segment) = segments.last_mut() {
            segment.push(Entry {
                line: number,
                text: normalized,
                strong,
                substantive,
                room: 0,
            });
        }
    }
    segments
}

#[cfg(test)]
#[path = "unique_patch_anchors_tests.rs"]
mod tests;
