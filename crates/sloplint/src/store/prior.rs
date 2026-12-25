//! A ratchet may read a document with extra fields. Replacing it would lose those fields.
//! Validate the v1 and v2 writer schemas in one pass without keeping a second set of findings.

use std::cell::Cell;
use std::fmt;
use std::marker::PhantomData;

use serde::de::value::MapAccessDeserializer;
use serde::de::{DeserializeSeed, Error, IgnoredAny, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer};
use sloplint_core::baseline::MAX_BASELINE_ENTRIES;
use sloplint_core::finding::Severity;

pub(super) fn can_replace(text: &str) -> bool {
    can_replace_within(text, MAX_BASELINE_ENTRIES)
}

/// `findings` and `skipped` share one `max_entries` wire budget, so a document
/// past the budget is refused while it is still being read.
pub(super) fn can_replace_within(text: &str, max_entries: usize) -> bool {
    let mut de = sonic_rs::Deserializer::from_str(text);
    let remaining = Cell::new(max_entries);
    let parsed = serde::Deserializer::deserialize_map(
        &mut de,
        DocumentVisitor {
            remaining: &remaining,
        },
    );
    parsed.is_ok() && de.end().is_ok()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Finding<'a> {
    #[serde(borrow, rename = "path")]
    _path: std::borrow::Cow<'a, str>,
    #[serde(borrow, rename = "rule")]
    _rule: std::borrow::Cow<'a, str>,
    #[serde(default, borrow, rename = "owner")]
    _owner: Option<std::borrow::Cow<'a, str>>,
    #[serde(borrow, rename = "fingerprint")]
    _fingerprint: std::borrow::Cow<'a, str>,
    #[serde(default)]
    severity: Option<Severity>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Skip<'a> {
    #[serde(borrow, rename = "path")]
    _path: std::borrow::Cow<'a, str>,
    #[serde(borrow, rename = "reason")]
    _reason: std::borrow::Cow<'a, str>,
}

#[derive(Default)]
struct Count {
    entries: usize,
    graded: usize,
}

trait Graded {
    fn graded(&self) -> bool;
}

impl Graded for Finding<'_> {
    fn graded(&self) -> bool {
        self.severity.is_some()
    }
}

impl Graded for Skip<'_> {
    fn graded(&self) -> bool {
        false
    }
}

enum Field {
    Version,
    Findings,
    Skipped,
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
                E: Error,
            {
                match value {
                    "version" => Ok(Field::Version),
                    "findings" => Ok(Field::Findings),
                    "skipped" => Ok(Field::Skipped),
                    _ => Err(E::unknown_field(value, FIELDS)),
                }
            }
        }

        deserializer.deserialize_identifier(FieldVisitor)
    }
}

const FIELDS: &[&str] = &["version", "findings", "skipped"];

// Serde also accepts positional arrays for derived structs. Only named fields
// identify a baseline, both at the top level and inside its two lists.
struct Object<T>(T);

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Object<T> {
    fn deserialize<D: Deserializer<'de>>(de: D) -> Result<Self, D::Error> {
        struct Named<T>(PhantomData<T>);

        impl<'de, T: Deserialize<'de>> Visitor<'de> for Named<T> {
            type Value = Object<T>;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a baseline object")
            }

            fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Self::Value, A::Error> {
                T::deserialize(MapAccessDeserializer::new(map)).map(Object)
            }
        }

        de.deserialize_map(Named(PhantomData))
    }
}

struct DocumentVisitor<'a> {
    remaining: &'a Cell<usize>,
}

impl<'de, 'a> Visitor<'de> for DocumentVisitor<'a> {
    type Value = ();

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a baseline object")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<(), A::Error> {
        let mut version = None;
        let mut findings = None;
        let mut skipped_seen = false;
        while let Some(field) = map.next_key::<Field>()? {
            match field {
                Field::Version => {
                    if version.is_some() {
                        return Err(A::Error::duplicate_field("version"));
                    }
                    version = Some(map.next_value::<u32>()?);
                }
                Field::Findings => {
                    if findings.is_some() {
                        return Err(A::Error::duplicate_field("findings"));
                    }
                    findings = Some(map.next_value_seed(CountSeed::<Finding> {
                        remaining: self.remaining,
                        _marker: PhantomData,
                    })?);
                }
                Field::Skipped => {
                    if skipped_seen {
                        return Err(A::Error::duplicate_field("skipped"));
                    }
                    skipped_seen = true;
                    let _ = map.next_value_seed(CountSeed::<Skip> {
                        remaining: self.remaining,
                        _marker: PhantomData,
                    })?;
                }
            }
        }
        let version = version.ok_or_else(|| A::Error::missing_field("version"))?;
        let findings = findings.ok_or_else(|| A::Error::missing_field("findings"))?;
        let expected_graded = match version {
            1 => 0,
            2 => findings.entries,
            _ => return Err(A::Error::custom("unsupported baseline version")),
        };
        if findings.graded != expected_graded {
            return Err(A::Error::custom("mismatched baseline severity grading"));
        }
        Ok(())
    }
}

struct CountSeed<'a, T> {
    remaining: &'a Cell<usize>,
    _marker: PhantomData<T>,
}

impl<'de, 'a, T: Deserialize<'de> + Graded> DeserializeSeed<'de> for CountSeed<'a, T> {
    type Value = Count;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Count, D::Error> {
        struct CountVisitor<'a, T> {
            remaining: &'a Cell<usize>,
            _marker: PhantomData<T>,
        }

        impl<'de, 'a, T: Deserialize<'de> + Graded> Visitor<'de> for CountVisitor<'a, T> {
            type Value = Count;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a list of baseline entries")
            }

            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Count, A::Error> {
                let mut count = Count::default();
                while self.remaining.get() != 0 {
                    let Some(Object(entry)) = seq.next_element::<Object<T>>()? else {
                        return Ok(count);
                    };
                    self.remaining.set(self.remaining.get() - 1);
                    count.entries += 1;
                    count.graded += usize::from(entry.graded());
                }
                if seq.next_element::<IgnoredAny>()?.is_none() {
                    return Ok(count);
                }
                while seq.next_element::<IgnoredAny>()?.is_some() {}
                Err(A::Error::custom("too many baseline entries"))
            }
        }

        deserializer.deserialize_seq(CountVisitor {
            remaining: self.remaining,
            _marker: self._marker,
        })
    }
}
