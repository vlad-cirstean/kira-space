//! The typed handle of an entry and what renders one.

use std::marker::PhantomData;

use serde_json::Value as Json;

use crate::registry::{Entry, entry};
use crate::template::{self, Set};
use crate::vars::Vars;

/// The effective text of one entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resolved {
    pub text: String,
    pub overridden: bool,
}

/// Where effective texts come from: the store, or the defaults alone.
pub trait Source {
    fn resolve(&self, id: &str) -> Resolved;
    fn revision(&self) -> u64;
}

/// The registry without a store.
#[derive(Clone, Copy, Debug, Default)]
pub struct Defaults;

impl Source for Defaults {
    fn resolve(&self, id: &str) -> Resolved {
        Resolved {
            text: default_text(id),
            overridden: false,
        }
    }

    fn revision(&self) -> u64 {
        0
    }
}

pub(crate) fn default_text(id: &str) -> String {
    entry(id).map_or_else(String::new, |entry| entry.default.to_owned())
}

/// A handle of one entry; `V` is its variables type.
#[derive(Debug)]
pub struct Prompt<V> {
    id: &'static str,
    vars: PhantomData<fn(&V)>,
}

impl<V: Vars> Prompt<V> {
    pub(crate) const fn new(id: &'static str) -> Self {
        Self {
            id,
            vars: PhantomData,
        }
    }

    pub const fn id(&self) -> &'static str {
        self.id
    }

    /// The effective text for `vars`: the valid override rendered, else the default.
    pub fn text(&self, source: &dyn Source, vars: &V) -> String {
        let (Some(entry), Ok(vars)) = (entry(self.id), serde_json::to_value(vars)) else {
            tracing::error!(scope = "llmprompts", id = self.id, "no such prompt");
            return String::new();
        };
        render(source, entry, &vars)
    }
}

/// Renders `entry` for `vars`, its record as JSON; a failing override falls back to the default.
pub fn render(source: &dyn Source, entry: &Entry, vars: &Json) -> String {
    let resolved = source.resolve(entry.id);
    if entry.is_literal() {
        return resolved.text;
    }
    let data = template::data(entry.vars, vars);
    let texts = |id: &str| source.resolve(id).text;
    match Set::parse(entry.id, &texts).and_then(|set| set.run(&data).map_err(Into::into)) {
        Ok(text) => text,
        Err(error) => {
            // No text of the user goes to the log.
            tracing::warn!(
                scope = "llmprompts",
                id = entry.id,
                kind = error.kind(),
                "override render failed, using default"
            );
            render_default(entry, &data).unwrap_or_else(|| {
                tracing::error!(scope = "llmprompts", id = entry.id, "default render failed");
                String::new()
            })
        }
    }
}

fn render_default(entry: &Entry, data: &template::Data) -> Option<String> {
    Set::parse(entry.id, &default_text).ok()?.run(data).ok()
}

/// The default of `entry` on its example variables; a literal entry is its raw default.
pub fn render_example(entry: &Entry) -> Option<String> {
    if entry.is_literal() {
        return Some(entry.default.to_owned());
    }
    render_default(entry, &template::data(entry.vars, &(entry.example)()))
}
