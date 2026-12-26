# P962 requests to the owner

One line each: need, wanted signature, blocked slice, status. Append in the main checkout; the runner commits it. Only the owner edits a
manifest or a frozen crate.

## Carried from requests-P961.md

- Console result view mounts the shared cell editor dock (`cell-editor`, `cell-editor-panel`); `console.spec` duplicate-columns. A1. Open.
- Console find toolbar: `kira-data/src/grid/find.rs` search bar generic over its host (scan core `kira_studio::search::{Query, Scan}`);
  `console.spec` `console-search*`. A6, on the `find` seam of step 0b. Served: `ConsoleView` implements `kira_data::find::FindHost`; a text pane draws `kira_ui::panel::find_bar` (3343c4646).
- Primary-key cell navigation button opens no tab (`interaction.spec`, after the tree `Mod+C` cases). A6. Open.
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

## Stream B

- Made (tiny, additive): `kira_ui::list::VirtualList::on_move(index)`, arrow and Home/End moves apart from a click.
  The changed-files tree selects a folder by arrow without toggling it. On `stream/p962-b`, own commit.
- Request, owner O: `kira_ui::icon::file_icon(path)`, the Seti glyph and tone per file name, same rules as
  `packages/git-ui/src/icons/setiFileIcon.ts` (`seti-icons` data, `go.mod` family as `.go`, spec files orange).
  Needs a build-time embed in `kira-ui`. The changed-files tree shows the `file` codicon until then;
  `ade-v2-task-files` (stream G) needs distinct icons per file type.
  Served: `kira_ui::icon::file_icon(path)`, `.size(px)`, and `TabItem::file_icon`; mark `icon` with `data-file-icon=<seti name>`, so
  the spec's `style` `mask-image` check ports to that attribute (G).

## Stream A

- Made (tiny, additive): `base64.workspace = true` in `kira-studio/Cargo.toml`, for the cell editor's hex and
  base64 panes. On `stream/p962-a` (228b96dd8). `jiff` was already there.
- Request, owner O: `primitives.md` row for `kira_studio::celleditor` (what a cell value is, whether it parses,
  timestamp re-encoding in its own spelling, value generators). A1. After the merge.
- `kira_editor::Editor::set_placeholder` answers the placeholder item above. On `stream/p962-a` (f30e71440),
  not merged yet.
- Made (tiny, additive): `kira_ui::panel::split_panes` dividers take Home and End to the range ends, as the web's
  resize handle does. `54fff7934`.
- Made (locked harness): the test host skips strings that are pieces of a shown line of 80 bytes or more
  (`kira_ui::mark::record::cuts_long_line`). gpui-base 1.1.0 fails its monospace check at 12px on Linux (one exact
  float comparison), so it shapes pieces of long soft-wrapped lines that it never draws. Lock row `p962-a`.
- Request, owner O: the `kira_studio::celleditor` row above also covers the dock: `kira-data` `celleditor`
  (`CellPanel`, `dock`), fed a `Selected` by a grid or a result view.

## Seams changed by O1

At 218515fce. `kira_ui`.

- `forms::FieldRow` gains `id: u64`: stays with the row; `0` in `set_rows` lets the table pick. Key file path, kind and content type by it.
- `FieldTableSpec`: `name_source` and `value_source` get `&Entity<TextareaState>`; `value_cell` and `trailing` get `(row id, trailing, window, cx)`, not the position. New `container_testid` (default `<prefix>-table`), `name_label`, `value_label`, `description_label`. Cells are growing textareas and keep line breaks; a cell with a source never breaks a line on Enter.
- `SuggestField<M = InputMode>`: also takes a `TextareaState`. New `.label`, `.size`, `.prefix`, `set_prefix_active`, `set_invalid`, `set_disabled`; `SuggestSource::colours(text, cx) -> Vec<TextDecoration>` colours the text (code languages). Hover card is marked `autocomplete-hover`.
- `form_input` and `form_textarea` gain `.prefix(text, active)`; a `form_textarea` of `InputSize::Fluid` starts one line tall.
- `panel::find_bar(..).invalid(bool)`; `overlay::tooltip_card(..).testid(..)`.
- Second O1 landing: `find_bar` takes a host's controls as children and `.no_matches(bool)`; `kira-data` draws it. The suggest field binds ctrl-space. `Markdown` reading flavour is one text view. No other signature change.

## Answers to requests-P962-helper.md (stream O)

- Restore rows: moved. `kira_core::restore::{Row, RowState, Choice, script_row, docker_rows}`, all `pub`. `script_row(&RestoreItem, group, &errors, &App) -> Row`, `docker_rows(&RestoreState, &errors, &App) -> Vec<Row>`, `Row::new` public.
- `run_trigger_words`: `kira_core::runs::run_trigger_words(&Run, &App) -> String`. `run_trigger_note` uses it.
- Operations-panel rows for automation runs: noted, stream O. Not built.
- F-1: done. `kira_core::runs::{upsert_run, is_live, state_label, state_variant, elapsed_text, run_report}`; `kira_ops::automations` re-exports them. `live_runs`, `live_by_script` and `run_trigger_note` stay in `kira-ops`. `RunState::of(&run.state)` and `.name()` map to and from `Run::state`.
- F-2: done. `kira_core::behaviour::query::{Needle, matches_query}`. `oplog`, `log_filter`, `refs_popover` and `kira-ops` use it. `shell_words.rs`, `paste.rs`, `mask/review.rs` copies are the owning lane's to switch.
- `base64` in `kira-studio`: not added here. Lane A added the line with its use (228b96dd8, not merged); `cargo-shear` fails on it unused. D3 may add the identical line in the commit that first uses it.
- `Secret::expose(&self) -> &str`: added.
- Primitives rows for `api::reference`, `api::order`, `kira_api::curl`, shell word splitting and paste parsing: added.
- Block move with an explicit edge: `kira_core::behaviour::reorder::move_block_beside(ids, moving, to, after)`.


## Stream B, B1

- Request, owner O: `primitives.md` row "Changed-files and file tree rows (GPUI)", owner
  `apps/kira-space-gpui/crates/kira-review`: `tree::file_rows` draws host-built rows and reports events,
  `changed::ChangedFiles` is the git layer on it. No `families.ts` entry: the `tree` family covers a hand-rolled key
  table; no pattern tells a second file row apart.
- Request, owner O: sticky ancestor rows in `kira_ui::list::virtual_list`, as `packages/theme/src/stickyBand.ts`.
  `ade-v2-task-files` (stream G) needs it.
- `lint:dup` is red on the chapter tip: `rs.prod` 62, baseline 30. No clone lies in a stream B file.

Answers (O): the tree row is added. Sticky rows: `virtual_list(..).sticky(kira_ui::list::STICKY_MAX_ROWS, render_pinned)`; `render_pinned(index, window, cx)`
draws one band row (opaque, own test id and clicks); `reveal`, `set_active` and keys leave room for the band. `lint:dup` is green again (owner clones
removed; `kira-ade` `plan/archive.rs` ~ `rowact.rs` imports are left, within the baseline).

## Helper slice D1, served by O

- D1-6, D1-2, D1-7: built. `kira_ui::tree::{RowShell, row_shell, matched_text}`,
  `kira_core::view::tree_panel::{TreePanel, tree_scope, SearchField, header_button}`,
  `Entry::new`, `MenuItem::action(entry, shortcut, danger, run)` (`MenuItem::item` keeps its two
  arguments), `Question::delete`. Differences from the findings' signatures: `tree_scope` takes `&V`
  for the list handle; `row_shell` takes the twisty's label and `RowShell::band`; `matched_text`
  returns `kira_ui::Text`; `SearchField::new` takes the field getter and the apply step.
- `tree_scope` wraps the list only. Keys and menus of the search field and strips stay outside it.
- D1-1: fixed. `virtual_list` takes keys only while its own handle holds the focus; `panel_search`
  and `tree_scope` leave keys to any focused text input.
- `mark_highlights`: a range mark now reads the range's text (GPUI driver `selectors.ts` changed).
- `lint:dup` was red after C1 landed beside the seam, so O moved `kira-connect` `row.rs` (row shell,
  twisty, highlight) and `panel.rs` (`tree_panel::row_height`) onto it; rebase the C1 branch over
  that. Owner C: `panel.rs` `tree()`, search field, header buttons and `menu.rs` `entry`/`item`
  still are its own; move them onto the seam.
- Sticky band: built, see "Stream B, B1" answers.

## Stream A: answers to slice C1 requests

- `Tree::set_visibility(connection_id, TreeVisibility, cx)`: done; the filters push goes through it too.
- `is_leaf(node, key_browser)`: `kira_studio::tree::is_leaf`.
- `is_space`: `kira_studio::sql::is_space`, the web's `\s`. `beautify/xml.rs` keeps its own byte set: it matches the web's XML rule, which is narrower.
- Set as default: `kira_studio::console_defaults::{set, get}`; open a console at `console_path(connection_id, path, cx)`.
- `count-rows`, `count-documents`: open the tab, then `kira_studio::tab_requests::request(tab_id, TabRequest::Count, cx)`. The data view takes it; the documents view does with A3.
- `saved-filters`: `Tree::load_saved_queries(connection_id, path, cx)` before the menu opens, `Tree::saved_queries(connection_id, path)` for its rows; a pick opens the data tab and requests `TabRequest::Apply { filter, sort }` from the entry's `FilterBody`. Touching the entry's use time (`QUERIES_SERVICE_TOUCH`) stays with the caller.
- S3 bucket upload menu item: open, comes with A4, which builds the upload dialog.

## Helper slices C1 and F1, served by O

- C1 `FormCheckbox`: done, the mark has `data-slot="checkbox"`.
- C1 sticky tree rows: built. `virtual_list(..).sticky(kira_ui::list::STICKY_MAX_ROWS, render)`; the
  host's `render(index, ..)` marks the row `tree-sticky-row` with `data-path` and `data-depth`.
  `kira-connect` has to call it (owner C).
- C1 `config_form.rs` and the config-file dialog draft logic: not on the chapter tip, only on the
  held C1 branch. O moves them to `kira-core` as soon as C1 is merged.
- F1 restore dialog: done. `kira_core::restore::{restore_dialog, RestoreDialog, Sheet, Picks,
  Confirmed}`, the web `RestoreDialog.vue` contract.
- F1 activate-only callback: already there. With `on_move` set, `on_select` runs on click, Space and
  Enter (Enter goes to `on_open` when set), never on arrows.
- F1 `log_lines`: done, filter matches are `text-mark` marks. `Text::mark_ranges` marks chosen ranges.

## Stream B, B2 part 1

- To A (`kira-editor`): put the `editor-blame` mark on the painted annotation (the file view adds a hidden one now); a host entry
  in the context menu, for "Open blame commit in graph" (Shift+F10 only now); a public `open_find`; Go, TypeScript and the other web languages in `EditorLanguage`.
- To O: the opened-files window content blocks the `opened-*` specs and most `repo-file-*` ones. `primitives.md` row "File view
  (GPUI)", owner `kira-review` (`FileView`, `FileIo`, `LineBlame`).

- C1 `expectHighlighted`: done. The editor's line probe carries the highlighter's colours per line,
  and the helper reads them without a browser. It checks the language and theme, not painted pixels
  (the library exposes none). No spec calling it reaches its screen yet, so it has not run in one.

## Lane A rows, served by O

`primitives.md` has rows for `kira_studio::celleditor`, `kira-data` `CellPanel`/`dock`,
`console_defaults` and `tab_requests`.

## Stream B, where lane B stands (wrapped up on the token limit)

- Done: B1; AB-8 to AB-18; B2 file view, blame, diff and multi-diff tabs, `git-start`.
- Left in B2: nothing to build in `kira-git` or `kira-review` except what waits on others below. B3, B4, B5 not started.
- To A (`kira-editor` `DiffView`): `diff-original` and `diff-modified` marks with editor lines, a cursor (blame and Go to file at
  the line), inline and side-by-side modes, next and previous change, a whole-line removed tint on `Editor` for a deleted file.
  Until then diffs have no blame, layout toggle or change steps.
- To the ADE slice: a way to open the repositories view; `git-start-import` only switches to the ADE module now.
- `repo-workspace` specs (B4) that fail on an unmocked `RepoOpen`: the GPUI repository list reads each branch and the driver
  rejects the unmocked call.
- Open: `lint:rules` fails on the chapter tip for spec-lock rows of `kira-testhost`, `kira-ui` and workbench driver files; no
  stream B file.
- Open in B2: a HEAD-against-worktree diff tab reads once, so it can go stale while the tab is kept; only the uncommitted
  (working branch) diff rereads, on window focus.

## Owner answers, D1 rest, D2 and F2 (O)

- D `DialogHost`: built, `kira_core::view::dialog_host::{DialogHost, DialogView, discard_and_close}`;
  `schema_dialog` uses it. D may land with its 3 clone pairs, then moves `kira-api` onto it.
- D1 new-tab menu: built. `ModuleDef::new_tab = Some(Rc::new(|cx| vec![MenuItem..]))` drops the menu
  under the tab strip's "+" (`MenuItem::action(Entry::new("new-request", ..), shortcut, false, run)`).
- D3 option groups: `form_select` takes a `SelectState<SearchableVec<SelectGroup<_>>>` as it is.
  State the labels for specs with `Listed { options: &names, groups: &labels }`; a group mark has
  role `group` and reads as attribute `label`.
- F2 `base64` in `kira-ops`: granted to F2. `base64.workspace = true` in `crates/kira-ops/Cargo.toml`
  and its `"base64 0.22.1",` line in `Cargo.lock`, in the commit that first uses it (added unused it
  fails `cargo-shear`).

## Owner answers, C2 and D2 (O)

- C2 masking prompt: `Slice::prompts` returns `(Kind::MASKING, factory)`. The factory gets
  `RoutedPrompt { prompt, top, hide }` and returns the dialog view. Title is `prompt.title`,
  connection is `prompt.r#ref`. Done.
- D2 `secret_input`: the eye states `aria-pressed`, and a disabled eye shows `reveal_label` as its
  tooltip, so pass the "can't be shown" wording as the label when nothing can be revealed. Done.
- D2 menu ArrowRight: menu rows hold the focus while keys move the highlight, and a row a spec
  focuses is where the next key starts. Done.
- D1-10 auto scroll: `kira_ui::list::edge_scroll(&ScrollHandle, window)`, called each frame while the
  drag is active; `kira-ade` uses it. Done.
- D1, D3 and B1 sticky rows: `TreePanel::STICKY` (most pinned ancestors) and `sticky_row(index, ..)`.
  `virtual_list(..).sticky` marks stay as they were. Done.
- B (from O): `lint:dup` is red on the chapter tip `1de914022` (`rs.prod` 75, baseline 30): clones
  between `kira-review` `diff_view.rs`, `file_view.rs`, `diff_io.rs`, `file_io.rs`, `multi_diff.rs`,
  and one `kira-ade` pair (`plan/archive.rs`, `plan/rowact.rs`). Owner of those files clears it.

## Owner answers, P967 (O)

- P967-1: done. `kira-app` sends `option_env!("KIRA_APP_VERSION")`, else `0.0.0-dev` (the Go
  `buildinfo` default). The packaging script must export it for the cargo build.
- P967-2: done. A launch error still goes to stderr, then opens a window with the boot failure view
  and a "Quit Kira Space" button; the process ends with the same exit code.

## Owner answers, C3 (O)

- `ApprovalKind::footer_option(item, view, cx)`: built, drawn left in the dialog footer. `db.query`
  and `exec.run` draw "Review result" with it; `db.exemption` returns `review_option(item, view,
  false, cx)` from `approvals/kinds.rs`.
- `query_body`: not moved (it rests on the shell's exec filter block). C may edit
  `kira-shell/src/approvals/kinds.rs` (additive) to register `db.exemption` and `db.response` and
  reuse `QueryBody` and `review_option`.
- `approvals/kinds.rs` uses `mcp::Enforcement::message`. `primitives.md` rows added for
  `connections/mcp.rs` and `mask/review.rs`. `kira-data` `grid/privacy.rs` stays lane A's.

## Notes from O at hand-back

- D (from O): `lint:rules` `conventions` is red: `kira-studio/src/api/dynamic.rs:213` calls
  `Timestamp::now()` (N30). Take the time from `Clock` through the caller.
- F1-15 (window-visibility seam): served by gpui's `observe_window_visibility` and `Interval::while_shown`.

## Lane A, open

- To O: `grid-commit-in-flight` "a dock edit made while a commit is in flight is refused" uses web-only
  `domClick`, so its pending key cannot pass on GPUI. Needs a driver-neutral click that keeps focus.

## Owner answers, F2 and F3/F4 (O)

- Docker exec transport: built. Implement `kira_core::terminals::Transport` (`feed` is `DOCKER_EXEC`), call
  `TerminalStore::use_transport(tab_id, Rc<dyn Transport>, cx)` before the `TerminalView` opens, then `set_launch`.
  `write` gets raw bytes (encode there). Closing the tab calls `close`. `base64` as granted before.
- Script-run tab badge: done. `kira_core::runs::RunList::shared(cx)` is the one live run list (`runs(cx)`,
  `state_of(id, cx)`); the tab hook and the status item read it.
- Terminal tab header: `Slice::tab_header(&TabRecord, win, window, cx) -> Option<AnyView>`, any tab kind, asked once.
- Tree row height: override `TreePanel::row_height(&self, cx)`.
- Move to collection: `kira_core::view::collection_menu::{move_to_collection, MoveToCollection}`; `kira-api` uses it.
- Spec lock chain gap: `specLock.ts` passes on the tip. `list-keyboard-docker` patch: served by `ee8f53bee`.
- Config-file dialog: draft leaf logic is already shared (`kira_studio::environments::config_form`; `kira-ops` depends on
  `kira-studio`). The dialog shell and save/conflict draft state are not extracted yet. Open.

## Lane A, definition view (A4 part)

- To C: `kira-connect/src/row.rs` lost its local `column_type_icon`; it now calls
  `kira_studio::glossary::column_type_icon`, shared with the definition view.
- To C: `kira-connect/src/filters_dialog.rs:325` and `:431` call `Mark::data("state", ..)`, which `Mark::data` refuses
  with an `assert!`.
- To wire: `lint:rules` `conventions` is red on the chapter tip: `apps/kira-space/cmd/wirerecord/docker_test.go:52`
  (N23, comment over 100 columns).
- To O: `primitives.md` rows for `kira-data` `text_find` (find bar over one `Editor`) and `view` (`view_head`,
  `disconnected_panel`, `command`, `reconnect`, `node_tab_methods!`).
- To O, done in lane: `kira-editor`'s line probe marks each highlighted range `editor-token`.

## O, after O2

- Exec approvals are in. Still pending: 12 specs need the "Studio MCP exec" settings pane (no P962 slice lists it),
  3 assert web classes (`toHaveClass`, `.font-data`), 1 needs editor kept-range marks, 1 needs the kept-variables pane.
- `lint:rules` `conventions` is red at `apps/kira-space/cmd/wirerecord/docker_test.go:52` (N23). Go owner's.

## Lane A, documents view (A3 part)

- To O, done in lane: `kira-ui` `forms::input` draws the prefix through `mark::text` (a spec failed on the unrecorded
  text).
- To O, done in lane: `kira-studio` declares `serde_json` `preserve_order` itself; `celleditor::iso_utc` is public.
- To O: `primitives.md` rows for `kira_studio::document` (EJSON tree and shell text) and `kira-data` `pager` (page
  controls), `committed` (sibling-tab reload), `view::{on_view, detail, menu_item}`.

## Lane A, documents view (history, page find)

- To O, done in lane: `kira-ui` `forms::input` marks a prefixed field `field-box` and its words `filter-label`; the GPUI
  driver reads `data-tabindex` as `tabindex` (lock row in `p962-a.json`).
- To O: `primitives.md` rows for `kira-data` `doc_list` (document list) and `filter_history` (filter history popover).
- To O: `http-raw.spec.ts` "Http raw — the editor" is red on the chapter (`text no mark records: "Added"`), also with
  the lane's `input.rs` change reverted.
- To O, stream D: `http-raw` "the editor" and no-edit Apply pass every assertion up to the end; both are red only on
  unmarked wrap pieces from field table cells ("Added", "dded", "ept "). Final cells are wide (name 407 px, value 679
  px), and a minimum cell width or a flex-column cell in `kira-ui` changes nothing, so the width guess is wrong.
  Inference: an auto-grow `gpui-base` textarea gets one narrow measure pass. Needs the owner of `kira-ui` cells or of
  the test host's wrap filter (`mark::wrapped_rows`).
- Web-only: `ui-leftovers` "filter history: pin toggles the row" asserts `toHaveClass`; stays pending.
- `lint:dup` is red on the chapter: `family.cache` 107 (baseline 106), `rs.prod` 1048 (baseline 30).

## O, after O3 and part of O4

- Landed: Hosts, Shared config (pane, toast, review window), Git and Capture panes, capture popup, opened-files
  window, unsaved-file prompts. `primitives.md` rows for lane A are in.
- Waiting on other streams: `module-actions`, `module-state`, `modules`, `panel-find`, `panel-resize` (Automations and
  ADE panels).
- Stay pending on Linux: `shortcut-hints` Mac rows, the `capture` hint `⌘⏎`, the `settings-capture` recorder (Ctrl
  beside Cmd). `opened-files` "a later open" and `config-sync-repos` copy need a git stream mock and the repos view.
- No blame status item exists, so the files window's status bar is empty.
- Open (O): `lint:dup` `family.cache` 107 against 106 and `rs.prod` 1079 against 30.

## O, after O5 and the first B3 part

- O5 landed: passing keys unlocked; dialogs record `dialog-content`, `dialog-overlay`, `dialog-title`, the palette `command`.
- O5 left pending, shared causes: data text outside the catalog (the web skips `.font-data`; GPUI marks have no such
  flag, owners of `kira-data`, `kira-shell`, `kira-ui` cells); split handles record no hover or drag colour
  (`resize-handle-color`); the rest wait on unbuilt ADE, Automations, Docker, gRPC and git views.
- Config-file dialog shell and conflict draft: not extracted. Both copies are in `kira-connect` (C) and `kira-api` (D),
  which O may not edit while their session is paused. Wanted in `kira_core::view`: dialog guard, conflict bar, apply queue.
- B3 part landed: checkout from the commit menu, the blocked-checkout and pull-after-checkout questions (`kira-git`
  `prompts.rs`).
- B3 left: pull, push, stash and auto-fetch toolbar buttons; force-push and pull dialogs; uncommitted-changes strip,
  working pane, stash tab. Commit menu still lacks New branch, New tag and Create worktree (B4).
- B4, B5: not started.

## Lane A, key-value, browse and S3 (landed)

- To C: `kira-connect` edited additively. `row.rs` `node_icon` calls `kira_studio::glossary::node_icon`; the bucket row
  menu has "Upload file" (`kira_studio::objects::upload_item`), with `Uploads` passed through `ProjectPanel::new`.
- To O, `primitives.md` rows: `keyvalue::KeyValuePane`, `view::{write_gate, confirm, row_values, connected, session,
  outdated}`, `find::no_matches`, `pager::page_size_of`, `run_state::observe_ops`, `glossary::node_icon`,
  `objects::{Uploads, upload_item}`.
- To O: rows read under an older connection session count as stale in browse and key-value (`view::outdated`). Grid,
  documents and definition still compare the status only.
- `studio/s3-object-edit.spec.ts` stays pending: it blurs through `webEval`. Both cases pass with that line replaced
  by a click on `keyvalue-status`; needs a driver-neutral blur.
- The key-value edit popover takes a textarea: a single-line `gpui-component` input drops tabs and line breaks.

## Lane B, after B3 and the first B4 part

- Landed: toolbar (pull, push, stash, force push), uncommitted strip, working and stash panes; branch, tag and stash
  menus (commit row, ref badge, branch list) with new branch, new tag, rename and stash-branch dialogs.
- Left in B4: worktree create and remove (`createWorktreeHere` in `ref_menu.rs`, commit menu), repository list, config
  form, script picker, services. B5 not started (`reviewBranch` menu item lands with it).
- Additive changes in lane B crates: `kira_graph::working_node`; git-state `Working` follows `repo.changed`.
- A git dialog must register a layer (`RepoGraphView::sync_dialog_layer`, `DialogView`). Without it, the discard
  confirm and the dialog take focus from each other and the host hangs.
- Untagged catalog text in the commit detail (`file-filter` name, `file-tree-status` letters) keeps
  `copy-coverage-git` "commit detail and the row menus" pending.

## Lane A, after A2, A4 to A6 (at cc490a80b)

- `kira_ui::list::virtual_list` keeps focus on the list (`activedescendant`); `list-keyboard.spec` databases cases (keyvalue, browse, stream,
  console key-value result, saved queries popover) need focus and `tabindex` per row. Frozen crate and `gpui.ts`. Open.
- `copy-coverage.spec` stream view: the GPUI scan (`SKIP_MARKS`) does not skip data cells as web skips `.slick-cell` (`stream-headers`),
  and the find tooltip's `kbd` has no `-shortcut` test id. Open.
- Web-only driver calls keep these pending: `sqs-poll-visibility` read-only case (`blur`, passed with Tab instead), `s3-object-edit`
  (`webEval`), `grid-commit-in-flight` dock edit (`webPage`). Open.
- Stream filter has no calendar button (`stream-filter-timestamp-calendar`): GPUI has no date-time picker. Open.
- `console-large-result` document, tabular, documents and key-value cases: still pending, not tried (disk under 4 GB). Open.
- Shared, B4: Go `gitsession.OpRequest.Force` dropped `omitempty` so GPUI sends `force: false` as the web does
  (regenerated `kira-wire` and `wireschema`); `GitSession::switch_to`.

## Lane A open items, fix pass (at ed2fa6f30)

- List focus: browse, key-value, stream and saved queries pass (`ListHandle::row_focus`). Console key-value result stays
  pending: the GPUI console draws no key-value page (`console/run.rs` maps it to `Body::Page(None)`). Open.
- `copy-coverage.spec` stream view: the `kbd` item is fixed; only `stream-headers` data text fails. Web skips
  `.font-data`; GPUI marks have no data flag, and the scan was not changed. Open.
- Docker's `RowFocus` (`kira-ops`) can move to `ListHandle::row_focus`. Paused session's crate. Open.
- P961-2 and P961-3 (requests-P963-wire.md): served.
- `lint:dup` inside `kira-data`: 31 pairs down to 17 (mostly `DataView` not on `PageHost`, and `use` blocks). Open.
- Shared, B4 repo list: `VirtualList::drag_only` / `TreePanel::DRAG_ONLY`, `tree::row_shell_marked`, `hue::{CHOICES, label, resolved}` (`kira-connect` file form uses them; `kira-api` still has its own list), `context_menu::defer_shortcut` (the `kira-api` and `kira-connect` panels can adopt it).
- Request to O, B4: unmocked `GitService.AppInit`/`RepoOpen` fail a GPUI spec where the web driver only logs (`list-keyboard` git repo list passes every step and fails on this alone; also several `repo-workspace` and `color-rails` cases).
- Blocked, B4: config form, script picker, services and the repo menu's "Configure" need the ADE Repos page (`kira-ade` has none; slice E4).
- Request to O, B4: the GPUI driver knows no `aria-valuenow` mark attribute (`repo-resize`, both cases).

## E4, Repositories page (landed; for lane B)

- `kira-ade` has the Repos tab (list, identity, remove, hide, scan folders, other files). Lane B, config form: set the
  `kira_core::ade_pages::RepoFileSlot` global (returns the view and a `dirty` closure); without it no editor shows.
  Then `ade-repos` "selecting a repo" and "leaving with unsaved edit", and `repo-config-*`, can be unpended.
- Lane B: Git start import and repo row "Configure" call `kira_core::ade_pages::ReposAsk::ask(window_key, repo_id)` and
  set mode `ade`.
- `kira_core::view::swatch::swatch_row` is new; `kira-connect` `file_form.rs` swatches can adopt it. Open.
- To O: `ade-repos` "folder Hide all" fails only on the unmocked `setFolderHidden` reply (web driver logs it); "ADE empty
  state" reads `data-state`, which no mark has. Open.

## Lane B, B5 writer

- Landed: review tab, commits, files, comments, `reviewBranch`, resize values, git-open mocks in repo specs, copy coverage.
- Shared changes (additive): driver reads `data-tabindex`, `-posinset`, `-setsize`, `-value{now,min,max}` as their attributes;
  tree virtual lists declare `Role::Tree`; `kira_ui::forms::sync_placeholder`; `SplitPanes` handles report their values;
  `kira_review` `Item.check`, `TreeEvent::Check`, `ChangedFiles::embed` and review marks; `view::load_more_label`.
- To O: `sync_placeholder` needs a `primitives.md` row; `kira-connect/src/file_dialog.rs` has a private copy.
- To G: `lint` fails on the chapter tip, `very complex type` at `kira-core/src/ade_pages.rs:39`.
- To G: no `automations-panel` mark (two `review-module-state` cases); `git-bound-review` review window, `list-keyboard`
  task file and repos page, `color-rails` band cases need `ade-tab-repos` or the ADE windows.

## Stream C, C4 writer

- Shared changes: `kira_core::windows::Windows::key_of` (additive); `RepoFileSlot` builder named as a type (lint).
- To kira-ui: a discard confirm paints under a dialog opened inside Settings (both `Z_DIALOG`; the nested one defers
  later), so Discard cannot be clicked (exec rule dialog, and any settings-pane dialog). Confirm needs a higher
  priority. One `approvals-exec` case waits on it.
- To kira-ui: a button's chord chip joins its label without a space ("Lift for this queryCtrl+Enter").
- To harness/specs: `toHaveClass` (`approvals-exec`, `studio-mcp-settings`), `toHaveJSProperty` (`dbmcp-preview`) and
  `dragAcross`/`webPage` (`studio-mcp-copy`) are web-only.
- To kira-editor: `FittedCode` has no range marks, so kept names in a request body draw no `editor-kept`
  (`dbmcp-kept-params`, `approvals-exec-kept`, `e2e-exec-kept`, `e2e-cross-mcp`, 5 cases).
- To harness/specs: class selectors in `approvals-exec-layout`, `webPage` in `e2e-concurrency` and in the leak checks of
  `e2e-user-value`, `toHaveClass` in `mcp-prepare` and `approvals-exec-cli` are web-only.
- To F4: the `script.run` approval kind is unregistered (one `approvals-sections` case).
## E4, task.create and Agents page (landed)

- Shared, additive: `kira_core::view::config_secrets::ConfigSecrets` (`kira-api` `environments/secrets.rs` can adopt
  it; needs its `primitives.md` row), `GuardedDraft::base_hash`, `kira_markdown::hard_breaks`; `Markdown` states its
  plain text unseen in recording builds, so specs read documents.
- Left in E4: workflows page and tab, `ade-v2-dialogs`, board rows (orchestrator badge and children), port links in
  settings (G3). E1, E2, E3, G3, G1, G2 not started.
- `ade-repos` against `kira-git` `repo_list.rs` duplication (writes, remove confirm) still to move to `kira-core`.
- `lint:dup`: `rs.prod` reads 1339 (1079 at the last note), `family.cache` 107; no clone is in the new files.

## Lane B, B6 writer

- Merged: `RepoFileBuilder` alias; Git start import and repo "Configure" open the Repositories page.
- Not merged: repo settings form on `stream/p962-b6-config`. Lint clean; 9 of 31 cases in `ade-repos`,
  `repo-config-form`, `repo-script-picker` pass. All 14 `ade-repos` fail on unmocked `repoConfigForm`, so it cannot merge yet.
- Needs the user (auto mode denied the edit): default `repoConfigForm` mock in `adeV2Control`; `selectOption` in the
  GPUI driver plus a select value mark; `kira-ade/src/repos.rs` scroll mark (likely cause of "not visible" on
  `repo-env` script mode and `repo-file-save`, unproven).
- Open on that branch: `primitives.md` rows (`ConfigDraft`, `config_form`, `LineMark`); `lint:dup` clones of
  `config_draft` with `kira-connect/src/file_dialog.rs` and `kira-api/src/environments/dialog.rs`.
- B7 landed: diff blame (`DiffView` caret, `Diff::line_suffix` vendor patch), focused review row after a wheel scroll,
  file tree and branch picker keys, review sidebar without an open reply.
- Left: diff-tab review threads, not started. Web `reviewDecorations.ts`, `ReviewThread.vue`, `reviewSource.ts`
  (about 1,360 lines) need their own plan; `ade-v2-review*` specs that cover them open the ADE review window, which
  GPUI does not have.
- Left: `color-rails` linked worktree tab colour; `list-keyboard` task file tree cases.

## E1, task panel frame and header (landed)

- The panel lives in `kira-ade` (`panel.rs`), not `kira-ade-task`: it reads the plan's cards and status cells, and one
  slice cannot use another.
- Shared, additive: `SplitPane::divider_testid`, `split_panes` reports sizes after a keyboard resize too,
  `InlineEdit::sync`; two `kira-core` clippy fixes.
- Main tab holds step, waiting-on and estimate (`estimate_line` shared with the card popover, `InlineEdit::cancel` restores
  its text). `ade-v2-row-actions` last assertion scoped to the popover (spec-lock `p962.json`).
- To E: web selects a task on a card right-click; GPUI does not.
- Left in E1: tabs, Main tab links, agents, branches and children, header actions and forward bar, Activity, row, menu,
  step, links and rules specs. E2, E3 and E4's workflows page, dialogs and board rows not started.
- To kira-editor: `FittedCode` has no range marks, so kept names in a request body draw no `editor-kept`
  (`dbmcp-kept-params`, `approvals-exec-kept`, `e2e-exec-kept`, `e2e-cross-mcp`, 5 cases).
- To harness/specs: class selectors in `approvals-exec-layout`, `webPage` in `e2e-concurrency` and in the leak checks of
  `e2e-user-value`, `toHaveClass` in `mcp-prepare` and `approvals-exec-cli` are web-only.
- To F4: the `script.run` approval kind is unregistered (one `approvals-sections` case).
## Stream C, C5 writer

- Proof window lives in `kira-data/src/proof/` (it draws with the grid and document list there). Shared, additive:
  `kira-data` now depends on `base64`, `kira-backend`, `kira-markdown`; `ListState::nested_open`; `TabSpec::icon`;
  `kira_core::view::dialog_host::{guarded, run_later}`; `ApplyQueue` and `Source::text` in `behaviour/draft.rs`.
- To harness/specs: `data-state` is refused by `isMarkAttribute`, so two `proof-stale` cases cannot read the stale
  marker; `proof-window` "open, reveal and delete" has no mock for `kira:proof:openFolder`/`revealFolder`.
- To kira-markdown: tables carry no `row`/`cell`/`columnheader` marks and diagrams show no `diagram-slice`/
  `diagram-label` in the test host (four `proof-markdown` cases).
- To kira-ade: the task band title bar (`ade-task-band`, `title-drag`, `proof-task` name) lives in `kira-ade`, which
  `kira-data` cannot use; it needs a shared title bar (four `proof-task-band` cases).
- Left in C5: screenshots (menu, status strip, `proof-copy-all`, two `proof-window` shot cases), saved view state
  (scroll, selection, expansion), cell editor dock and grid copy menus.


## E1, links strip and forward bar (landed)

- `kira-ade/src/links.rs` (strip, card, add popover) and `forward.rs` (bar). `watched!` is now crate-visible.
- Card right-click already selects the task (`plan/menu.rs`); the earlier note was stale.
- Left in E1: tabs with Activity, agents, branches and children, header actions, row, menu, step, details and rules
  specs; the link card's origin-session button (needs the Sessions tab). E2, E3 and E4's workflows page, dialogs and
  board rows not started.
- Link and forward cases still pending: `toggle_group` marks no `data-state` (1), Activity tab (3), `webPage` paste (2),
  harness `blur`, `:focus` selector and `aria-describedby` (3), section header heights differ across columns (1).
- `lint:dup` `rs.prod` reads 1501 against a baseline of 30; no clone is in the new files.

## E1, panel tabs and Activity (landed)

- `kira-ade/src/activity.rs`: Main and Activity tabs; notes and handovers (add, edit, copy, clamp), Timeline and
  Show all toggles, task records. New seam `kira_ui::controls::clamped`; `Markdown::flush`.
- `lint:rules` green: the `panel.rs` `expect` (the helper's `kira-ade` item) and the `links.rs` colour literal are gone.
- Left in Activity: proof entries and DB audit (the three pending Timeline cases wait on proofs), origin-session and
  open-review buttons (Sessions tab, review window), archived task view.
- Left after it: Sessions tab (third panel tab, count), agents, branches and children, header actions, row, menu, step,
  details and rules specs; E2, E3, E4 as before.
- Web-only or elsewhere: rich-editor and `ade-notes-toolbar-btn` cases (notes are plain Markdown by decision);
  `strong` and list marks in note bodies are `kira-markdown`'s.

## O, shell rest pass

- To the second session, privacy bug (`kira-api`): `TabsStore` emits `TabsEvent::Received { incognito }` and nothing
  handles it, so a private tab handed over from another window arrives not private and is saved
  (`tab-window-move` incognito case).
- To the second session (`kira-connect`): "Copy name" announces nothing; the exec docs link calls `OpenExternal`
  itself and announces no failure; `ConfirmDialog` leaks at teardown in `copy-wording` delete connection.
- Served: discard confirm over a nested dialog, `sync_placeholder` row (`kira-connect` `file_dialog.rs` may adopt it).
- Open (O): `resize-handle-color` needs the pointer handle's mark under `with_handle_appearance`; chord chip joins its
  label without a space; driver-neutral click and blur for specs.

## E2, Sessions tab slice 1 (landed)

- `kira-ade/src/sessions.rs`: third panel tab with count, running strip, terminal pane (claim, Show, missing), tab menu
  (Restart, Close, Copy ID), panel action errors, seen marking; `kira:adetask:openSession` is heard by the status item.
- Shared, additive: `TabSpec::count`, `TerminalView::without_autofocus`, count badge padding `S_2`; `adeV2Control` mocks
  terminal claim and resize (spec-lock `p962.json`).
- Left in E2: sessions menu, task launch menu, phone hold overlay, host-link banner, `mobileOpenLaunch` focus and unseen
  cases, services, sandbox, setup, script. Main tab sessions list and branch-row click go with branches.
- Web-only: `ade-v2-panel-tabs` "Main holds the links" uses `taskLayout`'s web `expect`.
- To wire (P963): `lint:rules` `conventions` is red on the tip: N23 `cmd/genwire/rust.go:84`, and spec-lock rows missing
  for `ade-v2-orchestrator`, `studio/{api-secret-reveal-isolation,api-variables-form,api-variables-matrix,collections,
  settings-apply-on-save}.spec`, `studio/support/tabMove.ts`, `support/gitStreamMock.ts`.

## O7, split handles, chord chip, full-run failures

- Needs the user: the 3 `scrollbars.spec.ts` scenarios are browser-only (DOM probes), yet `61a866c19` dropped their
  pending keys. `@web` is at its ceiling (158 of 158) and tags in `scenarios/` are not counted. Choose: raise the
  ceiling, restore the 3 pending keys, or write a GPUI twin.
- Open: `console-large-result` huge cells fails alone too (578 ms of 500 ms) at load 8 on 4 cores; rerun on an idle box.
- Not started: driver-neutral click and blur, `color-rails` linked tab colour.

## Review writer handover (stream/p962-r1)

- Landed: R1 (`1ad905c6a`, `54434d26c`), D1 (`d038efc8f`, `d986a5e69`). Not started: D2, D3, D4, R2 onward.
- D1 API: `DiffView::{set_inline, step_change, can_step_change, land, reveal_line}`; `DiffSpec.review`
  names the list a diff crosses files in. `set_marks` and `selected_range` come with D2, their first caller.
- D2 still needs two vendor hooks: app content in place of one line number, and a row before a line
  (annotations without padding or border). `Diff::line_number(bool)` exists, so name the first otherwise.
- When unpending `ade-v2-review` "the diff layout toggle": it asserts class `side-by-side`, a Monaco
  class. Port to `data-layout` on the diff editor, with a spec-lock row.
- `repo-workspace.spec.ts`: 21 of 23 fail on `test:ui:gpui` at `be3ce9d86`, without review changes
  (rows never list). They are not in `gpui-pending.json`. `studio/http-history.spec.ts` "restore, and
  the storage notices" also fails (no status bar); not compared against a base.

## E2, sessions menu and Take over (landed)

- `kira-ade/src/sessions_menu.rs`: Sessions dropdown, Take over (retries while the worktree prepares), stopped-session
  reveal, row menu; Restart and Close are ops with chips. All 12 `ade-v2-sessions-menu` cases pass.
- Shared, additive: `combobox` `rows`/`unranked`/`searchable`/`on_row_menu`, `point_popover` `width`/`body_focus`.
- `kira-wire/tests/contract.rs`: dropped the `expect_used` allow that failed `lint:skips`.
- Left in E2: launch menu, phone hold overlay and host-link banner (`ade-tui-takeover`, 2 pending), services (with the
  take over services gate), sandbox, setup, script; archived Resume. `ade-v2-sessions` keyboard-focus case still pending.

## O8, scrollbars, blur, linked tab colour

- Landed: grid thumbs show only under the pointer or while held; `locator.blur()` and `blurFocused` work without a
  DOM; a linked worktree's tabs take its repository's colour (`CodeRepos` now holds the worktree links).
- Needs the user: `scrollbars.spec` "a nested scroller" stays failing on GPUI. Plain panes draw no scroll thumb, so
  there is no nested pair of thumbed scrollers to drive.
- `color-rails` linked tab case stays pending: worktree rows need bound `GitService` answers, which the git stream
  mock does not serve without a DOM.
- `grid-commit-in-flight` dock edit: on GPUI a click on Commit with the cell dock open leaves the button enabled,
  with no dialog or toast (`kira-data`; web `domClick` also not yet served).
- Stale mocks fail the boot on GPUI: `preconnectDelaySec` (`ipc/sqs` fixture, `sqs-poll-visibility`), `workspaceId`
  (`grpc-request`, `http-request` D16 and header cases).
- `console-large-result` huge cells passes at load 4 to 11: 393 ms load, 443 ms scroll, of 500 ms.
- P963-10 done (`lint:crates` green). P963-11: gallery and `icon` tests pass;
  `working::tests::files_follow_the_selection` still fails, as its setup installs the client but not the hub
  (`testing::window` does both). The fix is in the test, so it is left for whoever may change it.

## E2, services gate Run button (stream E to the `kira-ops` owner)

- `kira-ade/src/services.rs` asks before a start (agent, branch Start, take over) but draws no Run button per
  stopped service: the run dialog is private to `kira-ops` (`automations/dialogs.rs` `RunRequest`).
- Ask: a `kira-core` ask (like `ade_pages::ReposAsk`) carrying script id, task, branch and prefill, opened by
  `kira-ops` as the run dialog with task and branch fixed. The gate then adds the button and closes unstarted.

## ADE writer handover (stream/p962-e13)

- Landed: Main tab branch list with branch menu and forms; "Run a script" task menu item (new `RunAutomation`
  action, served by `kira-ops`); archived task panel (read-only links, Activity and Sessions, Restore, Resume).
- Non-ADE-review `ade*.spec.ts` with pending included: 423 pass, 186 fail, all 186 listed. Nothing unlisted fails.
- Blocked on the repo settings form (waits for the user): `ade-v2-repo-script` "invalid Run script reference".
- Not started: task parent chip and children, header actions (More, Archive, Files), agents, proofs and DB audit,
  notes, timeline rest, artifacts and details-files, E1, E3, E4, R8, F4, G3, run dialog's ADE fields and task
  automations block (`ade-v2-automations`), branch rows' sessions, host notices, board row hover menu.
- `ade-v2-archived` "opens on Activity, read-only" asserts `[contenteditable]`, which GPUI marks do not have.
- Archived panel lacks the parent chip and the link card's origin-session button.
- Seen failing, not ADE and not listed: `operations.spec` 2, `operations-db.spec` 6, `settings-ops-merged` 1,
  `studio/data-view` 1. Git repo list `repo-order` "Alt+ArrowUp ... moves nothing" was left (not ADE).

## Stream p962-r3: review and task Files windows

Landed: R2, R3, R5, R6, R7, R4, F1 and F2 (one commit), F3. Both windows live in `kira-review-window`:
`kira-ade*` belonged to another writer. Not done: R8, F4 (`kira-ade`), D2, D3, D4.

Open:

- **`specLock` per-commit rule fails on two pushed commits**, 03346b8f3 and 96f32e631: each adds a lock
  row beside product code. History is pushed, so no forward commit clears it. Needs the user.
- `support/taskWindowTitleBar.ts` still reads `padding-left`. The edit was denied by the permission check, so
  "the title bar follows the task window structure" (review and Files windows) and "an archived task's window
  shows the kind only" stay pending. Needs the user.
- "a window booted with the target shows its task and branch row": `title-drag` reads the band colour, not
  transparent.
- "the header icon opens the task Files window once": reads `class` on the `kira-ade` header icon.
- "a focus refetch with a new hash while dirty shows the conflict strip": `visibilitychange` needs a browser.
- A search hit opens its file at the line; the web also selects the matched columns.
- Review agent pane: Start has no services gate or setup-wait retry, which only `kira-ade` has.
- `repo-graph-failures` "a stopped auto-fetch shows the marker" and `repo-review-interaction` "the Review
  pane shows each comment kind, state and the agent reply" fail here and are not listed as pending.

## Handover, git screens and review/Files writer

Landed: the two unlisted failures (stale mocks); a task files search hit selects its columns; reread of a repo file
when its tab returns; persisted git panel tab; kept scroll in the changed-files tree; review sync pill marked
`data-sync` in both apps; commit grid row label; comment list refresh spinner; scroll mark on the refs popover list;
file row menu in an expanded review commit; `*-content` mark on the picker popup.

Not done:
- Review agent pane Start has no required-services gate or setup-wait retry. The owners are `kira-ade`
  (`services.rs::ensure_services`, `launch.rs::when_prepared`), another writer's crate. Move both where
  `kira-review-window` can use them; do not copy. Web: `sessions/useAgentStart.ts`.
- `repo-config-*`, `repo-script-picker`, `repo-services`, `ade-v2-repo-script` Run script case: wait on the unmerged
  repo settings form (`stream/p962-b6-config`).
- `kira-ade` owned: `git-host-provider`, Review code hand-off and shortcut (`review-agent`, `review-open`, R8),
  task Files header icon.
- D2 to D4: thread, mark, comment and uncommitted-diff review cases.
- `review-module-state` first case: scroll now kept; the selected row is out of view and the GPUI list draws no
  overscan (web draws 8 rows). Needs overscan in `kira_ui::list`.
- `repo-floating-geometry`: the context menu snaps inside the window where the web flips it above the point; the
  picker popup ends 7 px past a very narrow window. Both shared overlays.
- `ade-v2-review` pane handle cases read `localStorage`, which the GPUI driver only returns on close: needs a live
  storage read in the driver and `kira-testhost`.
- Other review port work: `toHaveClass`, `webPage` and `padding-left` checks; diff layout toggle to `data-layout`;
  `review-follow` rows out of view (same overscan gap or missing reveal, not checked); blame on the modified side
  asks line 1, not 2 (`review.spec` 308, `review-working` 124).
- `ui-leftovers-git` branch picker asserts a class.
- Title bar and title band cases: `taskWindowTitleBar.ts` edit waits for the user.

## Handover, git screens and review/Files writer, second pass

Landed: task diff blame through `AdeTaskService.TaskFileBlame` (`kira_review::TaskBlame`); selecting a changed file
opens its folded folders; the two off-screen row cases were virtualisation only, the specs now scroll; context menu
flips as the web does and the picker popup fits a narrow window; live `localStorage` read on the GPUI driver
(testhost `storage`); diff layout, toggle state and picker trigger look read as facts both apps give; picker
triggers take the control height; `border-radius` on GPUI marks. Git graph "No repository open" was a fixture gap
(`hidden`, decoration `index`/`isHead`, `githost:providers`), not a restore bug. These supersede the matching
"Not done" lines above.

Not done:
- `ade-v2-review-since`: all five cases. Four read the reviewed rail, which the GPUI diff does not draw (`mark`
  slice, D2 to D4). "an added file colours every line the same" finds no line `three` in the GPUI diff: not
  examined, possibly a product gap.
- `windowEvent` cases ("the review dialog resizes from its edges", "a deleted file restored on disk switches to a
  diff", the focus refetch): need window activate and deactivate commands on the GPUI driver.
- `padding-left` and title band cases: wait for the user.

## Handover, ADE writer (p962e14)

Landed: task parent chip and children; More, Archive and Files header actions; main and task agents; proofs and DB
audit; notes and timeline; artifacts and details-files; run dialog ADE fields and automations; branch row sessions,
host notices, row menus; archived parent chip and origin session; Start gate and setup wait in the review window;
git-host-provider; Review code hand-off and shortcut; review r3 I4, I5, M12 to M18, M20, M21, M35, M36. These
supersede the "`kira-ade` owned" and Start gate lines above.

Not done:
- M19: board and repos are shared with the cache now; `sessions` still copies per call, and `PlanModel` is still built
  per notify.
- M37, M38: wait for the other fixer.
- `specLock` fails on the chapter tip: `ade-v2-review-working`, `ade-v2-task-file-edit` and `ade-v2-task-files` specs
  changed with no lock row (commits of 2026-12-24T22:32Z). Their writer adds the rows.
- `card-icons` hover case and other `toBeHidden` checks on hover actions: `kira_ui::style::revealed` sets opacity,
  which GPUI marks do not record. Needs the mark layer or testhost.
- `ade-v2-archived` "opens on Activity, read-only": GPUI marks have no `contenteditable`. An editable editor could
  record a data flag that the driver maps; needs a `kira-ui` mark change and the driver.
- Driver gaps behind other pending ADE cases: `data-state`, `aria-current="step"`, `evaluateAll`, `class`,
  `padding-left`, line clamp, `webPage`, rich editor (notes are plain Markdown).
- Not looked into: `task-menu` Shift+F10 case (menu opens on inspection, the second key press shows none), timeline
  status chips "clipped out of view".
- Repo settings form test support still waits for the user.
- Fix3 writer, non-ADE r3 findings: I1-I3, I6, M1-M11, M22-M34, M37 fixed, lock rows added. M38 done except the
  `repo_label` pair (needs `kira-ade` `plan/model.rs`). `mask-image` check not restored: GPUI marks carry no style.
- Open in `kira-ade`: `ade-v2-review-uncommitted` "nothing to review stays disabled" fails on the chapter tip;
  `lint:rules` N23 at `draft_editor.rs:17`.

## Handover, ADE writer (p962e15)

75 ADE cases remain pending (from about 97 at start, plus the unlisted ones taken first). Supersedes the list above.

Landed: partial archive and Repositories-ask loop fixed; panel band gap, task menu key, timeline chips; `current`,
`href`, `field` slots; link card padding; editor accessible name; terminal root mark. Web runs green for the changed
specs, the mobile timeline spec included.

Found:
- Web `runningOrchestrator` never matched: it filtered on `stepId`, which the wire does not send. Now `branchId`.
  Still differs from Go (TUI mode and empty `name`, `mailbox.go`): `name` is not on the wire. `sessionView.ts`
  `stepName` reads the same missing `stepId`.
- GPUI rem is 12 px (the theme font size), the web's is 16 px: every rem padding and gap is 0.75 of the web's. Only
  the link card is fixed here. For the look owner.

Open, by cause:
- Review diff marks, threads and gutter not drawn (about 28): slices D2 to D4, not started.
- `ade-agent-port` (8): port dialogs not ported (slice G3); one case also needs `selectOption`.
- Rich editor or `contenteditable` (notes, handover, details-files, panel composer, archived): notes are plain
  Markdown by owner decision.
- `webPage`, no browser behind GPUI (paste, later, review-since, note copy, file-edit focus, dialog resize).
- Wait for the user: `padding-left` (task title bars), repo settings form (`ade-repos` 2, `repo-script`).
- Driver cannot read it: line clamp, `line-height`, `aria-roledescription`, `id`/`aria-describedby`, `class`,
  revealed opacity as hidden (card icons).
- Not diagnosed: `task-row` column geometry reads NaN; markdown editor Undo gives "r" (the testhost types
  `insertText` key by key); `task-files-window` title band colour.

## Handover, shared-specs writer (p962-shared)

37 cases in my specs remain pending, plus one unlisted failure. Errors are from runs on this chapter's tip.

Needs an owner or a product decision:
- Unlisted failure `scrollbars` "a nested scroller shows only while the pointer is inside it": `webPage: this
  page has no browser behind it`. The case injects DOM scrollers; GPUI draws thumbs only on the data grid. It
  left the pending list in 61a866c190. Choose: thumbs on GPUI panes, a `@web` tag (spec lock allows 158), or
  listing it again (raises the list).
- `copy-coverage` "plan board…" and "task panel, every tab": text in `kira-ade` not marked as data
  (`ade-base-marker` "search-schema", `ade-main-open-*`). For the `kira-ade` owner.
- `host-offline`, 3 picker cases: `has no value: not an input`, no `option` role. The GPUI host picker is a menu
  in `kira-ade/src/plan/add.rs`. For the `kira-ade` owner. The read-only banner case fails
  `[data-readonly="false"]` count 2, expected 1; not diagnosed.
- `agent-provider` "lists every provider": `selectOption: GPUI has no native select`. A driver `selectOption`
  that clicks the select, then the row, did not open the popup in the settings dialog (no rows drawn; cause not
  found: check by hand whether a user's click opens it).
- `ui-leftovers` "review code event… a window keydown does not": GPUI's Ctrl+Shift+R is the menu accelerator
  itself, so the keydown opens the review. "notes toolbar toggles": notes are plain Markdown.

Open, first error:
- `consistency`: `[data-testid="ade-view"] [data-slot="module-start"]` no element;
  `ade-estimate-unit-d` secondary tabs no element; swatch tooltip "Blue" no element.
- `color-rails`: `repo-worktree-row` no element (2); swatch `rgb(248, 142, 141)`, expected `rgb(62, 24, 24)`;
  connection row `data-hue` cyan, expected sky.
- `toast-placement`: no `[data-sonner-toaster]`; stack offset 874; `ade-task-branch-menu` not visible; no
  `corner-stack`.
- `list-keyboard`: `ade-repos-repo` no `aria-selected`; project and collections tree rows not focused; `no mock
  answers kira:history:get`.
- `ui-leftovers`: no `jump` link in `ade-files-markdown`; no `[data-slot="alert"]` on a failed review diff; no
  `confirm-dialog` on outside click; `http-dirty` stays after Ctrl+S; pane InlineState times out at 60 s.
- `shortcut-hints`: unmocked `GitService.AppInit`/`RepoOpen`/`kira:docker:*`; `view.run` and `form.submit`
  chords not drawn.
- `module-state`: `script-script-39` not drawn after the round trip; terminal output reads "".
- `terminal-file-links` (2): `webPage: this page has no browser behind it`.
- `automations-mcp` (2): `run-log` holds only the last lines, "line 2 of the log" absent.

Also seen: the variables matrix header paints its columns right to left, so mark order (and likely Tab order) is
reversed from the web's; `selection-colour` now picks the radios by id.

The GPUI rem fix (12 px against the web's 16) had not landed. Rerun `panel-resize`, `selection-colour`,
`consistency`, `toast-placement` and `agent-usage` after it; none of my changes compensates for it.

## Handover, shared-specs writer, second pass (p962-shared2)

Landed: scroll thumbs on the non-`kira-ade` scrollers (`kira-ui/src/scroll.rs`, row in `primitives.md`), dialog
focus pull-back, `select-row` marks with driver `selectOption`, one corner column for chips and toasts, request
Ctrl+S, discard prompt on the new connection dialog, colour swatches, tree row focus, tooltip chords, opened-file
column. The rem fix broke nothing in these specs. `host-offline`, `list-keyboard`, `shortcut-hints`,
`copy-coverage` and `terminal-file-links` have no unlisted failure at `07edf700ad` (101 passed).

Scrollbars: `kira-ade` scrollers have no thumbs yet, for its owner. GPUI thumbs overlay (no gutter). No
`families.ts` guard: a pattern cannot tell a scroller that needs thumbs from one that must not have them.

Still pending, first error:
- `automations-mcp` (2): `run-log` draws only visible lines, "line 2 of the log" absent. Needs a product decision:
  virtualised log against the spec's whole-text read.
- `module-state` automations: `script-script-39` count 0; the list draws only visible rows.
- `toast-placement` "clicks pass through": no `corner-stack`; GPUI places three blocks, no column element.
  "narrow window": `ade-task-branch-menu` not visible (`kira-ade`).
- `host-offline` read-only banner: `[data-readonly="false"]` count 2, expected 1 (GPUI inputs mark
  `readonly="false"`); next, no mark has `inert` (the GPUI terminal blocks input only, still scrolls); also
  unmocked `kira:mobile:launchOpened`.
- `ui-leftovers`: review code keydown (Ctrl+Shift+R is the accelerator itself); notes toolbar (plain Markdown);
  heading link, review diff Retry (`kira-ade` views); pane InlineState 200k rows times out at 60 s.
- `color-rails` (2), `consistency` (2), `list-keyboard` repos page: `kira-ade` rows (`ade-repos-repo` paints grey,
  has no `aria-selected`; no `module-start`; no estimate-unit tabs).

Seen, not mine: `bun scripts/checks/specLock.ts` fails on `kira-ui/src/mark.rs` and `mark/{element,fade,wrap}.rs`
at `07edf700ad`, changed without a lock row.

## Closure at 5c26ad6c0c

Supersedes every "Open" line above. Read from source, `gpui-pending.json` and the phase check log (green on `ff56fc2fad`); no
spec was run for this section. "Served" means the code or driver seam is in the tree, not that a spec was rerun.

Served:

- Carried from P961: console mounts the cell editor dock (`console/view.rs` `celleditor::dock`); `kira_editor::Editor::set_placeholder`;
  primary-key and foreign-key jump in `grid/fk.rs` (`interaction.spec` has no pending key).
- Spec lock rows, `lint:rules`, N30, `very complex type`, N23, `lint:dup` (`rs.prod`, `family.cache`, clones in `kira-data` and
  `config_draft`), `specLock` per-commit rule (`6518ef41c8`): the phase check is green.
- `primitives.md` rows of this file: there, or added with this section (config form leaves, upload menu item, node icon,
  drag-only tree rows, `defer_shortcut`). Crate-private `kira-data` seams take no row.
- List row focus and console key-value result (`console/view/keyvalue.rs`), list keyboard cases, `aria-valuenow`, data text in
  `copy-coverage` (`mark` `data-class=font-data`), `resize-handle-color`, web-only blur cases of `sqs-poll-visibility` and
  `s3-object-edit`, unmocked `AppInit`/`RepoOpen`: no pending key.
- Config-file draft logic: `kira_core::behaviour::{config_draft, draft}`, dialog shell `view::dialog_host`.
- Private tab handed from another window stays private (`TabsStore` calls `kind.received`, `kira-api` `request/mod.rs`).
- "Copy name" announces; exec docs link uses `external::open_announced`.
- Markdown table `Row` and `Cell` roles and diagram marks (`kira-markdown/src/stated.rs`).
- Task title bar `padding-left` (driver `style.ts` reads `data-padding-left`); repos page, diff review slices, `script.run`
  approval kind, nested-scroller thumbs, live `localStorage` read, Start services gate in the review window.

Served since: masking prompt (`kira-connect/src/masking_prompt.rs`); window visibility (GPUI
`observe_window_visibility`, Docker store, no `kira-core` seam); services "Run" button (`view/agent_start.rs`);
`FittedCode::set_tints` kept marks.

Stays open:

- Stream filter calendar button: `kira-data/src/stream` has none. Owner: main session.
- HEAD-against-worktree diff tab may go stale while kept: not re-verified, needs a run.
- `grid-commit-in-flight` dock edit, `proof-task-band`, `color-rails`, `host-offline`, notes and `contenteditable`, `webPage`
  and other driver gaps: each still has a key in `gpui-pending.json`. Owner: P966.
- `console-large-result` huge cells is load-sensitive (393 ms of 500 ms at load 4 to 11, 578 ms in one earlier run at load 8).
- `ConfirmDialog` teardown leak report: dropped. 60 of 60 confirm runs of `copy-wording` report no leak (load 9.5 to 5.4), also
  with the report-time teardown and with no clock advance after window removal; the harness leak case still fails a test.

## Lane ADE: repo settings, title bar, git cases

Served:

- Repository settings form (`kira-ops/src/repo_file/`, sharing `config_pane.rs` with the run file dialog), with
  "Copy for shared config".
- Task title bar `padding-left` and class list checks answer on GPUI; markdown heading link scroll; panel PR link role;
  `ade-view` mark.

Stays open:

- `repo-services` "adding a service" and `repo-script-picker` "an environment row": the target sits below the fold in
  both apps; `toBeVisible` on GPUI wants it scrolled into view.
- `modules` round trip: Git mode calls `GitService.AppInit`, which the spec does not mock. Owner: git module.
- Banded title bar `background-color`: the testhost gives the band quad to the `title-drag` mark of equal bounds.
- P965 L3 looks: not finished. Open: `ade-task` radius and border, branch row `data-depth` one off web, card and band
  width, icon tone ink and size, PR glyph 16 against 18, status cell and repos row radius, tooltip text size; states
  board narrow, session header with composer and launch dialog; screenshot pairs not all read by eye.


## Lane ADE: the three pending cases

Served: `repo-services` "adding a service" and `repo-script-picker` "an environment row" scroll their target into view;
`modules` round trip mocks the git and agent calls (both apps make them; only the GPUI driver fails on a miss). Banded
title bar `background-color`: no case fails on it now; `proof-task-band` passes it and stops later at the missing
`proof-shot` button.

## Phase close check

Every "Open" and "needs the user" line above, checked on the current tree. Default for a choice: what the Vue app does.

Fixed now (both fail without the fix, pass with it, on GPUI and web):

- HEAD-vs-worktree and uncommitted diff tabs read again when their tab comes to the front, as the web's remount does
  (`repo-workspace.spec.ts`).
- The definition view is stale when read under an earlier connection session, not only while disconnected
  (`studio/view-connection-drop.spec.ts`).

Served, no change: stream filter calendar button; grid and document staleness by session; Operations rows for automation
runs; files window blame status item; rem size; variables matrix header order; ADE scroller thumbs; every item the closure
and Lane ADE sections list as served.

Not P962 work:

- Branch row `data-depth` and the other look differences: P965.
- Wire gaps only the web app has, and shared-seam refactors (`lint:dup` green): no defect here; P971.
- Masking review and table-list UI: no new polish, the owner may drop both features.

`ConfirmDialog` teardown leak report: dropped, not reproduced (`e7c1f7cadf`).

Nothing above needs the owner.

