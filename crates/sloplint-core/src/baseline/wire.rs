use std::cell::Cell;
use std::collections::BTreeSet;
use std::fmt;
use std::io::{self, Write as _};
use std::rc::Rc;

use serde::de::{IgnoredAny, MapAccess, SeqAccess, Visitor};
use serde::ser::SerializeSeq;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use sonic_rs::writer::BufferedWriter;

use crate::finding::Severity;

use super::{Baseline, BaselineEntry, BaselineError, SkippedEntry};

/// A severity value as written in a baseline document. Version 1 files predate severities, so
/// any JSON value is accepted and only the five ladder values survive into [`BaselineEntry`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RawSeverity {
    Known(Severity),
    Other,
}

macro_rules! raw_severity_other {
    ($name:ident, $ty:ty) => {
        fn $name<E>(self, _value: $ty) -> Result<Self::Value, E>
        where
            E: serde::de::Error,
        {
            Ok(RawSeverity::Other)
        }
    };
}

impl<'de> Deserialize<'de> for RawSeverity {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct RawSeverityVisitor;

        impl<'de> Visitor<'de> for RawSeverityVisitor {
            type Value = RawSeverity;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a severity value")
            }

            fn visit_str<E>(self, value: &str) -> Result<Self::Value, E>
            where
                E: serde::de::Error,
            {
                Ok(match Severity::parse(value) {
                    Some(severity) => RawSeverity::Known(severity),
                    None => RawSeverity::Other,
                })
            }

            raw_severity_other!(visit_bool, bool);
            raw_severity_other!(visit_i64, i64);
            raw_severity_other!(visit_u64, u64);
            raw_severity_other!(visit_f64, f64);

            fn visit_unit<E>(self) -> Result<Self::Value, E>
            where
                E: serde::de::Error,
            {
                Ok(RawSeverity::Other)
            }

            fn visit_none<E>(self) -> Result<Self::Value, E>
            where
                E: serde::de::Error,
            {
                Ok(RawSeverity::Other)
            }

            fn visit_seq<A>(self, mut seq: A) -> Result<Self::Value, A::Error>
            where
                A: SeqAccess<'de>,
            {
                while seq.next_element::<IgnoredAny>()?.is_some() {}
                Ok(RawSeverity::Other)
            }

            fn visit_map<A>(self, mut map: A) -> Result<Self::Value, A::Error>
            where
                A: MapAccess<'de>,
            {
                while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
                Ok(RawSeverity::Other)
            }
        }

        deserializer.deserialize_any(RawSeverityVisitor)
    }
}

/// Entry shape used while reading a baseline document; [`BaselineEntry`] is what is kept.
#[derive(Debug, Deserialize)]
struct VersionedBaselineEntry {
    path: Box<str>,
    rule: Box<str>,
    #[serde(default)]
    owner: Option<Box<str>>,
    fingerprint: Box<str>,
    #[serde(default)]
    severity: Option<RawSeverity>,
}

impl VersionedBaselineEntry {
    fn into_entry(self) -> BaselineEntry {
        BaselineEntry {
            path: self.path,
            rule: self.rule,
            owner: self.owner,
            fingerprint: self.fingerprint,
            severity: self.severity.and_then(|raw| match raw {
                RawSeverity::Known(severity) => Some(severity),
                RawSeverity::Other => None,
            }),
        }
    }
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

trait EntrySink {
    type Item;

    fn push_entry(&mut self, entry: Self::Item);
}

impl<T> EntrySink for Vec<T> {
    type Item = T;

    fn push_entry(&mut self, entry: T) {
        self.push(entry);
    }
}

impl<T: Ord> EntrySink for BTreeSet<T> {
    type Item = T;

    fn push_entry(&mut self, entry: T) {
        self.insert(entry);
    }
}

#[derive(Default)]
struct Document {
    version: Option<u32>,
    findings: Vec<VersionedBaselineEntry>,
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

struct ListSeed<'a, C> {
    entries: &'a mut C,
    remaining: &'a Cell<usize>,
    exhausted: &'a Cell<bool>,
}

impl<'de, 'a, C> serde::de::DeserializeSeed<'de> for ListSeed<'a, C>
where
    C: EntrySink,
    C::Item: Deserialize<'de>,
{
    type Value = ();

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<(), D::Error> {
        struct ListVisitor<'a, C> {
            entries: &'a mut C,
            remaining: &'a Cell<usize>,
            exhausted: &'a Cell<bool>,
        }

        impl<'de, 'a, C> Visitor<'de> for ListVisitor<'a, C>
        where
            C: EntrySink,
            C::Item: Deserialize<'de>,
        {
            type Value = ();

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a list of baseline entries")
            }

            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<(), A::Error> {
                while self.remaining.get() != 0 {
                    let Some(entry) = seq.next_element::<C::Item>()? else {
                        return Ok(());
                    };
                    self.remaining.set(self.remaining.get() - 1);
                    self.entries.push_entry(entry);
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

pub(super) fn budget_exceeded(limit: usize) -> BaselineError {
    BaselineError::TooManyEntries {
        count: limit.saturating_add(1),
        limit,
    }
}

pub(super) fn parse_within(s: &str, max_entries: usize) -> Result<Baseline, BaselineError> {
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
    let graded = match document.version.unwrap_or(0) {
        1 => false,
        2 => true,
        version => return Err(BaselineError::Version(version)),
    };
    let mut entries = BTreeSet::new();
    for raw in document.findings {
        let mut entry = raw.into_entry();
        if !graded {
            entry.severity = None;
        } else if entry.severity.is_none() {
            return Err(BaselineError::MissingSeverity);
        }
        entries.insert(entry);
    }
    Ok(Baseline {
        entries,
        skipped: document.skipped,
        graded,
    })
}

pub(super) fn write_within<W: io::Write>(
    baseline: &Baseline,
    writer: W,
    max_entries: usize,
    max_bytes: u64,
) -> Result<(), BaselineError> {
    let budget = Rc::new(EntryBudget {
        remaining: Cell::new(max_entries),
        exceeded: Cell::new(false),
    });
    let doc = BudgetedDocument {
        version: if baseline.graded { 2 } else { 1 },
        findings: Budgeted {
            entries: &baseline.entries,
            budget: Rc::clone(&budget),
        },
        skipped: Budgeted {
            entries: &baseline.skipped,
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
            count: baseline
                .entries
                .len()
                .saturating_add(baseline.skipped.len()),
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
