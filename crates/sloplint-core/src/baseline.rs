mod wire;

use std::borrow::Cow;
use std::collections::BTreeSet;
use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::fmt::{self, Write as _};
use std::io;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::finding::{Finding, Severity, is_whitespace_normalized};

/// 2x headroom over the ~502k findings an audit of a 100k-file Go corpus produced.
pub const MAX_BASELINE_ENTRIES: usize = 1_000_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Baseline {
    pub entries: BTreeSet<BaselineEntry>,
    pub skipped: BTreeSet<SkippedEntry>,
    /// Every entry records its severity: the v2 format. A v1 baseline records none.
    pub graded: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct SkippedEntry {
    /// Repo-relative path with `/` separators.
    pub path: Box<str>,
    pub reason: Box<str>,
}

/// Identity tuple keyed for fingerprint occurrence counting.
type SeenKey<'a> = (&'a str, Option<&'a str>, &'a str, Cow<'a, str>);

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct BaselineEntry {
    /// Repo-relative path with `/` separators.
    pub path: Box<str>,
    pub rule: Box<str>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner: Option<Box<str>>,
    pub fingerprint: Box<str>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub severity: Option<Severity>,
}

#[derive(Debug, Error)]
pub enum BaselineError {
    #[error("invalid baseline JSON: {0}")]
    Json(String),
    #[error("unsupported baseline version {0}")]
    Version(u32),
    #[error("version 2 baseline has a finding without a severity")]
    MissingSeverity,
    #[error("has {count} entries, more than the limit of {limit}")]
    TooManyEntries { count: usize, limit: usize },
    #[error("baseline of {bytes} bytes exceeds ceiling of {limit} bytes")]
    TooManyBytes { bytes: u64, limit: u64 },
    #[error("baseline I/O error: {0}")]
    Io(#[from] io::Error),
}

impl Baseline {
    pub fn from_json(s: &str) -> Result<Baseline, BaselineError> {
        Self::from_json_within(s, MAX_BASELINE_ENTRIES)
    }

    /// Parses a v1 or v2 document whose `findings` and `skipped` lists share
    /// one `max_entries` wire budget, refusing the document while it is read.
    pub fn from_json_within(s: &str, max_entries: usize) -> Result<Baseline, BaselineError> {
        wire::parse_within(s, max_entries)
    }

    pub fn newly_skipped(&self, current: &[SkippedEntry]) -> Vec<SkippedEntry> {
        let known: BTreeSet<&str> = self.skipped.iter().map(|entry| &*entry.path).collect();
        let mut out: Vec<SkippedEntry> = current
            .iter()
            .filter(|entry| !known.contains(&*entry.path))
            .cloned()
            .collect();
        out.sort();
        out
    }

    pub fn empty() -> Baseline {
        Baseline {
            entries: BTreeSet::new(),
            skipped: BTreeSet::new(),
            graded: true,
        }
    }

    pub fn to_json(&self) -> String {
        self.to_json_within(MAX_BASELINE_ENTRIES, u64::MAX)
            .expect("a baseline within the entry limit serializes")
    }

    /// Renders the document into a string, refusing past `max_entries`
    /// distinct entries or `max_bytes` bytes including the final newline.
    pub fn to_json_within(
        &self,
        max_entries: usize,
        max_bytes: u64,
    ) -> Result<String, BaselineError> {
        let mut out = Vec::new();
        self.write_json_within(&mut out, max_entries, max_bytes)?;
        String::from_utf8(out).map_err(|error| BaselineError::Json(error.to_string()))
    }

    /// Streams the document through `writer`, refusing past `max_entries`
    /// distinct entries or `max_bytes` bytes including the final newline.
    pub fn write_json_within<W: io::Write>(
        &self,
        writer: W,
        max_entries: usize,
        max_bytes: u64,
    ) -> Result<(), BaselineError> {
        wire::write_within(self, writer, max_entries, max_bytes)
    }

    pub fn from_findings(findings: &[Finding]) -> Baseline {
        Baseline::from_findings_and_skipped(findings, &[])
    }

    pub fn from_findings_and_skipped(findings: &[Finding], skipped: &[SkippedEntry]) -> Baseline {
        Baseline::try_from_findings_and_skipped(findings, skipped, MAX_BASELINE_ENTRIES)
            .expect("findings within the entry limit construct a baseline")
    }

    /// Builds the sorted sets under one shared `max_entries` budget, refusing
    /// the distinct entry that would put the total past it.
    pub fn try_from_findings_and_skipped(
        findings: &[Finding],
        skipped: &[SkippedEntry],
        max_entries: usize,
    ) -> Result<Baseline, BaselineError> {
        fn insert<T: Ord + Clone>(
            set: &mut BTreeSet<T>,
            entry: T,
            total: &mut usize,
            max_entries: usize,
        ) -> Result<(), BaselineError> {
            if !set.insert(entry) {
                return Ok(());
            }
            *total += 1;
            if *total > max_entries {
                return Err(wire::budget_exceeded(max_entries));
            }
            Ok(())
        }

        let mut entries = BTreeSet::new();
        let mut skipped_set = BTreeSet::new();
        let mut total = 0usize;
        for finding in findings {
            insert(
                &mut entries,
                BaselineEntry {
                    path: finding.path.clone(),
                    rule: finding.rule.clone(),
                    owner: finding.owner.clone(),
                    fingerprint: finding.fingerprint.clone(),
                    severity: Some(finding.severity),
                },
                &mut total,
                max_entries,
            )?;
        }
        for entry in skipped {
            insert(&mut skipped_set, entry.clone(), &mut total, max_entries)?;
        }
        Ok(Baseline {
            entries,
            skipped: skipped_set,
            graded: true,
        })
    }

    /// Input must be sorted by path then line, so equal findings get ascending occurrence numbers.
    pub fn assign_fingerprints(findings: &mut [Finding]) {
        let mut assigned: Vec<Box<str>> = Vec::with_capacity(findings.len());
        let mut seen: HashMap<SeenKey<'_>, u32> = HashMap::with_capacity(findings.len());
        for finding in findings.iter() {
            let key = (
                &*finding.rule,
                finding.owner.as_deref(),
                &*finding.path,
                identity_of(finding),
            );
            assigned.push(match seen.entry(key) {
                Entry::Occupied(mut slot) => {
                    let occurrence = *slot.get();
                    *slot.get_mut() += 1;
                    fingerprint(
                        &finding.rule,
                        finding.owner.as_deref(),
                        &finding.path,
                        &slot.key().3,
                        occurrence,
                    )
                }
                Entry::Vacant(slot) => {
                    let hex = fingerprint(
                        &finding.rule,
                        finding.owner.as_deref(),
                        &finding.path,
                        &slot.key().3,
                        0,
                    );
                    slot.insert(1);
                    hex
                }
            });
        }
        drop(seen);
        for (finding, hex) in findings.iter_mut().zip(assigned) {
            finding.fingerprint = hex;
        }
    }

    /// Matches on identity alone. Returns the unmatched findings, the baselined count, and the stale count.
    pub fn filter(
        &self,
        findings: Vec<Finding>,
        in_scope: &dyn Fn(&str) -> bool,
    ) -> (Vec<Finding>, u32, u32) {
        self.partition(findings, in_scope, |_, _| false)
    }

    /// Like [`Baseline::filter`], but also returns a matched finding whose severity exceeds the recorded one.
    /// `None` when the baseline records no severities.
    pub fn filter_increases(
        &self,
        findings: Vec<Finding>,
        in_scope: &dyn Fn(&str) -> bool,
    ) -> Option<(Vec<Finding>, u32, u32)> {
        self.graded.then(|| {
            self.partition(findings, in_scope, |recorded, current| {
                recorded.is_some_and(|recorded| current > recorded)
            })
        })
    }

    fn partition(
        &self,
        findings: Vec<Finding>,
        in_scope: &dyn Fn(&str) -> bool,
        rose: impl Fn(Option<Severity>, Severity) -> bool,
    ) -> (Vec<Finding>, u32, u32) {
        let ordered: Vec<&BaselineEntry> = self.entries.iter().collect();
        let mut matched = vec![false; ordered.len()];
        let mut kept = Vec::new();
        let mut baselined = 0u32;
        for finding in findings {
            let identity = (
                &*finding.path,
                &*finding.rule,
                finding.owner.as_deref(),
                &*finding.fingerprint,
            );
            let order = |entry: &&BaselineEntry| {
                (
                    &*entry.path,
                    &*entry.rule,
                    entry.owner.as_deref(),
                    &*entry.fingerprint,
                )
                    .cmp(&identity)
            };
            let start = ordered.partition_point(|entry| order(entry).is_lt());
            let end = start + ordered[start..].partition_point(|entry| order(entry).is_eq());
            matched[start..end].fill(true);
            match ordered[start..end].last() {
                Some(highest) if !rose(highest.severity, finding.severity) => baselined += 1,
                _ => kept.push(finding),
            }
        }
        let stale = u32::try_from(
            ordered
                .iter()
                .zip(&matched)
                .filter(|(entry, hit)| !**hit && in_scope(&entry.path))
                .count(),
        )
        .unwrap_or(u32::MAX);
        (kept, baselined, stale)
    }
}

/// The preview identifies an unclipped site. A clipped line carries its own
/// normalized full-line hash, so a rename past the preview still changes the
/// fingerprint.
fn identity_of(finding: &Finding) -> Cow<'_, str> {
    if finding.identity.is_empty() {
        normalized_context(&finding.context)
    } else {
        Cow::Borrowed(&*finding.identity)
    }
}

fn normalized_context(context: &str) -> Cow<'_, str> {
    if is_whitespace_normalized(context) {
        return Cow::Borrowed(context);
    }
    let mut joined = String::with_capacity(context.len());
    for (index, word) in context.split_whitespace().enumerate() {
        if index > 0 {
            joined.push(' ');
        }
        joined.push_str(word);
    }
    Cow::Owned(joined)
}

struct HashSink<'a>(&'a mut blake3::Hasher);

impl fmt::Write for HashSink<'_> {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        self.0.update(text.as_bytes());
        Ok(())
    }
}

fn fingerprint(
    rule: &str,
    owner: Option<&str>,
    path: &str,
    normalized: &str,
    occurrence: u32,
) -> Box<str> {
    let mut hasher = blake3::Hasher::new();
    hasher.update(rule.as_bytes());
    hasher.update(&[0]);
    hasher.update(path.as_bytes());
    hasher.update(&[0]);
    hasher.update(normalized.as_bytes());
    hasher.update(&[0]);
    let _ = write!(HashSink(&mut hasher), "{occurrence}");
    if let Some(owner) = owner {
        hasher.update(owner.as_bytes());
        hasher.update(&[0]);
    }
    let hex = hasher.finalize().to_hex();
    Box::from(&hex.as_str()[..32])
}

#[cfg(test)]
mod tests {
    use crate::finding::{Confidence, Finding, Severity};
    use proptest::prelude::*;
    use proptest::string::string_regex;

    use super::{Baseline, fingerprint};

    fn finding_strategy() -> impl Strategy<Value = Finding> {
        (
            string_regex("[a-z][a-z0-9-]{0,15}").unwrap(),
            string_regex("[a-z][a-z0-9/]{0,20}").unwrap(),
            string_regex("[ -~]{0,60}").unwrap(),
            any::<u32>(),
        )
            .prop_map(|(rule, path, context, line)| Finding {
                rule: rule.into_boxed_str(),
                owner: None,
                severity: Severity::Minor,
                confidence: Confidence::Medium,
                path: path.into_boxed_str(),
                line,
                column: 1,
                message: String::new(),
                fix: String::new(),
                context: context.into_boxed_str(),
                identity: Box::from(""),
                fingerprint: Box::from(""),
                context_pending: false,
                file_wide: false,
            })
    }

    proptest! {
        #[test]
        fn fingerprint_is_deterministic(
            rule in "[a-z][a-z0-9/-]{0,20}",
            path in "[a-z][a-z0-9./]{0,20}",
            context in "[ -~]{0,80}",
            occurrence in 0u32..1000,
        ) {
            let first = fingerprint(&rule, None, &path, &context, occurrence);
            let second = fingerprint(&rule, None, &path, &context, occurrence);
            prop_assert_eq!(first, second);
        }

        #[test]
        fn fingerprint_changes_with_every_input_part(
            rule in "[a-z]{1,8}",
            path in "[a-z]{1,8}",
            context in "[ -~]{1,40}",
            occurrence in 0u32..100,
        ) {
            let base = fingerprint(&rule, None, &path, &context, occurrence);
            prop_assert_ne!(&base, &fingerprint("zz-other-rule", None, &path, &context, occurrence));
            prop_assert_ne!(&base, &fingerprint(&rule, None, "zz/other/path.rs", &context, occurrence));
            prop_assert_ne!(&base, &fingerprint(&rule, None, &path, "zz other context", occurrence));
            prop_assert_ne!(&base, &fingerprint(&rule, Some("zz-owner"), &path, &context, occurrence));
            prop_assert_ne!(&base, &fingerprint(&rule, None, &path, &context, occurrence + 1));
        }

        #[test]
        fn baseline_json_roundtrip(findings in proptest::collection::vec(finding_strategy(), 1..10)) {
            let mut findings = findings;
            findings.sort_by(|a, b| (&*a.path, a.line).cmp(&(&*b.path, b.line)));
            Baseline::assign_fingerprints(&mut findings);
            let baseline = Baseline::from_findings(&findings);
            let json = baseline.to_json();
            let reparsed = Baseline::from_json(&json).unwrap();
            prop_assert_eq!(&reparsed.entries, &baseline.entries);
            prop_assert_eq!(reparsed.to_json(), json);
        }

        #[test]
        fn baseline_filter_consumes_own_findings(
            findings in proptest::collection::vec(finding_strategy(), 1..10),
        ) {
            let count = u32::try_from(findings.len()).unwrap_or(u32::MAX);
            let mut findings = findings;
            findings.sort_by(|a, b| (&*a.path, a.line).cmp(&(&*b.path, b.line)));
            Baseline::assign_fingerprints(&mut findings);
            let baseline = Baseline::from_findings(&findings);
            let (kept, baselined, stale) = baseline.filter(findings, &|_| true);
            prop_assert!(kept.is_empty());
            prop_assert_eq!(baselined, count);
            prop_assert_eq!(stale, 0);
        }
    }
}
