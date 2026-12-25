#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing
    )
)]
//! `Lenient<T>`: one list or map entry that may fail to parse without failing its file.

use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Parses T; on failure keeps the raw value so it round-trips, and keeps the error.
#[derive(Debug, Clone, PartialEq)]
pub enum Lenient<T> {
    Ok(T),
    Invalid {
        raw: serde_json::Value,
        error: String,
    },
}

impl<T> Lenient<T> {
    pub fn ok(&self) -> Option<&T> {
        match self {
            Lenient::Ok(t) => Some(t),
            Lenient::Invalid { .. } => None,
        }
    }

    pub fn error(&self) -> Option<&str> {
        match self {
            Lenient::Ok(_) => None,
            Lenient::Invalid { error, .. } => Some(error),
        }
    }

    pub fn into_ok(self) -> Option<T> {
        match self {
            Lenient::Ok(t) => Some(t),
            Lenient::Invalid { .. } => None,
        }
    }
}

impl<T> From<T> for Lenient<T> {
    fn from(t: T) -> Self {
        Lenient::Ok(t)
    }
}

impl<'de, T: DeserializeOwned> Deserialize<'de> for Lenient<T> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        // Through a JSON value, so this works from any format (TOML too).
        let raw = serde_json::Value::deserialize(d)?;
        Ok(match serde_json::from_value::<T>(raw.clone()) {
            Ok(t) => Lenient::Ok(t),
            Err(e) => Lenient::Invalid {
                raw,
                error: e.to_string(),
            },
        })
    }
}

/// A list of `Lenient` entries that also takes a value that is not a list: that value becomes
/// one invalid entry, so the file still loads. For `#[serde(deserialize_with)]`.
pub fn lenient_list<'de, D: Deserializer<'de>, T: DeserializeOwned>(
    d: D,
) -> Result<Vec<Lenient<T>>, D::Error> {
    let raw = serde_json::Value::deserialize(d)?;
    Ok(match raw {
        serde_json::Value::Array(items) => items
            .into_iter()
            .map(|v| match serde_json::from_value::<T>(v.clone()) {
                Ok(t) => Lenient::Ok(t),
                Err(e) => Lenient::Invalid {
                    raw: v,
                    error: e.to_string(),
                },
            })
            .collect(),
        other => {
            let error = match &other {
                serde_json::Value::String(_) => "expected a list, found a string",
                serde_json::Value::Number(_) => "expected a list, found a number",
                serde_json::Value::Bool(_) => "expected a list, found true or false",
                serde_json::Value::Object(_) => "expected a list, found a table",
                _ => "expected a list, found nothing",
            };
            vec![Lenient::Invalid {
                error: error.to_string(),
                raw: other,
            }]
        }
    })
}

impl<T: Serialize> Serialize for Lenient<T> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            Lenient::Ok(t) => t.serialize(s),
            Lenient::Invalid { raw, .. } => raw.serialize(s),
        }
    }
}

// TypeScript sees `T`: the UI only gets valid entries; invalid ones round-trip in Rust.
#[cfg(feature = "specta")]
impl<T: specta::Type> specta::Type for Lenient<T> {
    fn inline(tm: &mut specta::TypeCollection, g: specta::Generics) -> specta::datatype::DataType {
        T::inline(tm, g)
    }

    fn reference(
        tm: &mut specta::TypeCollection,
        g: &[specta::datatype::DataType],
    ) -> specta::datatype::reference::Reference {
        T::reference(tm, g)
    }
}
