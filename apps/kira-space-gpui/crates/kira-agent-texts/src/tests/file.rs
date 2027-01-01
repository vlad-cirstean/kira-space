//! `testdata/registry.json` is what the repository's prompt guard reads: the defaults, as data.

use std::path::Path;

use crate::{App, entries, render_example};
use serde::Serialize;

#[derive(Serialize)]
struct Row<'a> {
    id: &'a str,
    kind: &'a str,
    apps: &'a [App],
    default: &'a str,
    rendered: String,
}

#[test]
fn registry_file_is_current() {
    let rows: Vec<Row<'_>> = entries()
        .iter()
        .map(|entry| Row {
            id: entry.id,
            kind: &entry.kind.0,
            apps: entry.apps,
            default: entry.default,
            rendered: render_example(entry).unwrap(),
        })
        .collect();
    let want = serde_json::to_value(&rows).unwrap();
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata/registry.json");
    if std::env::var_os("KIRA_CONTRACT").is_some_and(|v| v == "write") {
        let text = serde_json::to_string_pretty(&want).unwrap();
        std::fs::write(&path, text + "\n").unwrap();
    }
    // Compared as data: the repository's formatter owns the file's layout.
    let got: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&path).unwrap_or_default()).unwrap_or_default();
    assert!(
        got == want,
        "testdata/registry.json is stale: run this test with KIRA_CONTRACT=write"
    );
}
