//! The tables last opened from the tree, newest first. In memory only, as the web keeps them.

use gpui::{App, Global};
use kira_core::clock::Clock;

const LIMIT: usize = 20;

#[derive(Clone)]
pub(crate) struct Entry {
    pub(crate) connection_id: String,
    pub(crate) path: String,
    pub(crate) kind: &'static str,
    pub(crate) opened_at: i64,
}

#[derive(Default)]
pub(crate) struct Recent(pub(crate) Vec<Entry>);

impl Global for Recent {}

pub(crate) fn record(connection_id: &str, path: &str, kind: &str, cx: &mut App) {
    let Some(kind) = ["data", "document", "keyvalue", "stream"]
        .into_iter()
        .find(|k| *k == kind)
    else {
        return;
    };
    let entry = Entry {
        connection_id: connection_id.to_owned(),
        path: path.to_owned(),
        kind,
        opened_at: Clock::now(cx).as_millisecond(),
    };
    let recent = &mut cx.default_global::<Recent>().0;
    recent.retain(|e| {
        (&e.connection_id, &e.path, e.kind) != (&entry.connection_id, &entry.path, kind)
    });
    recent.insert(0, entry);
    recent.truncate(LIMIT);
}
