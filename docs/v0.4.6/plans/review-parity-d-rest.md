# Parity review, Step D: grid, graph, editor

Tip read: `d69e60721d`. Scope: `gpui-review-strategy.md` "Step D", the areas `review-parity-d.md`
left unread: kira-grid, the commit graph, kira-editor beyond its diff. GPUI app against Vue app, both
sides read from source. Nothing built, linted, tested or run, so scenarios are traced, not reproduced.

Paths: GPUI ones are relative to `apps/kira-space-gpui/crates/`, `vendor/` ones to
`apps/kira-space-gpui/`. `W/` is `apps/kira-space/frontend/src/`, `P/` is `packages/`.

Severity: High is wrong or lost data, or a broken main flow. Medium is a lost behaviour people use.
Low is the rest.

Counts: 1 High (G1), 8 Medium (G2 to G4, R1, R2, E1 to E3), 12 Low.

For the owner: E1, replace in the editor, is a dropped feature. SPEC.md and the plans read here hold no
decision to drop it. The rest are small differences to fix or leave.

## Grid

### G1 High: Tab in the in-cell editor types spaces into the value

- Web: SlickGrid's Tab and Shift+Tab commit the cell and go to the next or previous one. Insert row
  cells are native inputs, with Tab between them.
- GPUI: `kira-data/src/grid/edit.rs:45-87`. `CellEditor` is a `TextareaState` and captures only Escape
  and Enter. Tab stays bound to `IndentInline` (`vendor/gpui-base/src/input/base/state.rs:240`), which
  works in plain text (`input/editor/indent.rs:80-85`).
- Effect: Tab puts two spaces in the value, Shift+Tab strips leading ones. Blur then stages the
  changed value. Someone filling a row by keyboard stages wrong data.
- Fix: handle Tab in `capture_key_down`: stop it, commit, open or select the next cell; Shift+Tab the
  previous one.
- Fixed. Tab commits and selects the next cell, through the next row's gutter, as web does. In an
  insert row it opens the next input; web drops the input focus there.

### G2 Medium: Opening a cell does not select its value

- Web: `W/studio/views/grid/slick/editor.ts:75,88` calls `input.select()`.
- GPUI: `kira-data/src/grid/edit.rs:45-53` sets `default_value` and `focus` only. The caret stays at
  the start.
- Effect: open a cell with `42`, type `7`: web gives `7`, GPUI `742`.
- Fix: `select_all` after focus, as `kira-ui/src/forms/inline_edit.rs:227`.
- Fixed.

### G3 Medium: Refresh and commit jump to the top and drop the selection

- Web: `W/studio/views/grid/SlickGridHost.vue:1646` `applyPageAndOrder` never writes the scroll, and
  the load path in `state.ts` never clears the selection.
- GPUI: `kira-data/src/grid.rs:305-316` `show` calls `redraw(false)`, which reaches
  `GridView::set_source` (`kira-grid/src/view.rs:235-246`). That resets `top` and `selection`. Refresh
  and `reload_after_mutation` (`grid/edit.rs:592`) both go through it.
- Effect: commit an edit on row 400 and the grid shows row 1.
- Fix: `replace_source` when page, filter and sort are unchanged. Keep `set_source` for another page.
- Fixed. A read for the same page index, size, filter, sort and projection keeps scroll and selection.

### G4 Medium: Dragging a selection past the edge does not scroll

- Web: `W/studio/views/shared/slick/selectionModel.ts:19` `autoScrollWhenDrag: true`.
- GPUI: `kira-grid/src/rows.rs:170,272` extend the range from `on_mouse_move` over a cell only.
- Effect: a drag selects only the rows in view. Shift+click still reaches further.
- Known before as a gap to build (`P956.md:187`, `review-P961-e.md:16`), never as a decision to drop.
- Fix: a timer while the button is down and the pointer is past the body's edge.
- Fixed (`kira-grid/src/drag.rs`).

### Grid, Low

| Id | Difference | Web | GPUI | Fix |
|---|---|---|---|---|
| G5 | Tab and Shift+Tab move the selected cell in web only | SlickGrid `handleKeyDown` | `kira-grid/src/view.rs:459-556` `key` | Same step as the arrows; leave the grid at the ends |
| G6 | Insert row gutter shows "+" in web, a row number past the page in GPUI | `SlickGridHost.vue:158` | `kira-data/src/grid/source.rs:188` | "+" when `insert_id` is set |
| G7 | Untouched insert cells: blank inputs, all open at once, in web. GPUI draws italic NULL and opens one at a time | `SlickGridHost.vue` insert row | `grid/source.rs`, `grid/edit.rs` | Draw them blank. One open at a time is fine once G1 lands |
| G8 | Cmd/Ctrl+D duplicates for any selection. With a column selected, every row of the page becomes a staged insert | `SlickGridHost.vue:1431`, row selection only | `kira-grid/src/view.rs:499`, `kira-data/src/grid.rs:526` | Ask for a row selection |
| G9 | A column resize released outside the grid is not saved: the width stays on screen and is gone after reopening | SlickGrid binds the drag to the document | `kira-grid/src/view.rs:583,601`: `Resized` only on the grid's own mouse-up | Follow the pointer over the window, as `scrollbar.rs` does |

G5 to G9 fixed.

- G5: Tab follows web through the next row's gutter, which selects the row.
- G7: untouched cells are blank; one still opens at a time.
- G9: the resize press also redraws now, so the window listeners exist before the pointer leaves.

## Graph

### R1 Medium: The change request badge in a row does nothing

- Web: `P/git-ui/src/components/CommitGrid.vue:305,616-618`: a click opens the change request on its
  host and does not select the row.
- GPUI: `kira-git/src/badges.rs:138-169` draws the badge with no handler. `open_change_request`
  (`kira-git/src/view.rs:1341`) is reached from the refs popover only.
- Effect: the click selects the row and opens the detail pane. The detail pane has the link, so the
  request stays reachable.
- Fix: a pressable badge calling `open_change_request`, with `stop_propagation`.
- **Fixed.** Spec: `repo-graph-change-request-badge.spec.ts`.

### R2 Medium: Row badges have no tooltip

- Web: one `AttributeTooltip` over the grid (`CommitGrid.vue:824`) shows each badge's `data-kira-tip`.
- GPUI: `kira-git/src/badges.rs:122,165,201` set only `.data("kira-tip", ..)`, which is test metadata
  (`kira-ui/src/mark.rs:122`) and draws nothing. `list.rs` adds no tooltip around them.
- Effect: a cut branch name, the names behind `+N`, and a change request's title and state cannot be
  read from the row.
- Fix: `delayed_tooltip` with the same text, in `badges.rs`.
- **Fixed.** Specs: `repo-graph-change-request-badge.spec.ts`, `repo-graph-columns.spec.ts`.

### Graph, Low

| Id | Difference | Web | GPUI | Fix |
|---|---|---|---|---|
| R3 | The date column can shrink under an absolute date, which is then cut | `CommitGrid.vue:102`, `P/git-ui/src/lib/dateFormat.ts`: floor measured from the widest date | `kira-git/src/list.rs:110-126`: floor `GRAPH_MIN_COLUMN` | Floor from the shaped width of a sample date **Fixed.** |
| R4 | Under 600 px of width the detail pane lies over the graph and closes on an outside click. GPUI always splits, so the graph is squeezed | `P/git-ui/src/App.vue:968-974,1105,1377` | `kira-git/src/view.rs:1620-1677` | Overlay below 600 px, or leave **Fixed: overlay.** |

## Editor

### E1 Medium, for the owner: No replace

- Web: every editable editor has Monaco's find widget with its replace row (Ctrl+H, Cmd+Alt+F), replace
  one and replace all, loaded by `P/workbench/src/editor/monacoEntry.ts` `features/register.all.js`.
- GPUI: `kira-editor/src/find_panel.rs` has find only. `view.rs:390` turns the library's search off
  with `searchable(false)`, so its Ctrl+H does nothing.
- Effect: no replace in the SQL console, request bodies, documents, cell editor, config files or repo
  file edit.
- Fix: a replace row in `FindPanel` for an editable host, over the matches `Walk` already holds. Replace
  all is one undo step.
- **Fixed.** Replace row, replace one and all. Spec: `repo-file-edit.spec.ts`.

### E2 Medium: Cut with nothing selected empties the clipboard

- Web: Monaco cuts the caret's line, and copies it on Copy. A plain input leaves the clipboard alone.
- GPUI: `vendor/gpui-base/src/input/base/state.rs:3723-3734`. `cut` writes the joined selections with no
  empty check, and `selected_texts` (`:3694`) drops empty ones, so it writes `""`. `copy` (`:3708`) has
  the check and does nothing.
- Effect: Cmd/Ctrl+X without a selection loses what was on the clipboard, in every input of the app. In
  the code editor the line also stays.
- Fix: return early in `cut` when all selections are empty. In `kira-editor`, take the caret's line for
  both Copy and Cut.
- **Fixed**, vendored `cut` and the editor's line copy, cut and paste back as a line.

### E3 Medium: Tab always inserts two spaces

- Web: `W/studio/editor/MonacoHost.vue:478` and `W/views/repo/monaco.ts:114` create models with Monaco's
  defaults: indentation detected from the text, else 4 spaces. Config file editors set 2
  (`P/workbench/src/editor/CodeTextEditor.vue:69`).
- GPUI: no crate sets a tab size. The library's default is 2 spaces, soft
  (`vendor/gpui-base/src/input/editor/indent.rs:23-28`).
- Effect: editing a Go file or Makefile in a repo tab, Tab writes spaces into tab-indented code. A
  4-space file gets 2-space steps.
- Fix: detect from the text in `Editor::new`, for repo files at least. Keep 2 for `code_text`.
- **Fixed.** Detected from the text, else 4; 2 for `code_text`.

### Editor, Low

| Id | Difference | Web | GPUI | Fix |
|---|---|---|---|---|
| E4 | Brackets and quotes close themselves in config file editors, not in the document editor and not in repo file edit, where typing one over a selection replaces it. GPUI has the first two reversed, and wraps the selection in repo files too | `CodeTextEditor.vue` (Monaco default), `W/studio/views/documents/DocumentEditor.vue:30`, `W/views/repo/useReadonlyFileViewer.ts:54-58` | `kira-editor/src/view.rs:218` `code_text`, `:1045` `wrap_selection`; `kira-data/src/documents/edit.rs:109` | `auto_close` on in `code_text`; no wrap for `file_viewer`. The document editor may stay **Fixed.** |
| E5 | Cmd/Ctrl+Enter also saves in agent file, workflow and repo file panes | `W/ade/v2/agents/AdeAgentFilePane.vue:100`, `W/ade/v2/workflows/AdeFilePane.vue:107`, `W/repo/RepoFilePane.vue:133` | `kira-ade/src/draft_editor.rs:113-120`, `kira-ops/src/repo_file/mod.rs:369`: `FormSave` only | Register `FormSubmit` beside it **Fixed.** |
| E6 | The bracket matching the caret's and other occurrences of the selection are marked | Monaco defaults, not turned off | No such mark in `kira-editor` or the library | Leave, or range decorations as for find **Fixed.** |
| E7 | Keys: F3 and Shift+F3 (Cmd+G) step matches; delete line, copy line up or down, insert line below, select all occurrences | Monaco | `kira-editor/src/view.rs:201-213` binds none | F3, Cmd+G and delete line; leave the rest **Fixed: F3, Cmd+G, delete line, copy line up and down, select all occurrences. Left: insert line below, its Ctrl/Cmd+Enter is the submit and run chord.** |
| E8 | Hover on the inline blame shows author and absolute date. The line itself shows only the age | `W/views/repo/blameAnnotation.ts:30-36`, `blameLine.ts:80` | `kira-editor/src/view.rs:610-651` paints it, no hover | `tooltip_card` over the painted bounds, in the file view **Fixed.** |

A half-typed regular expression shows "0/0" with no error look, where Monaco marks the input. `FindBar`
has `invalid` and `no_matches` (`kira-ui/src/panel/frames.rs:663,670`) and `find_panel.rs` calls neither.
Fix with E1. **Fixed.**

## Nothing found

- Grid: column width rules, copy formats, paste rules, edit refusals (NOT NULL, generated, truncated),
  sort cycle, cell, row and header menus, header tooltip.
- Graph: lane assignment, colours, row plan, collapse rules, display order, geometry, edges, nodes and
  rings, column drag limits, badge kinds, order and cap, row label, search marks, persisted view fields,
  collapsed rows, arrows, page keys, Enter, Escape, F5, menu key.
- Editor: completion triggers, Tab accepts and Enter does not, snippet caret, hover escaping, lint delay,
  problem marks and clamping, wrap on type with Select All excepted, undoable outside writes, insert at
  caret, comment and move line, next occurrence, multi-cursor by Alt+click, word wrap setting, find
  toggles.

## Checked and dropped

- Grid: Escape clearing the selection, header drag reorder, Shift for a second sort, Shift+Enter line
  break and gutter tints are GPUI extras. Look-only differences.
- Graph: Space toggling the detail pane. Right-click on a stash row beside its badge: GPUI gives the stash
  menu, web the commit menu. Auto refresh keeping the old offset is known (P203).
- Editor: a web address is underlined but does not open on Cmd-click. The web webview denies
  `window.open` too (`docs/architecture/security.md:24`). Completion keeps a prefix-first order where
  Monaco scores; close enough.
- Single-line insert cells are known (P176).

## Not read

- `kira-git-state` `graph_view`, `graph_order` and `graph/layout_store` against the web's stores.
- `kira-editor` `deferred`, `service`, and token colours of `highlight` and `monaco` against each Monarch
  grammar.
- `kira-data` console result grid and list view; `grid/fk` on scroll.
- Whether a console tab keeps caret and scroll across a tab switch.

## Fix split

One fixer, 21 small items. Order: G1 with G2 and G7 (`grid/edit.rs`), G3 to G6, G8, G9, then R1 with R2
(`badges.rs`), R3, then E2 (vendored, own commit), E3, E4, E5, E8. E1 and E7 wait for the owner's word on
replace. R4 and E6 may stay.

## Timing specs after the grid fixes

Some `console-large-result` and `slick-grid` select-all specs failed under parallel load. No record
names which, so all 12 candidates ran, each alone (`--workers=1 --trace off`, under
`build-gate.sh batch`, load 1.7 to 2.2 on 4 cores). All passed.

- `console-large-result`, 9 of 9: document console arrival and remount; document console page lands
  unmounted; tabular console arrival, scroll and remount; tabular console pages land unmounted; data
  grid huge cells; key/value huge values; stream huge bodies; held console run cancels on Stop;
  documents tab 10,000-document page.
- `slick-grid`, 3 of 3: select-all with 10,000 search matches; select-all wide and tall; select-all
  under a row filter.

Largest freeze gap against the 500 ms budget: 280 ms (tabular arrival). Select-all peaked at 83 ms
against 150 ms. Both files also passed twice together with 4 workers (26 of 26). No time limit
changed.
