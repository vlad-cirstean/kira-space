//! The wire types of the app. `generated` is written by `cmd/genwire`, for the Go block, and by
//! `flatc`; `core` holds the rest by hand.

mod custom;
mod generated;
mod merge;
// Not `core`: that name is the standard crate's.
#[path = "core/mod.rs"]
mod plain;
mod preview;

use std::collections::BTreeMap;
use std::marker::PhantomData;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer};

pub use custom::{Empty, RowValues, Secret, StringList};
pub use generated::SCHEMA_HASH;
pub use methods::METHODS;

/// The services the Go program serves: the data half of the app.
pub const DATA_SERVICES: &[&str] = &[
    "ApiConfigService",
    "CollectionsService",
    "ConnectionConfigService",
    "ConnectionsService",
    "ConsoleService",
    "DataGripService",
    "DbMcpService",
    "EnvironmentsService",
    "FiltersService",
    "GrpcHistoryService",
    "GrpcService",
    "HttpService",
    "KeptVarsService",
    "MaskRulesService",
    "PreparedService",
    "QueriesService",
    "ResponseHistoryService",
    "SchemaService",
    "TreeService",
    "VariablesEditService",
    "VariablesService",
];

pub use generated::adapterhost;
pub use generated::agentapi;
pub use generated::apifiles;
pub use plain::ade;
pub use plain::adewire;
pub use plain::agentcfg;
pub use plain::agentctx;
pub use plain::agentmcp;
pub use plain::agentport;
pub use plain::agentsvc;
pub use plain::agentusage;
pub use plain::approvals;
pub use plain::appstorage;
pub mod bridge {
    pub use crate::generated::bridge::*;
    pub use crate::plain::bridge::*;
}
pub mod channels {
    pub use crate::generated::channels::*;
    pub use crate::plain::channels::*;
}
pub use generated::clisetup;
pub use generated::codes;
pub use generated::configfs;
pub use generated::connections;
pub use generated::connfiles;
pub use generated::datagrip;
pub use generated::dbmcp;
pub use generated::door;
pub use generated::door_in;
pub use generated::door_out;
pub use generated::environments;
pub use plain::codeworkspace;
pub use plain::configsync;
pub use plain::docker;
pub mod execcmd {
    pub use crate::generated::execcmd::*;
    pub use crate::plain::execcmd::*;
}
pub use generated::gitwire_generated;
pub use generated::grpcclient;
pub use generated::httpclient;
pub use generated::ipcerr;
pub use generated::maskreview;
pub use plain::execrules;
pub use plain::filehandlers;
pub use plain::filesearch;
pub use plain::gitclient;
pub use plain::githost;
pub use plain::gitops;
pub use plain::gitpreflight;
pub use plain::gitreview;
pub use plain::gitrpc;
pub use plain::gitsession;
pub use plain::graphplane;
pub use plain::harness;
pub use plain::hostcall;
pub use plain::hosts;
pub use plain::livework;
pub use plain::llmprompts;
pub use plain::metrics;
pub use plain::mobileterm;
pub use plain::mobileweb;
pub mod model {
    pub use crate::generated::model::*;
    pub use crate::plain::model::*;
}
pub use generated::prepared;
pub use plain::openedfiles;
pub use plain::oplog;
pub use plain::porcelain;
pub mod prompts {
    pub use crate::generated::prompts::*;
    pub use crate::plain::prompts::*;
}
pub use generated::queryplan;
pub use generated::secrets;
pub use generated::tree;
pub use generated::wire_generated;
pub use plain::proof;
pub use plain::repocfg;
pub use plain::runoutcome;
pub use plain::scriptruns;
pub use plain::scripts;
pub use plain::sessionrestore;
pub use plain::shell;
pub use plain::terminal;
pub use plain::windowsvc;
/// Every method of the app.
pub mod methods {
    use crate::generated::methods::METHODS as BLOCK;
    use crate::plain::methods::METHODS as CORE;

    const LIST: [&str; BLOCK.len() + CORE.len()] = crate::merge::sorted(BLOCK, CORE);

    /// Sorted, each name once.
    pub const METHODS: &[&str] = &LIST;
}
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
