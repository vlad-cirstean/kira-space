//! Types whose JSON the generator cannot derive from the Go declaration.

use std::fmt;

use serde::de::{MapAccess, Visitor};
use serde::ser::SerializeMap;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Go's `struct{}`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct Empty {}

/// A value the Go block sends or reads that must not be logged: `Debug` hides it.
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Secret(pub String);

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[hidden]")
    }
}

/// Column name and value pairs, `None` for NULL, in the order the object lists them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RowValues(pub Vec<(String, Option<String>)>);

impl Serialize for RowValues {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(self.0.len()))?;
        for (name, value) in &self.0 {
            map.serialize_entry(name, value)?;
        }
        map.end()
    }
}

impl<'de> Deserialize<'de> for RowValues {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Pairs;
        impl<'de> Visitor<'de> for Pairs {
            type Value = RowValues;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("an object of strings and nulls")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<RowValues, A::Error> {
                let mut out = Vec::new();
                while let Some(pair) = map.next_entry()? {
                    out.push(pair);
                }
                Ok(RowValues(out))
            }
        }
        deserializer.deserialize_map(Pairs)
    }
}

/// One string or a list of them; one value is written as a plain string.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StringList(pub Vec<String>);

impl Serialize for StringList {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self.0.as_slice() {
            [one] => serializer.serialize_str(one),
            many => many.serialize(serializer),
        }
    }
}

impl<'de> Deserialize<'de> for StringList {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Shape {
            One(String),
            Many(Option<Vec<String>>),
        }
        Ok(Self(match Shape::deserialize(deserializer)? {
            Shape::One(one) => vec![one],
            Shape::Many(many) => many.unwrap_or_default(),
        }))
    }
}

impl crate::terminal::Event {
    /// Output of `terminal_id`, base64 already.
    pub fn output(terminal_id: &str, data: String) -> Self {
        Self {
            terminal_id: terminal_id.to_owned(),
            data,
            ..Self::default()
        }
    }

    /// The terminal's last event.
    #[must_use]
    pub fn with_exit(mut self, code: i64, error: String) -> Self {
        self.exited = true;
        self.exit_code = Some(code);
        self.error = error;
        self
    }
}
