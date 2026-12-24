//! "Set as default": the path a console at a connection's root opens at. Postgres only, for the
//! session: its console cannot switch database in the script.

use std::collections::HashMap;

use gpui::{App, BorrowAppContext as _, Global};

#[derive(Default)]
struct ConsoleDefaults(HashMap<String, String>);

impl Global for ConsoleDefaults {}

pub fn set(connection_id: &str, path: &str, cx: &mut App) {
    cx.default_global::<ConsoleDefaults>();
    cx.update_global::<ConsoleDefaults, _>(|held, _| {
        held.0.insert(connection_id.to_owned(), path.to_owned());
    });
}

pub fn get<'a>(connection_id: &str, cx: &'a App) -> Option<&'a str> {
    let held = cx.try_global::<ConsoleDefaults>()?;
    held.0.get(connection_id).map(String::as_str)
}

/// The path a console asked for at `path` opens at.
pub fn console_path(connection_id: &str, path: &str, cx: &App) -> String {
    match path {
        "" => get(connection_id, cx).unwrap_or(path).to_owned(),
        _ => path.to_owned(),
    }
}
