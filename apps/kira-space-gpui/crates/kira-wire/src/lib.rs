//! Wire types shared with the Go backend. `generated` is written by `cmd/genwire` and `flatc`.

mod custom;
mod generated;
mod preview;

use std::collections::BTreeMap;
use std::marker::PhantomData;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer};

pub use custom::{Empty, RowValues, Secret, StringList};
pub use generated::methods::METHODS;
pub use generated::*;
pub use preview::{PreviewPart, preview_text};

/// Any JSON value: Go's `any` and raw JSON.
pub type Json = serde_json::Value;

/// The arguments of a method that takes none: an empty array.
pub type NoArgs = [(); 0];

/// A callable name with its argument and result types.
pub struct Method<A, R> {
    name: &'static str,
    types: PhantomData<fn(A) -> R>,
}

impl<A, R> Method<A, R> {
    pub const fn new(name: &'static str) -> Self {
        Self {
            name,
            types: PhantomData,
        }
    }

    pub const fn name(&self) -> &'static str {
        self.name
    }
}

impl<A, R> Clone for Method<A, R> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<A, R> Copy for Method<A, R> {}

/// A push event name with its payload type.
pub struct Channel<T> {
    name: &'static str,
    payload: PhantomData<fn() -> T>,
}

impl<T> Channel<T> {
    pub const fn new(name: &'static str) -> Self {
        Self {
            name,
            payload: PhantomData,
        }
    }

    pub const fn name(&self) -> &'static str {
        self.name
    }
}

impl<T> Clone for Channel<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Channel<T> {}

/// Go writes a nil slice or map as `null`.
pub fn null_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Default + Deserialize<'de>,
{
    Ok(Option::<T>::deserialize(deserializer)?.unwrap_or_default())
}

/// An `Option` field Go always writes: `null` is `None`, a missing field is an error.
pub(crate) fn required<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(deserializer)
}

/// An empty map is sent as `null`, as the web sends one it never filled.
pub(crate) fn empty_as_null<S, K, T>(map: &BTreeMap<K, T>, serializer: S) -> Result<S::Ok, S::Error>
where
    S: serde::Serializer,
    K: serde::Serialize,
    T: serde::Serialize,
{
    if map.is_empty() {
        serializer.serialize_none()
    } else {
        serializer.collect_map(map)
    }
}

/// [`null_default`] of a map whose lists or maps may be `null` too.
pub(crate) fn null_entries<'de, D, K, T>(deserializer: D) -> Result<BTreeMap<K, T>, D::Error>
where
    D: Deserializer<'de>,
    K: Ord + Deserialize<'de>,
    T: Default + Deserialize<'de>,
{
    let entries: BTreeMap<K, Option<T>> = null_default(deserializer)?;
    Ok(entries
        .into_iter()
        .map(|(key, value)| (key, value.unwrap_or_default()))
        .collect())
}

/// Skips a field Go omits when it holds its zero value.
pub(crate) fn is_zero<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}

/// Reads a result or an event payload. Go writes a nil slice or map as `null`, which here reads as
/// the empty one.
pub fn decode<T: DeserializeOwned>(value: Json) -> serde_json::Result<T> {
    if !value.is_null() {
        return serde_json::from_value(value);
    }
    T::deserialize(Json::Null).or_else(|error| {
        T::deserialize(Json::Array(Vec::new()))
            .or_else(|_| T::deserialize(Json::Object(serde_json::Map::new())))
            .map_err(|_| error)
    })
}

/// [`decode`] of a value still in its JSON text, without building the tree first.
pub fn decode_slice<T: DeserializeOwned>(json: &[u8]) -> serde_json::Result<T> {
    if json == b"null" {
        return decode(Json::Null);
    }
    serde_json::from_slice(json)
}
