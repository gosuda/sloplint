//! A ratchet may read a document with extra fields. Replacing it would lose those fields.
//! Validate the v1 and v2 writer schemas in one pass without keeping a second set of findings.

use std::borrow::Cow;
use std::fmt;
use std::marker::PhantomData;

use serde::de::value::MapAccessDeserializer;
use serde::de::{Error, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer};
use sloplint_core::baseline::{Baseline, MAX_BASELINE_ENTRIES};
use sloplint_core::finding::Severity;

pub(super) fn can_replace(text: &str) -> bool {
    sonic_rs::from_str::<Object<Document>>(text).is_ok_and(|Object(doc)| {
        let graded = match doc.version {
            1 => 0,
            2 => doc.findings.entries,
            _ => return false,
        };
        doc.findings.graded == graded
            && Baseline::entries_within_limit(doc.findings.entries, doc.skipped.entries)
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Document {
    version: u32,
    #[serde(deserialize_with = "count::<Finding, _>")]
    findings: Count,
    #[serde(default, deserialize_with = "count::<Skip, _>")]
    skipped: Count,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Finding<'a> {
    #[serde(borrow, rename = "path")]
    _path: Cow<'a, str>,
    #[serde(borrow, rename = "rule")]
    _rule: Cow<'a, str>,
    #[serde(default, borrow, rename = "owner")]
    _owner: Option<Cow<'a, str>>,
    #[serde(borrow, rename = "fingerprint")]
    _fingerprint: Cow<'a, str>,
    #[serde(default)]
    severity: Option<Severity>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Skip<'a> {
    #[serde(borrow, rename = "path")]
    _path: Cow<'a, str>,
    #[serde(borrow, rename = "reason")]
    _reason: Cow<'a, str>,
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

fn count<'de, T, D>(de: D) -> Result<Count, D::Error>
where
    T: Deserialize<'de> + Graded,
    D: Deserializer<'de>,
{
    struct Entries<T>(PhantomData<T>);

    impl<'de, T: Deserialize<'de> + Graded> Visitor<'de> for Entries<T> {
        type Value = Count;

        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("a list of baseline entries")
        }

        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Count, A::Error> {
            let mut count = Count::default();
            while let Some(Object(entry)) = seq.next_element::<Object<T>>()? {
                count.entries += 1;
                count.graded += usize::from(entry.graded());
                if count.entries > MAX_BASELINE_ENTRIES {
                    return Err(A::Error::custom("too many baseline entries"));
                }
            }
            Ok(count)
        }
    }

    de.deserialize_seq(Entries::<T>(PhantomData))
}
