# P962 requests to the owner

One line each: need, wanted signature, blocked slice, status. Append in the main checkout; the runner commits it. Only the owner edits a
manifest or a frozen crate.

## Carried from requests-P961.md

- Console result view mounts the shared cell editor dock (`cell-editor`, `cell-editor-panel`); `console.spec` duplicate-columns. A1. Open.
- Console find toolbar: `kira-data/src/grid/find.rs` search bar generic over its host (scan core `kira_studio::search::{Query, Scan}`);
  `console.spec` `console-search*`. A6, on the `find` seam of step 0b. Served: `ConsoleView` implements `kira_data::find::FindHost`; a text pane draws `kira_ui::panel::find_bar` (3343c4646).
- Primary-key cell navigation button opens no tab (`interaction.spec`, after the tree `Mod+C` cases). A6. Open.
- `kira-git/src/view.rs` `ops_changed` declines the checkout and post-checkout pull questions; prompts must replace the decline. B3. Open.
- `kira_editor::Editor` has no placeholder option. A1 (`kira-editor` owner). Open.
- `kira-studio` manifest: add `jiff.workspace = true` (the document tree of `ejson.ts` parses and prints `$date`; same range as `Date.parse` and `toISOString`). A3 early work "document paths". Served 397e99277.
- `primitives.md`: row for `kira_studio::beautify` (JSON, XML, shell literal reindent and minify; `scan_json`, `is_xml` are the validity checks; `shell::string_end`, `shell::check`). A1. Served 397e99277, merged fa6747fce.
- `lint:dup` is red on the chapter tip: `family.json` 23 against baseline 22, at `scripts/checks/gpuiPending.ts:63`. Seen by stream A. Served 17bd3ca72.

## From the beautify review fixer

- Remove `roxmltree.workspace = true` from `kira-studio/Cargo.toml` (review A1-8): no use left, `cargo-shear` refuses it. A1. Open.
- The `primitives.md` row for `kira_studio::beautify` requested above is added, with family `json-pretty`. Done.
