use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::finding::{Finding, SourceText};
use crate::rules::meta;

#[derive(Debug, Clone, Copy)]
pub struct CommentText<'s> {
    pub start_line: u32,
    pub end_line: u32,
    /// Raw comment text including delimiters.
    pub text: &'s str,
    /// Opening delimiter of the enclosing block comment when `text` is a
    /// split segment that no longer starts with it (TLA+ cuts a block
    /// comment around each embedded PlusCal algorithm). `None` derives
    /// the delimiter from `text`, as before.
    pub enclosing: Option<&'static str>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Suppression {
    pub start_line: u32,
    pub end_line: u32,
    pub file_level: bool,
    pub rules: Vec<RulePattern>,
    pub used: Vec<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum RulePattern {
    Exact(Box<str>),
    Family(Box<str>),
}

impl RulePattern {
    pub fn parse(s: &str) -> Result<RulePattern, String> {
        if let Some(family) = s.strip_suffix("/*") {
            if family.is_empty() {
                return Err(format!("empty rule family in `{s}`"));
            }
            return Ok(RulePattern::Family(family.into()));
        }
        if s.is_empty() {
            return Err("empty rule id".to_string());
        }
        Ok(RulePattern::Exact(s.into()))
    }

    pub fn matches(&self, rule_id: &str) -> bool {
        match self {
            RulePattern::Exact(id) => rule_id == &**id,
            RulePattern::Family(family) => rule_id
                .strip_prefix(&**family)
                .is_some_and(|rest| rest.starts_with('/')),
        }
    }
}

pub(crate) const MARKER: &str = "sloplint-allow";
const FILE_MARKER: &str = "sloplint-allow-file";
const SUPPRESSIBLE_FAMILIES: [&str; 5] = ["complexity", "grep", "slop", "agent", "custom"];

/// `<!--` is listed only for its `-->` closer; no bundled adapter emits HTML comments.
const REASON_CLOSERS: &[(&str, &str)] = &[
    ("//", "\n"),
    ("#", "\n"),
    ("=begin", "=end"),
    ("/*", "*/"),
    ("(*", "*)"),
    ("#|", "|#"),
    ("#[", "]#"),
    ("##[", "]##"),
    ("/-", "-/"),
    ("<#", "#>"),
    ("<!--", "-->"),
];

enum Problem {
    Malformed,
    MissingReason,
    UnknownRule(String),
}

impl Problem {
    fn text(&self) -> String {
        match self {
            Problem::Malformed => "malformed syntax".to_string(),
            Problem::MissingReason => "missing reason".to_string(),
            Problem::UnknownRule(id) => format!("unknown rule {id}"),
        }
    }
}

pub fn parse_suppressions(
    text: &SourceText,
    comments: &[CommentText<'_>],
    known: &dyn Fn(&str) -> bool,
) -> (Vec<Suppression>, Vec<Finding>) {
    let mut suppressions = Vec::new();
    let mut findings = Vec::new();
    for comment in comments {
        scan_comment(text, comment, known, &mut suppressions, &mut findings);
    }
    (suppressions, findings)
}

pub fn apply(findings: &mut Vec<Finding>, suppressions: &mut [Suppression]) {
    let total_operands: usize = suppressions.iter().map(|s| s.rules.len()).sum();
    let index = Index::of(suppressions);
    let mut used = vec![false; total_operands];
    let mut dropped = vec![false; findings.len()];
    for (finding, drop) in findings.iter().zip(dropped.iter_mut()) {
        if finding.rule.starts_with("meta/") {
            continue;
        }
        *drop = index.suppresses(&finding.rule, finding.line, &mut used);
    }
    let mut drops = dropped.into_iter();
    findings.retain(|_| !drops.next().unwrap_or(false));
    let mut hits = used.into_iter();
    for suppression in suppressions.iter_mut() {
        for (index, hit) in hits.by_ref().take(suppression.rules.len()).enumerate() {
            if let Some(u) = suppression.used.get_mut(index) {
                *u |= hit;
            }
        }
    }
}

struct Index<'s> {
    exact: HashMap<&'s str, Vec<(usize, usize)>>,
    families: HashMap<&'s str, Vec<(usize, usize)>>,
    suppressions: &'s [Suppression],
}

impl<'s> Index<'s> {
    fn of(suppressions: &'s [Suppression]) -> Self {
        let mut exact: HashMap<&'s str, Vec<(usize, usize)>> = HashMap::new();
        let mut families: HashMap<&'s str, Vec<(usize, usize)>> = HashMap::new();
        let mut flat_id = 0;
        for (id, suppression) in suppressions.iter().enumerate() {
            for pattern in &suppression.rules {
                match pattern {
                    RulePattern::Exact(rule) => {
                        exact.entry(&**rule).or_default().push((id, flat_id));
                    }
                    RulePattern::Family(family) => {
                        families.entry(&**family).or_default().push((id, flat_id));
                    }
                }
                flat_id += 1;
            }
        }
        Index {
            exact,
            families,
            suppressions,
        }
    }

    fn suppresses(&self, rule: &str, line: u32, used: &mut [bool]) -> bool {
        let exact = self.exact.get(rule).into_iter().flatten();
        let families = rule
            .match_indices('/')
            .filter_map(|(at, _)| self.families.get(&rule[..at]))
            .flatten();
        let mut hit = false;
        for &(id, flat_id) in exact.chain(families) {
            if self.covers(id, line) {
                used[flat_id] = true;
                hit = true;
            }
        }
        hit
    }

    fn covers(&self, id: usize, line: u32) -> bool {
        let suppression = &self.suppressions[id];
        suppression.file_level
            || (line >= suppression.start_line && line <= suppression.end_line.saturating_add(1))
    }
}

fn is_ident_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

/// The (opener, closer) pair matching `head`, preferring the longest
/// opener: `#|` beats `#`, so a `#| comment |#` reads `|#` as its
/// closer instead of being mistaken for a `#` line comment.
fn reason_pair(head: &str) -> Option<(&'static str, &'static str)> {
    REASON_CLOSERS
        .iter()
        .filter(|(opener, _)| head.starts_with(*opener))
        .max_by_key(|(opener, _)| opener.len())
        .copied()
}

/// Closer for a split segment's enclosing block delimiter, so a trailing
/// segment validates its reason against `*)` instead of reading `*)` as
/// the reason the way a line comment would.
fn enclosing_closer(opener: &str) -> Option<&'static str> {
    REASON_CLOSERS
        .iter()
        .find(|(open, _)| *open == opener)
        .map(|(_, closer)| *closer)
}

fn payload_base(text: &str) -> usize {
    let trimmed = text.trim_start();
    let leading = text.len() - trimmed.len();
    match reason_pair(trimmed) {
        Some((opener, _)) => leading + opener.len(),
        None => leading,
    }
}

fn scan_comment(
    text: &SourceText,
    comment: &CommentText<'_>,
    known: &dyn Fn(&str) -> bool,
    suppressions: &mut Vec<Suppression>,
    findings: &mut Vec<Finding>,
) {
    let payload = comment.text;
    let closer = comment
        .enclosing
        .and_then(enclosing_closer)
        .unwrap_or_else(|| reason_closer(payload));
    let base = payload_base(payload);
    let gap_end = payload.as_bytes()[base..]
        .iter()
        .position(|&b| is_ident_byte(b))
        .map_or(payload.len(), |p| base + p);
    for (start, _) in payload.match_indices(MARKER) {
        if start > 0 && is_ident_byte(payload.as_bytes()[start - 1]) {
            continue;
        }
        let tail = &payload[start..];
        let file_level = tail.starts_with(FILE_MARKER);
        let keyword = if file_level {
            FILE_MARKER.len()
        } else {
            MARKER.len()
        };
        let rest = &tail[keyword..];
        let exact = rest
            .as_bytes()
            .first()
            .is_none_or(|&b| !is_ident_byte(b) && b != b'-');
        if !exact && start > gap_end {
            continue;
        }
        match directive(rest, known, closer) {
            Ok(rules) => {
                let used = vec![false; rules.len()];
                suppressions.push(Suppression {
                    start_line: comment.start_line,
                    end_line: comment.end_line,
                    file_level,
                    rules,
                    used,
                });
            }
            Err(problem) => findings.push(meta::invalid_suppression_finding(
                text,
                comment.start_line,
                &problem.text(),
            )),
        }
    }
}

fn directive(
    rest: &str,
    known: &dyn Fn(&str) -> bool,
    closer: &str,
) -> Result<Vec<RulePattern>, Problem> {
    let after_open = rest.strip_prefix('(').ok_or(Problem::Malformed)?;
    let close = after_open.find(')').ok_or(Problem::Malformed)?;
    let list = &after_open[..close];
    let reason = after_open[close + 1..]
        .trim_start()
        .strip_prefix(':')
        .ok_or(Problem::Malformed)?;
    if reason_until_terminator(reason, closer).trim().is_empty() {
        return Err(Problem::MissingReason);
    }
    let mut rules = Vec::new();
    for part in list.split(',') {
        let token = part.trim();
        let pattern = RulePattern::parse(token).map_err(|_| Problem::Malformed)?;
        match &pattern {
            RulePattern::Family(family) if !SUPPRESSIBLE_FAMILIES.contains(&&**family) => {
                return Err(Problem::UnknownRule(token.to_string()));
            }
            RulePattern::Exact(id) if !known(id) || id.starts_with("meta/") => {
                return Err(Problem::UnknownRule(token.to_string()));
            }
            RulePattern::Family(_) | RulePattern::Exact(_) => {}
        }
        rules.push(pattern);
    }
    Ok(rules)
}

fn reason_closer(text: &str) -> &'static str {
    let head = text.trim_start();
    reason_pair(head).map_or("\n", |(_, closer)| closer)
}

fn reason_until_terminator<'t>(text: &'t str, closer: &str) -> &'t str {
    let ends = [text.find('\n'), text.find(closer)];
    let end = ends.into_iter().flatten().min().unwrap_or(text.len());
    &text[..end]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::finding::line_starts;

    /// Independent expected `(opener, closer)` pairs, one per syntax the adapters emit. They are
    /// written out rather than read from `REASON_CLOSERS`, so a wrong production closer fails the
    /// test instead of matching itself. A line comment has no closer and ends at the newline.
    const SYNTAXES: &[(&str, &str)] = &[
        ("//", ""),
        ("#", ""),
        ("=begin", " =end"),
        ("/*", " */"),
        ("(*", " *)"),
        ("<#", " #>"),
        ("<!--", " -->"),
        ("#|", " |#"),
        ("#[", " ]#"),
        ("##[", " ]##"),
        ("/-", " -/"),
    ];

    /// Runs the parser over one comment and returns `(suppressions, findings)` counts.
    fn outcome(text: &str) -> (usize, usize) {
        let comment = CommentText {
            start_line: 1,
            end_line: 1,
            text,
            enclosing: None,
        };
        let source = SourceText {
            path: "src/lib.rs",
            source: text,
            line_starts: &line_starts(text),
        };
        let (suppressions, findings) = parse_suppressions(&source, &[comment], &|_| true);
        (suppressions.len(), findings.len())
    }

    #[test]
    fn blank_reason_is_invalid_under_every_opener() {
        for (open, close) in SYNTAXES {
            let text = format!("{open} sloplint-allow(x):   {close}");
            assert_eq!(
                outcome(&text),
                (0, 1),
                "a blank reason in `{text}` must yield one invalid directive and no suppression"
            );
        }
    }

    #[test]
    fn non_blank_reason_is_valid_under_every_opener() {
        for (open, close) in SYNTAXES {
            let text = format!("{open} sloplint-allow(x): reason{close}");
            assert_eq!(
                outcome(&text),
                (1, 0),
                "a reason in `{text}` must yield one suppression and no finding"
            );
        }
    }

    #[test]
    fn split_segment_keeps_its_enclosing_closer() {
        let segment = "\n\\* sloplint-allow(x):   *)";
        let comment = CommentText {
            start_line: 7,
            end_line: 8,
            text: segment,
            enclosing: Some("(*"),
        };
        let source = SourceText {
            path: "src/lib.rs",
            source: segment,
            line_starts: &line_starts(segment),
        };
        let (suppressions, findings) = parse_suppressions(&source, &[comment], &|_| true);
        assert_eq!(
            (suppressions.len(), findings.len()),
            (0, 1),
            "a blank reason before `*)` stays invalid on a split segment"
        );
    }

    #[test]
    fn split_segment_honors_a_real_reason() {
        let segment = "\n\\* sloplint-allow(x): narrow tail";
        let comment = CommentText {
            start_line: 7,
            end_line: 8,
            text: segment,
            enclosing: Some("(*"),
        };
        let source = SourceText {
            path: "src/lib.rs",
            source: segment,
            line_starts: &line_starts(segment),
        };
        let (suppressions, findings) = parse_suppressions(&source, &[comment], &|_| true);
        assert_eq!(
            (suppressions.len(), findings.len()),
            (1, 0),
            "a reason on a split segment still suppresses"
        );
    }

    #[test]
    fn line_comment_keeps_a_foreign_closer_inside_its_reason() {
        for text in [
            "// sloplint-allow(x): */",
            "// sloplint-allow(x): -->",
            "// sloplint-allow(x): #>",
            "# sloplint-allow(x): *)",
            "# sloplint-allow(x): -->",
        ] {
            assert_eq!(
                outcome(text),
                (1, 0),
                "`{text}`: a line comment's reason runs to the newline, so a foreign closer is reason text"
            );
        }
    }

    #[test]
    fn block_comment_ignores_a_closer_of_another_syntax() {
        assert_eq!(
            outcome("(* sloplint-allow(x): */ *)"),
            (1, 0),
            "an OCaml comment closes at `*)`; `*/` inside its reason is reason text"
        );
        assert_eq!(
            outcome("/* sloplint-allow(x): *) */"),
            (1, 0),
            "a C comment closes at `*/`; `*)` inside its reason is reason text"
        );
    }

    #[test]
    fn block_comment_reason_ends_at_its_line() {
        assert_eq!(
            outcome("/* sloplint-allow(x):\n  reason */"),
            (0, 1),
            "a block comment's reason ends at the newline, so this one is blank"
        );
    }

    #[test]
    fn nested_block_comments_keep_their_reason_rules() {
        assert_eq!(
            outcome("/* outer /* inner */ sloplint-allow(x): reason */"),
            (1, 0),
            "a directive after a nested comment with a reason is valid"
        );
        assert_eq!(
            outcome("(* outer (* inner *) sloplint-allow(x): *)"),
            (0, 1),
            "a directive after a nested comment with a blank reason is invalid"
        );
    }

    #[test]
    fn mid_token_marker_is_ignored_entirely() {
        for text in [
            "// xsloplint-allow(x): reason",
            "// foosloplint-allow(x): reason",
            "# _sloplint-allow(x): reason",
            "/* xsloplint-allow-file(x): reason */",
        ] {
            assert_eq!(
                outcome(text),
                (0, 0),
                "`{text}`: a marker preceded by an identifier char is prose, not a directive"
            );
        }
    }

    #[test]
    fn boundary_marker_is_honored_mid_comment() {
        assert_eq!(
            outcome("// see sloplint-allow(x): reason"),
            (1, 0),
            "a boundary-anchored directive mid-comment still suppresses"
        );
    }

    #[test]
    fn allowlist_at_payload_start_is_invalid_but_mid_sentence_is_prose() {
        assert_eq!(
            outcome("// sloplint-allowlist"),
            (0, 1),
            "a bare `sloplint-allowlist` where a directive would start is malformed"
        );
        for text in [
            "// see the sloplint-allowlist for details",
            "// see sloplint-allowlist",
            "# see the sloplint-allowlist for details",
        ] {
            assert_eq!(
                outcome(text),
                (0, 0),
                "`{text}`: prose mentioning the marker mid-sentence must stay silent"
            );
        }
    }

    #[test]
    fn exact_keyword_mid_sentence_is_still_a_directive_attempt() {
        for text in ["// foo sloplint-allow bad", "// foo sloplint-allow(x)"] {
            assert_eq!(
                outcome(text),
                (0, 1),
                "`{text}`: an exact keyword after a boundary is validated even mid-sentence"
            );
        }
        assert_eq!(
            outcome("// see sloplint-allow(x): reason, and sloplint-allow bad"),
            (1, 1),
            "a valid directive still suppresses while a later exact-keyword typo is reported"
        );
        assert_eq!(
            outcome("// see sloplint-allowlist(x): reason"),
            (0, 0),
            "a longer word stays prose mid-sentence even with directive shape after it"
        );
    }

    #[test]
    fn later_boundary_marker_survives_earlier_mid_token_junk() {
        assert_eq!(
            outcome("// a xsloplint-allow(x): junk sloplint-allow(x): reason"),
            (1, 0),
            "scanning must continue past a mid-token occurrence to the boundary-anchored marker"
        );
        assert_eq!(
            outcome("// a xsloplint- b sloplint-allow(x): reason"),
            (1, 0),
            "a bare mid-token fragment must not hide the later directive"
        );
    }

    #[test]
    fn invalid_directives_do_not_rescan_the_file_per_finding() {
        use std::time::{Duration, Instant};

        const LINES: usize = 20_000;
        const DIRECTIVE: &str = "// sloplint-allow ghost-rule";
        let mut text = String::with_capacity(LINES * (DIRECTIVE.len() + 1));
        let comments: Vec<CommentText> = (1..=LINES)
            .map(|index| {
                let line = u32::try_from(index).expect("line fits u32");
                text.push_str(DIRECTIVE);
                text.push('\n');
                CommentText {
                    start_line: line,
                    end_line: line,
                    text: DIRECTIVE,
                    enclosing: None,
                }
            })
            .collect();
        let source = SourceText {
            path: "big.rs",
            source: &text,
            line_starts: &line_starts(&text),
        };
        let start = Instant::now();
        let (suppressions, findings) = parse_suppressions(&source, &comments, &|_| false);
        let elapsed = start.elapsed();
        assert_eq!(findings.len(), LINES, "one invalid finding per directive");
        assert!(
            suppressions.is_empty(),
            "a malformed directive must never become a suppression"
        );
        assert!(
            elapsed < Duration::from_secs(5),
            "{LINES} invalid directives took {elapsed:?}; per-finding scans are quadratic"
        );
    }

    #[test]
    fn prose_occurrences_do_not_rescan_the_leading_gap() {
        let gap = " ".repeat(1_000_000);
        let occurrences = "sloplint-allowx ".repeat(40_000);
        let text = format!("// {gap}{occurrences}");
        let comment = CommentText {
            start_line: 1,
            end_line: 1,
            text: &text,
            enclosing: None,
        };
        let source = SourceText {
            path: "src/lib.rs",
            source: &text,
            line_starts: &line_starts(&text),
        };
        let started = std::time::Instant::now();
        let (suppressions, findings) = parse_suppressions(&source, &[comment], &|_| true);
        let elapsed = started.elapsed();
        assert_eq!(
            (suppressions.len(), findings.len()),
            (0, 1),
            "the gap-anchored occurrence stays a malformed directive, the rest stay prose"
        );
        assert!(
            elapsed < std::time::Duration::from_secs(5),
            "one comment must cost one scan pass, not one pass per occurrence: {elapsed:?}"
        );
    }
}
