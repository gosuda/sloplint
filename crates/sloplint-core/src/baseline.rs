mod codec;

use std::borrow::Cow;
use std::collections::hash_map::Entry;
use std::collections::{BTreeSet, HashMap};
use std::fmt::{self, Write as _};
use std::io;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::finding::{Finding, Severity, is_whitespace_normalized};

/// 2x headroom over the ~502k findings an audit of a 100k-file Go corpus produced.
pub const MAX_BASELINE_ENTRIES: usize = 1_000_000;

pub const BASELINE_PRODUCER: &str = "sloplint";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Baseline {
    pub version: u32,
    pub entries: BTreeSet<BaselineEntry>,
    pub skipped: BTreeSet<SkippedEntry>,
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
    #[error("has {count} entries, more than the limit of {limit}")]
    TooManyEntries { count: usize, limit: usize },
    #[error(
        "baseline version {0} stores no prior severities; rerun `sloplint baseline --ratchet-severity`"
    )]
    MissingSeverities(u32),
}

impl Baseline {
    pub fn from_json(s: &str) -> Result<Baseline, BaselineError> {
        Self::from_json_with_limit(s, MAX_BASELINE_ENTRIES)
    }

    pub fn from_json_with_limit(s: &str, limit: usize) -> Result<Baseline, BaselineError> {
        codec::parse_json_with_limit(s, limit)
    }

    pub fn entries_within_limit(findings: usize, skipped: usize) -> bool {
        findings <= MAX_BASELINE_ENTRIES
            && skipped <= MAX_BASELINE_ENTRIES
            && findings.saturating_add(skipped) <= MAX_BASELINE_ENTRIES
    }

    pub fn supports_severity_ratchet(&self) -> bool {
        self.version == 2 && self.entries.iter().all(|entry| entry.severity.is_some())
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
            version: 1,
            entries: BTreeSet::new(),
            skipped: BTreeSet::new(),
        }
    }

    pub fn write_json_to<W: io::Write>(&self, out: W) -> io::Result<()> {
        codec::stream_json(self, out)
    }

    pub fn to_json(&self) -> String {
        let mut bytes = Vec::new();
        self.write_json_to(&mut bytes)
            .expect("writing baseline JSON to memory cannot fail");
        String::from_utf8(bytes).expect("serialized baseline JSON is valid UTF-8")
    }

    pub fn from_findings(findings: &[Finding]) -> Baseline {
        Baseline::from_findings_and_skipped(findings, &[])
    }

    pub fn from_findings_and_skipped(findings: &[Finding], skipped: &[SkippedEntry]) -> Baseline {
        Self::from_findings_and_skipped_version(findings, skipped, 1)
    }

    pub fn from_findings_and_skipped_version(
        findings: &[Finding],
        skipped: &[SkippedEntry],
        version: u32,
    ) -> Baseline {
        let store_severity = version >= 2;
        Baseline {
            version,
            entries: findings
                .iter()
                .map(|finding| BaselineEntry {
                    path: finding.path.clone(),
                    rule: finding.rule.clone(),
                    owner: finding.owner.clone(),
                    fingerprint: finding.fingerprint.clone(),
                    severity: store_severity.then_some(finding.severity),
                })
                .collect(),
            skipped: skipped.iter().cloned().collect(),
        }
    }

    pub fn try_build_with_limit(
        findings: &[Finding],
        skipped: &[SkippedEntry],
        version: u32,
        limit: usize,
    ) -> Result<Baseline, BaselineError> {
        codec::build_with_limit(findings, skipped, version, limit)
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

    pub fn filter(
        &self,
        findings: Vec<Finding>,
        in_scope: &dyn Fn(&str) -> bool,
    ) -> (Vec<Finding>, u32, u32) {
        self.filter_with_severity(findings, in_scope, false)
    }

    pub fn filter_with_severity(
        &self,
        findings: Vec<Finding>,
        in_scope: &dyn Fn(&str) -> bool,
        ratchet_severity: bool,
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
            let position = ordered.binary_search_by(|entry| {
                (
                    &*entry.path,
                    &*entry.rule,
                    entry.owner.as_deref(),
                    &*entry.fingerprint,
                )
                    .cmp(&identity)
            });
            match position {
                Ok(index) => {
                    matched[index] = true;
                    let worsened = ratchet_severity
                        && ordered[index]
                            .severity
                            .is_some_and(|prior| finding.severity > prior);
                    if worsened {
                        kept.push(finding);
                    } else {
                        baselined += 1;
                    }
                }
                Err(_) => kept.push(finding),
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

/// An unclipped site is identified by its preview; a clipped line carries its
/// normalized full-line digest so edits past column 160 remain visible.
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
    use std::collections::BTreeSet;

    use crate::finding::{Confidence, Finding, Severity};
    use proptest::prelude::*;
    use proptest::string::string_regex;

    use super::{
        Baseline, BaselineEntry, BaselineError, MAX_BASELINE_ENTRIES, SkippedEntry, codec,
        fingerprint,
    };

    #[derive(serde::Serialize)]
    struct LegacyBaselineFile<'a> {
        version: u32,
        findings: &'a BTreeSet<BaselineEntry>,
        #[serde(skip_serializing_if = "BTreeSet::is_empty")]
        skipped: &'a BTreeSet<SkippedEntry>,
    }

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
        fn baseline_json_roundtrip_matches_exact_v1_bytes(
            findings in proptest::collection::vec(finding_strategy(), 0..10),
        ) {
            let mut findings = findings;
            findings.sort_by(|a, b| (&*a.path, a.line).cmp(&(&*b.path, b.line)));
            Baseline::assign_fingerprints(&mut findings);
            let baseline = Baseline::from_findings(&findings);
            let json = baseline.to_json();
            let mut legacy = sonic_rs::to_string_pretty(&LegacyBaselineFile {
                version: 1,
                findings: &baseline.entries,
                skipped: &baseline.skipped,
            })
            .unwrap();
            legacy.push('\n');
            prop_assert_eq!(&json, &legacy);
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

    #[test]
    fn entry_budget_counts_findings_and_skipped_together() {
        assert!(Baseline::entries_within_limit(MAX_BASELINE_ENTRIES, 0));
        assert!(Baseline::entries_within_limit(0, MAX_BASELINE_ENTRIES));
        assert!(!Baseline::entries_within_limit(MAX_BASELINE_ENTRIES, 1));
        assert!(!Baseline::entries_within_limit(1, MAX_BASELINE_ENTRIES));
        assert!(!Baseline::entries_within_limit(usize::MAX, 1));
    }

    #[test]
    fn shared_input_budget_rejects_third_entry_in_all_field_orders_without_retaining_it() {
        let f1 = r#"{"path":"a.rs","rule":"r","fingerprint":"11"}"#;
        let f2 = r#"{"path":"b.rs","rule":"r","fingerprint":"22"}"#;
        let s1 = r#"{"path":"c.rs","reason":"too large"}"#;
        let s2 = r#"{"path":"d.rs","reason":"non-utf8"}"#;
        for doc in [
            format!(r#"{{"version":1,"findings":[{f1},{f2}],"skipped":[{s1}]}}"#),
            format!(r#"{{"version":1,"skipped":[{s1}],"findings":[{f1},{f2}]}}"#),
            format!(r#"{{"version":1,"findings":[{f1}],"skipped":[{s1},{s2}]}}"#),
            format!(r#"{{"version":1,"skipped":[{s1},{s2}],"findings":[{f1}]}}"#),
        ] {
            let err = codec::parse_json_with_retained(&doc, 2)
                .expect_err("three total entries must exceed a two-entry budget");
            assert!(
                matches!(err, BaselineError::TooManyEntries { count: 3, limit: 2 }),
                "unexpected error for {doc}: {err:?}"
            );
        }
        let within = format!(r#"{{"version":1,"skipped":[{s1}],"findings":[{f1}]}}"#);
        let (parsed, retained) = codec::parse_json_with_retained(&within, 2).unwrap();
        assert_eq!(retained, 2);
        assert_eq!(parsed.entries.len() + parsed.skipped.len(), 2);
    }

    #[test]
    fn streaming_v1_output_with_escapes_and_skipped_matches_legacy_bytes() {
        let mut baseline = Baseline::empty();
        baseline.entries.insert(BaselineEntry {
            path: "dir/\"quoted\"\\file.rs".into(),
            rule: "custom/check".into(),
            owner: Some("custom/check".into()),
            fingerprint: "00112233445566778899aabbccddeeff".into(),
            severity: None,
        });
        baseline.skipped.insert(SkippedEntry {
            path: "line\nfeed.rs".into(),
            reason: "non-utf8".into(),
        });
        let streamed = baseline.to_json();
        let mut legacy = sonic_rs::to_string_pretty(&LegacyBaselineFile {
            version: 1,
            findings: &baseline.entries,
            skipped: &baseline.skipped,
        })
        .unwrap();
        legacy.push('\n');
        assert_eq!(streamed, legacy);
    }
}
