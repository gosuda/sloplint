//! A ratchet may read a document with extra fields. Replacing it would lose those fields.
//! Validate the v1 writer's schema in one pass without keeping a second set of findings.

use std::borrow::Cow;
use std::fmt;
use std::marker::PhantomData;

use serde::de::value::MapAccessDeserializer;
use serde::de::{Error, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer};
use sloplint_core::baseline::{Baseline, MAX_BASELINE_ENTRIES};

pub(super) fn can_replace(text: &str) -> bool {
    sonic_rs::from_str::<Object<Document>>(text).is_ok_and(|Object(doc)| {
        doc.version == 1 && Baseline::entries_within_limit(doc.findings, doc.skipped)
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Document {
    version: u32,
    #[serde(deserialize_with = "count::<Finding, _>")]
    findings: usize,
    #[serde(default, deserialize_with = "count::<Skip, _>")]
    skipped: usize,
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
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Skip<'a> {
    #[serde(borrow, rename = "path")]
    _path: Cow<'a, str>,
    #[serde(borrow, rename = "reason")]
    _reason: Cow<'a, str>,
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

fn count<'de, T: Deserialize<'de>, D: Deserializer<'de>>(de: D) -> Result<usize, D::Error> {
    struct Entries<T>(PhantomData<T>);

    impl<'de, T: Deserialize<'de>> Visitor<'de> for Entries<T> {
        type Value = usize;

        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("a list of baseline entries")
        }

        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<usize, A::Error> {
            let mut count = 0;
            while seq.next_element::<Object<T>>()?.is_some() {
                count += 1;
                if count > MAX_BASELINE_ENTRIES {
                    return Err(A::Error::custom("too many baseline entries"));
                }
            }
            Ok(count)
        }
    }

    de.deserialize_seq(Entries::<T>(PhantomData))
}
