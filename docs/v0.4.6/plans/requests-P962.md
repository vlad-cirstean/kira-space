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

- Remove `roxmltree.workspace = true` from `kira-studio/Cargo.toml` (review A1-8): no use left, `cargo-shear` refuses it. A1. Served 97010cbb6.
- The `primitives.md` row for `kira_studio::beautify` requested above is added, with family `json-pretty`. Done.

## Step 0b seams, landed

Signatures to write against. All on `chapter/v0.4.6` at 3ebd87e2b.

- Actions, `kira_core::actions`: `OpenTask`, `OpenFile{repo_id,path,reveal}`, `OpenReview{repo_id,branch}`, `OpenEnvironments{collection_id}`, `OpenRun{run_id,label}`, `RevealTerminal{terminal_id}`, `OpenConnection{connection_id}`. The owning slice handles each.
- Field with completion, `kira_ui::forms`: `trait SuggestSource{offers(text,caret,all,cx)->Option<Offers>; tints(text,cx)->Vec<Tint>; hover(text,offset,cx)->Option<Vec<SharedString>>}`, `SuggestField::new(testid,&Entity<InputState>,Rc<dyn SuggestSource>,window,cx)`, `.auto_close(bool)`, `is_open`, `close`, `list_all`, `rank`, `closing`. Single line only.
- Find bar, `kira_ui::panel`: `find_bar(..).options(FindOptions, on_toggle)`, `FindLabels::toggles(case,word,regex)`.
- Name and value table, `kira_ui::forms`: `FieldTable::new(FieldTableSpec,window,cx)`, `rows(cx)`, `set_rows`, `set_filter`, `set_show_descriptions`, event `FieldsChanged`; `FieldTableSpec{name_source,value_source,value_cell,trailing,..}`.
- Failed save, `kira_ui::controls`: `save_error(prefix,message).variant(..).conflict(refresh,on_refresh,overwrite,on_overwrite).action(el)`.
- Markdown, `kira_markdown`: `Markdown::new(prefix,description,Flavour::{Proof,Reading},Fit::{Pane,Content})`, `set_text(text,window,cx)`, `scroll()`, events `MarkdownEvent::{Ready,Scrolled}`; `Diagram::new(prefix,source,description,fit,window,cx)`, event `DiagramReady`.
- Approval card parts, `kira_core::view::approval`: `detail_row(label,value)`, `boxed(testid,div)`, `tone_colour(Tone)`; `kira_editor::FittedCode::new(testid,language,value,label,window,cx)`, `.element(cx)`.

- Secondary window content: `kira_core::slices::Slice::window_content(&self, win, window, cx) -> Option<AnyView>`
  replaces the workbench in a window whose role is not `Main`; `SliceWindow::role(cx)` says which. The view draws its
  own title bar and footer, under the window's layers. The test host opens the app under `ade-review-window`,
  `ade-files-window`, `opened-files-window` and `config-sync-window`; proof and capture open it as `app`.

## Step 0b, left open

- Test seams on both drivers: a computed mock uses `serveService` (`mockRuntime.ts`), never `page.route`. A check
  reads `aria-*`, `toBeChecked` or a `data-*` name of its own, never `data-state` or a class.
- `form_select` has no option groups (`repo-script-picker` "grouped by collection"). Owner O, on request.
- `toHaveCSS` answers colour, size, opacity and border sides only. `cursor`, `display`, outline, padding, overflow,
  `row-gap` and text alignment have no mark field: assert a `data-*` value or tag `@web`.
- Helpers that still read the browser, ported by the lane that builds the view: `support/taskKey.ts` (E),
  `studio/support/proof.ts` `diffClipboardImage`, `studio/support/approvalItems.ts`, `measure.ts`, `grid.ts`
  (C or A), `support/logSpecs.ts`, `selection.ts` (F). `firstFrame`, `freezeProbe`, `layoutWorkerProbe` and the
  scrollbar pixel scenario probe the browser itself: their specs are `@web`.
