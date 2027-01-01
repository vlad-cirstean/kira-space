//! Every text, in the order Settings lists them. A missing entry would make the store drop the
//! user's override of it, so the list is pinned by a test.

mod ade;
mod block;
mod headless;
pub mod records;
mod space;

use std::collections::HashMap;
use std::sync::LazyLock;

use kira_wire::llmprompts::{Applies, Kind};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value as Json;

pub use ade::*;
pub use headless::*;
pub use space::*;

use crate::prompt::Prompt;
use crate::template;
use crate::vars::{Record, Vars};

/// An app whose Settings show an entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum App {
    Studio,
    Space,
}

const SPACE: &[App] = &[App::Space];
const STUDIO: &[App] = &[App::Studio];
const BOTH: &[App] = &[App::Studio, App::Space];

pub struct Entry {
    pub id: &'static str,
    pub kind: Kind,
    pub apps: &'static [App],
    /// An argument entry's tool and JSON property.
    pub parent: &'static str,
    pub field: &'static str,
    /// A tool's or argument's name; empty for the others.
    pub name: &'static str,
    /// Catalog keys of the Settings copy; empty for tool and argument entries.
    pub title_key: String,
    pub purpose_key: String,
    pub used_by_key: String,
    pub applies: Applies,
    pub default: &'static str,
    /// Entries the text must include with `{{template}}`.
    pub required_fragments: &'static [&'static str],
    pub vars: &'static Record,
    pub example: Box<dyn Fn() -> Json + Send + Sync>,
    /// Checks caller variables and fills what they leave out.
    decode: fn(Json) -> Result<Json, String>,
    /// Without variables and without an include: never parsed.
    literal: bool,
}

impl Entry {
    pub fn is_literal(&self) -> bool {
        self.literal
    }

    /// Checks caller variables and fills what they leave out, as the entry's record.
    pub fn decode(&self, vars: Json) -> Result<Json, String> {
        (self.decode)(vars)
    }

    fn requiring(mut self, fragments: &'static [&'static str]) -> Self {
        self.required_fragments = fragments;
        self.literal = false;
        self
    }
}

fn decode<V: Vars>(vars: Json) -> Result<Json, String> {
    let typed: V = deserialize(vars)?;
    serde_json::to_value(typed).map_err(|error| error.to_string())
}

fn deserialize<V: DeserializeOwned>(vars: Json) -> Result<V, String> {
    serde_json::from_value(vars).map_err(|error| error.to_string())
}

fn build<V: Vars>(
    id: &'static str,
    kind: Kind,
    apps: &'static [App],
    default: &'static str,
    example: impl Fn() -> V + Send + Sync + 'static,
) -> Entry {
    Entry {
        id,
        kind,
        apps,
        parent: "",
        field: "",
        name: "",
        title_key: String::new(),
        purpose_key: String::new(),
        used_by_key: String::new(),
        applies: Applies::NEXT_CALL,
        default,
        required_fragments: &[],
        vars: V::RECORD,
        example: Box::new(move || serde_json::to_value(example()).unwrap_or(Json::Null)),
        decode: decode::<V>,
        literal: V::RECORD.fields.is_empty() && !template::includes_any(default),
    }
}

/// An entry with its own Settings copy, under catalog keys built from its id.
fn keyed<V: Vars>(
    prompt: Prompt<V>,
    kind: Kind,
    apps: &'static [App],
    default: &'static str,
    example: impl Fn() -> V + Send + Sync + 'static,
) -> Entry {
    let mut entry = build(prompt.id(), kind, apps, default, example);
    let mut camel = String::new();
    for part in entry.id.split('.') {
        let mut chars = part.chars();
        match (camel.is_empty(), chars.next()) {
            (false, Some(first)) => {
                camel.push(first.to_ascii_uppercase());
                camel.push_str(chars.as_str());
            }
            _ => camel.push_str(part),
        }
    }
    entry.title_key = format!("llmPrompts.entry.{camel}.title");
    entry.purpose_key = format!("llmPrompts.entry.{camel}.description");
    entry.used_by_key = format!("llmPrompts.entry.{camel}.usedBy.body");
    entry
}

fn tool<V: Vars>(
    prompt: Prompt<V>,
    apps: &'static [App],
    name: &'static str,
    default: &'static str,
    example: impl Fn() -> V + Send + Sync + 'static,
) -> Entry {
    let mut entry = build(prompt.id(), Kind::TOOL, apps, default, example);
    entry.name = name;
    entry
}

/// The text of one argument of the tool `parent`.
fn arg<V: Vars>(
    parent: &'static str,
    field: &'static str,
    apps: &'static [App],
    default: &'static str,
    example: impl Fn() -> V + Send + Sync + 'static,
) -> Entry {
    // The registry is built once, so each id is leaked once.
    let id = Box::leak(format!("{parent}.arg.{field}").into_boxed_str());
    let mut entry = build(id, Kind::ARGUMENT, apps, default, example);
    entry.parent = parent;
    entry.field = field;
    entry.name = field;
    entry
}

struct Registry {
    entries: Vec<Entry>,
    by_id: HashMap<&'static str, usize>,
}

static REGISTRY: LazyLock<Registry> = LazyLock::new(|| {
    let mut entries = Vec::new();
    for part in [
        space::part1,
        headless::part1,
        ade::part1,
        space::part2,
        ade::part2,
        ade::part3,
        ade::part4,
        space::part3,
        block::entries,
    ] {
        part(&mut entries);
    }
    let by_id = entries
        .iter()
        .enumerate()
        .map(|(at, e)| (e.id, at))
        .collect();
    Registry { entries, by_id }
});

pub fn entries() -> &'static [Entry] {
    &REGISTRY.entries
}

pub fn entry(id: &str) -> Option<&'static Entry> {
    REGISTRY.by_id.get(id).map(|&at| &REGISTRY.entries[at])
}
