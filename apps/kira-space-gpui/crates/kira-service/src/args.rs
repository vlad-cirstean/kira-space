//! Arguments of a method, decoded as strictly and worded as Go's router does it.

use kira_wire::Json;
use serde::de::DeserializeOwned;
use serde_path_to_error::Segment;

use crate::error::{ServiceError, codes};

/// The argument tuple of a `kira_wire::Method`.
pub trait Args: Sized {
    fn decode(method: &str, args: Vec<Json>) -> Result<Self, ServiceError>;
}

impl Args for [(); 0] {
    fn decode(method: &str, args: Vec<Json>) -> Result<Self, ServiceError> {
        counted::<0>(method, args)?;
        Ok([])
    }
}

impl<A: DeserializeOwned> Args for (A,) {
    fn decode(method: &str, args: Vec<Json>) -> Result<Self, ServiceError> {
        let [a] = counted::<1>(method, args)?;
        Ok((one(method, 0, a)?,))
    }
}

impl<A: DeserializeOwned, B: DeserializeOwned> Args for (A, B) {
    fn decode(method: &str, args: Vec<Json>) -> Result<Self, ServiceError> {
        let [a, b] = counted::<2>(method, args)?;
        Ok((one(method, 0, a)?, one(method, 1, b)?))
    }
}

fn counted<const N: usize>(method: &str, args: Vec<Json>) -> Result<[Json; N], ServiceError> {
    let got = args.len();
    args.try_into().map_err(|_| {
        ServiceError::new(
            codes::BAD_REQUEST,
            format!("{method} expects {N} arguments, got {got}"),
        )
    })
}

/// Refuses unknown fields at any depth. The reason names a field and never a value: a request can
/// hold secrets.
fn one<T: DeserializeOwned>(method: &str, index: usize, value: Json) -> Result<T, ServiceError> {
    let refused = |reason: String| {
        ServiceError::new(
            codes::BAD_REQUEST,
            format!("{method}: could not parse argument #{index}: {reason}"),
        )
    };
    // Go leaves the zero value for `null`.
    if value.is_null() {
        return kira_wire::decode(value).map_err(|_| refused("invalid value".into()));
    }
    let mut unknown = None;
    let mut note = |path: serde_ignored::Path| {
        if unknown.is_none() {
            let path = path.to_string();
            let name = path.rsplit('.').next().unwrap_or_default();
            unknown = Some(name.to_owned());
        }
    };
    let ignored = serde_ignored::Deserializer::new(value, &mut note);
    let decoded = serde_path_to_error::deserialize(ignored);
    let value = decoded.map_err(|error| {
        let field: Vec<&str> = error
            .path()
            .iter()
            .filter_map(|segment| match segment {
                Segment::Map { key } => Some(key.as_str()),
                _ => None,
            })
            .collect();
        let wrong_type = error.inner().to_string().starts_with("invalid type");
        refused(if wrong_type && !field.is_empty() {
            format!("wrong type for field {:?}", field.join("."))
        } else {
            "invalid value".into()
        })
    })?;
    match unknown {
        Some(name) => Err(refused(format!("json: unknown field {name:?}"))),
        None => Ok(value),
    }
}
