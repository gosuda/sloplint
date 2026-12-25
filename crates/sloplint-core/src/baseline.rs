use std::borrow::Cow;
use std::cell::Cell;
use std::collections::BTreeSet;
use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::fmt::{self, Write as _};
use std::io::{self, Write as _};
use std::rc::Rc;

use serde::de::{IgnoredAny, MapAccess, SeqAccess, Visitor};
use serde::ser::SerializeSeq;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use sonic_rs::writer::BufferedWriter;
use thiserror::Error;

use crate::finding::Finding;

/// 2x headroom over the ~502k findings an audit of a 100k-file Go corpus produced.
pub const MAX_BASELINE_ENTRIES: usize = 1_000_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Baseline {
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
}

#[derive(Debug, Error)]
pub enum BaselineError {
    #[error("invalid baseline JSON: {0}")]
    Json(String),
    #[error("unsupported baseline version {0}")]
    Version(u32),
    #[error("has {count} entries, more than the limit of {limit}")]
    TooManyEntries { count: usize, limit: usize },
    #[error("baseline of {bytes} bytes exceeds ceiling of {limit} bytes")]
    TooManyBytes { bytes: u64, limit: u64 },
    #[error("baseline I/O error: {0}")]
    Io(#[from] io::Error),
}

#[derive(Serialize)]
struct BudgetedDocument<'a> {
    version: u32,
    findings: Budgeted<'a, BaselineEntry>,
    #[serde(skip_serializing_if = "Budgeted::is_empty")]
    skipped: Budgeted<'a, SkippedEntry>,
}

struct Budgeted<'a, T> {
    entries: &'a BTreeSet<T>,
    budget: Rc<EntryBudget>,
}

impl<T> Budgeted<'_, T> {
    fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// One remaining count shared by both lists: every distinct entry written spends it.
struct EntryBudget {
    remaining: Cell<usize>,
    exceeded: Cell<bool>,
}

impl EntryBudget {
    fn spend(&self) -> bool {
        let left = self.remaining.get();
        if left == 0 {
            self.exceeded.set(true);
            return false;
        }
        self.remaining.set(left - 1);
        true
    }
}

impl<T: Serialize> Serialize for Budgeted<'_, T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut seq = serializer.serialize_seq(Some(self.entries.len()))?;
        for entry in self.entries {
            if !self.budget.spend() {
                return Err(serde::ser::Error::custom("baseline entry budget exceeded"));
            }
            seq.serialize_element(entry)?;
        }
        seq.end()
    }
}

/// Counts bytes against `limit` and keeps the first failure for the caller.
struct Limited<W> {
    inner: W,
    written: u64,
    limit: u64,
    overflow: Option<(u64, u64)>,
    error: Option<io::Error>,
}

impl<W: io::Write> io::Write for Limited<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if let Some((bytes, limit)) = self.overflow {
            return Err(io::Error::new(
                io::ErrorKind::FileTooLarge,
                format!("baseline of {bytes} bytes exceeds ceiling of {limit} bytes"),
            ));
        }
        let len = u64::try_from(buf.len()).unwrap_or(u64::MAX);
        if self.written.saturating_add(len) > self.limit {
            self.overflow = Some((self.written.saturating_add(len), self.limit));
            return Err(io::Error::new(
                io::ErrorKind::FileTooLarge,
                "baseline byte ceiling exceeded",
            ));
        }
        match self.inner.write(buf) {
            Ok(n) => {
                self.written += u64::try_from(n).unwrap_or(u64::MAX);
                Ok(n)
            }
            Err(source) => {
                self.error = Some(source);
                Err(io::Error::other("baseline write failed"))
            }
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

impl<W: io::Write> Limited<W> {
    fn take_failure(&mut self) -> Option<BaselineError> {
        if let Some((bytes, limit)) = self.overflow.take() {
            return Some(BaselineError::TooManyBytes { bytes, limit });
        }
        self.error.take().map(BaselineError::Io)
    }
}

#[derive(Default)]
struct Document {
    version: Option<u32>,
    findings: BTreeSet<BaselineEntry>,
    skipped: BTreeSet<SkippedEntry>,
}

enum Field {
    Version,
    Findings,
    Skipped,
    Other,
}

impl<'de> Deserialize<'de> for Field {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Field, D::Error> {
        struct FieldVisitor;

        impl<'de> Visitor<'de> for FieldVisitor {
            type Value = Field;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a baseline field name")
            }

            fn visit_str<E>(self, value: &str) -> Result<Field, E>
            where
                E: serde::de::Error,
            {
                Ok(match value {
                    "version" => Field::Version,
                    "findings" => Field::Findings,
                    "skipped" => Field::Skipped,
                    _ => Field::Other,
                })
            }

            fn visit_bytes<E>(self, value: &[u8]) -> Result<Field, E>
            where
                E: serde::de::Error,
            {
                Ok(match value {
                    b"version" => Field::Version,
                    b"findings" => Field::Findings,
                    b"skipped" => Field::Skipped,
                    _ => Field::Other,
                })
            }
        }

        deserializer.deserialize_identifier(FieldVisitor)
    }
}

struct ListSeed<'a, T> {
    entries: &'a mut BTreeSet<T>,
    remaining: &'a Cell<usize>,
    exhausted: &'a Cell<bool>,
    _marker: std::marker::PhantomData<T>,
}

impl<'de, 'a, T: Deserialize<'de> + Ord> serde::de::DeserializeSeed<'de> for ListSeed<'a, T> {
    type Value = ();

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<(), D::Error> {
        struct ListVisitor<'a, T> {
            entries: &'a mut BTreeSet<T>,
            remaining: &'a Cell<usize>,
            exhausted: &'a Cell<bool>,
            _marker: std::marker::PhantomData<T>,
        }

        impl<'de, 'a, T: Deserialize<'de> + Ord> Visitor<'de> for ListVisitor<'a, T> {
            type Value = ();

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a list of baseline entries")
            }

            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<(), A::Error> {
                while self.remaining.get() != 0 {
                    let Some(entry) = seq.next_element::<T>()? else {
                        return Ok(());
                    };
                    self.remaining.set(self.remaining.get() - 1);
                    self.entries.insert(entry);
                }
                if seq.next_element::<IgnoredAny>()?.is_none() {
                    return Ok(());
                }
                while seq.next_element::<IgnoredAny>()?.is_some() {}
                self.exhausted.set(true);
                Err(serde::de::Error::custom("too many baseline entries"))
            }
        }

        deserializer.deserialize_seq(ListVisitor {
            entries: self.entries,
            remaining: self.remaining,
            exhausted: self.exhausted,
            _marker: self._marker,
        })
    }
}

struct DocumentVisitor<'a> {
    document: &'a mut Document,
    remaining: &'a Cell<usize>,
    exhausted: &'a Cell<bool>,
}

impl<'de, 'a> Visitor<'de> for DocumentVisitor<'a> {
    type Value = ();

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a baseline document")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<(), A::Error> {
        let mut version_seen = false;
        let mut findings_seen = false;
        let mut skipped_seen = false;
        while let Some(field) = map.next_key::<Field>()? {
            match field {
                Field::Version => {
                    if version_seen {
                        return Err(serde::de::Error::duplicate_field("version"));
                    }
                    version_seen = true;
                    self.document.version = Some(map.next_value::<u32>()?);
                }
                Field::Findings => {
                    if findings_seen {
                        return Err(serde::de::Error::duplicate_field("findings"));
                    }
                    findings_seen = true;
                    map.next_value_seed(ListSeed {
                        entries: &mut self.document.findings,
                        remaining: self.remaining,
                        exhausted: self.exhausted,
                        _marker: std::marker::PhantomData,
                    })?;
                }
                Field::Skipped => {
                    if skipped_seen {
                        return Err(serde::de::Error::duplicate_field("skipped"));
                    }
                    skipped_seen = true;
                    map.next_value_seed(ListSeed {
                        entries: &mut self.document.skipped,
                        remaining: self.remaining,
                        exhausted: self.exhausted,
                        _marker: std::marker::PhantomData,
                    })?;
                }
                Field::Other => {
                    map.next_value::<IgnoredAny>()?;
                }
            }
        }
        if !version_seen {
            return Err(serde::de::Error::missing_field("version"));
        }
        if !findings_seen {
            return Err(serde::de::Error::missing_field("findings"));
        }
        Ok(())
    }
}

fn budget_exceeded(limit: usize) -> BaselineError {
    BaselineError::TooManyEntries {
        count: limit.saturating_add(1),
        limit,
    }
}

impl Baseline {
    pub fn from_json(s: &str) -> Result<Baseline, BaselineError> {
        Self::from_json_within(s, MAX_BASELINE_ENTRIES)
    }

    /// Parses a v1 document whose `findings` and `skipped` lists share one
    /// `max_entries` wire budget, refusing the document while it is read.
    pub fn from_json_within(s: &str, max_entries: usize) -> Result<Baseline, BaselineError> {
        let mut document = Document::default();
        let remaining = Cell::new(max_entries);
        let exhausted = Cell::new(false);
        let mut de = sonic_rs::Deserializer::from_str(s);
        let parsed = serde::Deserializer::deserialize_map(
            &mut de,
            DocumentVisitor {
                document: &mut document,
                remaining: &remaining,
                exhausted: &exhausted,
            },
        );
        if exhausted.get() {
            return Err(budget_exceeded(max_entries));
        }
        parsed.map_err(|error| BaselineError::Json(error.to_string()))?;
        de.end()
            .map_err(|error| BaselineError::Json(error.to_string()))?;
        let version = document.version.unwrap_or(0);
        if version != 1 {
            return Err(BaselineError::Version(version));
        }
        Ok(Baseline {
            entries: document.findings,
            skipped: document.skipped,
        })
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
        }
    }

    pub fn to_json(&self) -> String {
        self.to_json_within(MAX_BASELINE_ENTRIES, u64::MAX)
            .expect("a baseline within the entry limit serializes")
    }

    /// Renders the v1 document into a string, refusing past `max_entries`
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

    /// Streams the v1 document through `writer`, refusing past `max_entries`
    /// distinct entries or `max_bytes` bytes including the final newline.
    pub fn write_json_within<W: io::Write>(
        &self,
        writer: W,
        max_entries: usize,
        max_bytes: u64,
    ) -> Result<(), BaselineError> {
        let budget = Rc::new(EntryBudget {
            remaining: Cell::new(max_entries),
            exceeded: Cell::new(false),
        });
        let doc = BudgetedDocument {
            version: 1,
            findings: Budgeted {
                entries: &self.entries,
                budget: Rc::clone(&budget),
            },
            skipped: Budgeted {
                entries: &self.skipped,
                budget: Rc::clone(&budget),
            },
        };
        let mut limited = Limited {
            inner: writer,
            written: 0,
            limit: max_bytes,
            overflow: None,
            error: None,
        };
        let result = sonic_rs::to_writer_pretty(BufferedWriter::new(&mut limited), &doc);
        if budget.exceeded.get() {
            return Err(BaselineError::TooManyEntries {
                count: self.entries.len().saturating_add(self.skipped.len()),
                limit: max_entries,
            });
        }
        if let Some(error) = limited.take_failure() {
            return Err(error);
        }
        if let Err(source) = result {
            return Err(BaselineError::Json(source.to_string()));
        }
        if limited.write_all(b"\n").is_err() {
            return Err(limited
                .take_failure()
                .unwrap_or_else(|| BaselineError::Json("baseline write failed".to_string())));
        }
        Ok(())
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
                return Err(budget_exceeded(max_entries));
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
                normalized_context(&finding.context),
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
                    baselined += 1;
                    matched[index] = true;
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

fn is_whitespace_normalized(context: &str) -> bool {
    let mut after_space = true;
    for ch in context.chars() {
        if ch.is_whitespace() {
            if ch != ' ' || after_space {
                return false;
            }
            after_space = true;
        } else {
            after_space = false;
        }
    }
    context.is_empty() || !after_space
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
