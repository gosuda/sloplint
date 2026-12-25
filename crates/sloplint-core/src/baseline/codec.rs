use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::io::{self, Write};
use std::marker::PhantomData;

use serde::de::{DeserializeSeed, Error as _, IgnoredAny, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize};

use super::{
    BASELINE_PRODUCER, Baseline, BaselineEntry, BaselineError, MAX_BASELINE_ENTRIES, SkippedEntry,
};
use crate::finding::{Finding, Severity};

thread_local! {
    static ENTRY_LIMIT: Cell<usize> = const { Cell::new(MAX_BASELINE_ENTRIES) };
}

struct LimitGuard(usize);

impl LimitGuard {
    fn set(limit: usize) -> Self {
        let prior = ENTRY_LIMIT.with(|cell| cell.replace(limit));
        Self(prior)
    }
}

impl Drop for LimitGuard {
    fn drop(&mut self) {
        ENTRY_LIMIT.with(|cell| cell.set(self.0));
    }
}

enum CappedVec<T> {
    Within(Vec<T>),
    Over(usize),
}

struct SharedCapped<'a, T> {
    remaining: &'a mut usize,
    marker: PhantomData<T>,
}

impl<'de, T: Deserialize<'de>> DeserializeSeed<'de> for SharedCapped<'_, T> {
    type Value = CappedVec<T>;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Self::Value, D::Error> {
        deserializer.deserialize_seq(self)
    }
}

impl<'de, T: Deserialize<'de>> Visitor<'de> for SharedCapped<'_, T> {
    type Value = CappedVec<T>;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a list of baseline entries")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
        let mut entries = Vec::new();
        while *self.remaining > 0 {
            let Some(entry) = seq.next_element::<T>()? else {
                return Ok(CappedVec::Within(entries));
            };
            *self.remaining -= 1;
            entries.push(entry);
        }
        let mut extra = 0usize;
        while seq.next_element::<IgnoredAny>()?.is_some() {
            extra = extra.saturating_add(1);
        }
        Ok(if extra == 0 {
            CappedVec::Within(entries)
        } else {
            CappedVec::Over(extra)
        })
    }
}

struct ParsedDocument {
    version: u32,
    producer: Option<String>,
    findings: CappedVec<BaselineEntry>,
    skipped: CappedVec<SkippedEntry>,
    limit: usize,
    retained: usize,
}

impl<'de> Deserialize<'de> for ParsedDocument {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct DocVisitor;

        impl<'de> Visitor<'de> for DocVisitor {
            type Value = ParsedDocument;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a baseline document")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let limit = ENTRY_LIMIT.with(Cell::get);
                let mut remaining = limit;
                let mut version: Option<u32> = None;
                let mut producer: Option<String> = None;
                let mut findings: Option<CappedVec<BaselineEntry>> = None;
                let mut skipped: Option<CappedVec<SkippedEntry>> = None;

                while let Some(key) = map.next_key::<std::borrow::Cow<'de, str>>()? {
                    match key.as_ref() {
                        "version" => {
                            if version.is_some() {
                                return Err(A::Error::duplicate_field("version"));
                            }
                            version = Some(map.next_value()?);
                        }
                        "producer" => {
                            if producer.is_some() {
                                return Err(A::Error::duplicate_field("producer"));
                            }
                            producer = Some(map.next_value()?);
                        }
                        "findings" => {
                            if findings.is_some() {
                                return Err(A::Error::duplicate_field("findings"));
                            }
                            findings = Some(map.next_value_seed(SharedCapped {
                                remaining: &mut remaining,
                                marker: PhantomData,
                            })?);
                        }
                        "skipped" => {
                            if skipped.is_some() {
                                return Err(A::Error::duplicate_field("skipped"));
                            }
                            skipped = Some(map.next_value_seed(SharedCapped {
                                remaining: &mut remaining,
                                marker: PhantomData,
                            })?);
                        }
                        _ => {
                            let _ = map.next_value::<IgnoredAny>()?;
                        }
                    }
                }

                let version = version.ok_or_else(|| A::Error::missing_field("version"))?;
                let findings = findings.ok_or_else(|| A::Error::missing_field("findings"))?;
                let skipped = skipped.unwrap_or_else(|| CappedVec::Within(Vec::new()));
                let retained = limit.saturating_sub(remaining);
                Ok(ParsedDocument {
                    version,
                    producer,
                    findings,
                    skipped,
                    limit,
                    retained,
                })
            }
        }

        deserializer.deserialize_map(DocVisitor)
    }
}

type IdentityKey = (Box<str>, Box<str>, Option<Box<str>>, Box<str>);

pub(super) fn parse_json_with_limit(s: &str, limit: usize) -> Result<Baseline, BaselineError> {
    let (baseline, _) = parse_json_with_retained(s, limit)?;
    Ok(baseline)
}

pub(super) fn parse_json_with_retained(
    s: &str,
    limit: usize,
) -> Result<(Baseline, usize), BaselineError> {
    let _guard = LimitGuard::set(limit);
    let doc: ParsedDocument =
        sonic_rs::from_str(s).map_err(|error| BaselineError::Json(error.to_string()))?;
    if doc.version != 1 && doc.version != 2 {
        return Err(BaselineError::Version(doc.version));
    }
    if doc.version == 2
        && let Some(producer) = doc.producer.as_deref()
        && producer != BASELINE_PRODUCER
    {
        return Err(BaselineError::Json(format!(
            "unexpected baseline producer `{producer}`"
        )));
    }
    let overflow = match (&doc.findings, &doc.skipped) {
        (CappedVec::Over(a), CappedVec::Over(b)) => a.saturating_add(*b),
        (CappedVec::Over(extra), _) | (_, CappedVec::Over(extra)) => *extra,
        (CappedVec::Within(_), CappedVec::Within(_)) => 0,
    };
    if overflow > 0 {
        return Err(BaselineError::TooManyEntries {
            count: doc.limit.saturating_add(overflow),
            limit: doc.limit,
        });
    }
    let CappedVec::Within(raw_findings) = doc.findings else {
        unreachable!();
    };
    let CappedVec::Within(raw_skipped) = doc.skipped else {
        unreachable!();
    };
    let mut by_identity: BTreeMap<IdentityKey, Option<Severity>> = BTreeMap::new();
    for entry in raw_findings {
        let severity = if doc.version == 2 {
            let Some(sev) = entry.severity else {
                return Err(BaselineError::Json(
                    "version 2 baseline finding missing `severity`".to_string(),
                ));
            };
            Some(sev)
        } else {
            None
        };
        let key = (entry.path, entry.rule, entry.owner, entry.fingerprint);
        by_identity
            .entry(key)
            .and_modify(|prior| *prior = (*prior).max(severity))
            .or_insert(severity);
    }
    let entries = by_identity
        .into_iter()
        .map(|((path, rule, owner, fingerprint), severity)| BaselineEntry {
            path,
            rule,
            owner,
            fingerprint,
            severity,
        })
        .collect();
    let skipped = raw_skipped.into_iter().collect();
    Ok((
        Baseline {
            version: doc.version,
            entries,
            skipped,
        },
        doc.retained,
    ))
}

pub(super) fn build_with_limit(
    findings: &[Finding],
    skipped: &[SkippedEntry],
    version: u32,
    limit: usize,
) -> Result<Baseline, BaselineError> {
    if version != 1 && version != 2 {
        return Err(BaselineError::Version(version));
    }
    let mut by_identity: BTreeMap<IdentityKey, Option<Severity>> = BTreeMap::new();
    for finding in findings {
        let severity = (version == 2).then_some(finding.severity);
        let probe = (
            finding.path.clone(),
            finding.rule.clone(),
            finding.owner.clone(),
            finding.fingerprint.clone(),
        );
        if let Some(existing) = by_identity.get_mut(&probe) {
            *existing = (*existing).max(severity);
            continue;
        }
        if by_identity.len() >= limit {
            return Err(BaselineError::TooManyEntries {
                count: limit.saturating_add(1),
                limit,
            });
        }
        by_identity.insert(probe, severity);
    }
    let mut skipped_set: BTreeSet<SkippedEntry> = BTreeSet::new();
    for item in skipped {
        if skipped_set.contains(item) {
            continue;
        }
        if by_identity.len().saturating_add(skipped_set.len()) >= limit {
            return Err(BaselineError::TooManyEntries {
                count: limit.saturating_add(1),
                limit,
            });
        }
        skipped_set.insert(item.clone());
    }
    let entries = by_identity
        .into_iter()
        .map(|((path, rule, owner, fingerprint), severity)| BaselineEntry {
            path,
            rule,
            owner,
            fingerprint,
            severity,
        })
        .collect();
    Ok(Baseline {
        version,
        entries,
        skipped: skipped_set,
    })
}

pub(super) fn stream_json<W: Write>(baseline: &Baseline, mut out: W) -> io::Result<()> {
    writeln!(out, "{{")?;
    writeln!(out, "  \"version\": {},", baseline.version)?;
    if baseline.version >= 2 {
        let producer = sonic_rs::to_string(BASELINE_PRODUCER).expect("producer serializes");
        writeln!(out, "  \"producer\": {producer},")?;
    }
    if baseline.entries.is_empty() {
        write!(out, "  \"findings\": []")?;
    } else {
        writeln!(out, "  \"findings\": [")?;
        write_indented_items(&mut out, baseline.entries.iter())?;
        write!(out, "\n  ]")?;
    }
    if !baseline.skipped.is_empty() {
        writeln!(out, ",")?;
        writeln!(out, "  \"skipped\": [")?;
        write_indented_items(&mut out, baseline.skipped.iter())?;
        write!(out, "\n  ]")?;
    }
    writeln!(out, "\n}}")
}

fn write_indented_items<'a, W, T, I>(out: &mut W, items: I) -> io::Result<()>
where
    W: Write,
    T: Serialize + 'a,
    I: Iterator<Item = &'a T>,
{
    for (index, item) in items.enumerate() {
        if index > 0 {
            writeln!(out, ",")?;
        }
        let formatted =
            sonic_rs::to_string_pretty(item).expect("baseline entry serialization cannot fail");
        for (line_index, line) in formatted.split('\n').enumerate() {
            if line_index > 0 {
                writeln!(out)?;
            }
            write!(out, "    {line}")?;
        }
    }
    Ok(())
}
