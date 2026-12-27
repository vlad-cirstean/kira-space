//! The field names each collection's document tabs last loaded, for console completion. A sample,
//! not a schema.

use std::collections::HashMap;

use gpui::{App, BorrowAppContext as _, Global};

#[derive(Default)]
pub(crate) struct FieldSample(HashMap<(String, String), Vec<String>>);

impl Global for FieldSample {}

impl FieldSample {
    pub(crate) fn record(connection_id: &str, path: &str, fields: Vec<String>, cx: &mut App) {
        let key = (connection_id.to_owned(), path.to_owned());
        cx.update_default_global(|sample: &mut Self, _| sample.0.insert(key, fields));
    }

    /// Empty when nothing is loaded.
    pub(crate) fn of<'a>(connection_id: &str, path: &str, cx: &'a App) -> &'a [String] {
        let key = (connection_id.to_owned(), path.to_owned());
        let held = cx
            .try_global::<Self>()
            .and_then(|sample| sample.0.get(&key));
        held.map_or(&[], Vec::as_slice)
    }
}
