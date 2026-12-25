use std::cell::Cell;
use std::collections::BTreeSet;
use std::fmt;
use std::io::{self, Write as _};
use std::rc::Rc;

use serde::de::{IgnoredAny, MapAccess, SeqAccess, Visitor};
use serde::ser::SerializeSeq;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use sonic_rs::writer::BufferedWriter;

use super::{Baseline, BaselineEntry, BaselineError, SkippedEntry};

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
    let entries = if !graded {
        if document
            .findings
            .iter()
            .any(|entry| entry.severity.is_some())
        {
            document
                .findings
                .into_iter()
                .map(|mut entry| {
                    entry.severity = None;
                    entry
                })
                .collect()
        } else {
            document.findings
        }
    } else {
        if document
            .findings
            .iter()
            .any(|entry| entry.severity.is_none())
        {
            return Err(BaselineError::MissingSeverity);
        }
        document.findings
    };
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
