# P962 review: packet D1 (API collections panel)

Branch `stream/p962-d`, tip `3d5a7785`. Commits `2f0ca18e`, `acd2ffa3`, `5e0018e3`. All findings state: open.
Paths are under `apps/kira-space-gpui/crates/` unless they start with `apps/`, `packages/` or `scripts/`. `panel.rs`, `row.rs`, `menu.rs`,
`ops.rs`, `tabs.rs`, `report.rs` without a crate are `kira-api/src/`.

Counts: critical 0, important 6, minor 11.

Method: every D1 file read in full against `CollectionsTree.vue`, `CollectionsPanel.vue`, `CollectionRow.vue`, `ImportReportStrip.vue`,
`studio/api/menu.ts`, `tabs.ts`, `state/{collections,collectionSelection,apiQueries}.ts`, `treePointerDrag.ts`, `panelSearch.ts`. Key flow read
in the `gpui` 0.3.0 and `gpui-base` 1.1.0 sources. Reuse: `primitives.md`, `families.ts`, `codegraph_explore`. No Rust compiled, no test
run: all failures below come from reading.

## Important

- **D1-1** `panel.rs:697-706`, `row.rs:221-232`, cause in `kira-ui/src/list/virtual_list.rs:504,586,599` and
  `kira-core/src/view/panel_search.rs:69-79`. Rename field takes no typed text. It sits inside the list, and the text input has no
  `on_key_down` of its own, so each key bubbles to the list and then to `panel_search`; the platform inserts text only if nobody stopped the
  event (`gpui_platform_linux` `x11/window.rs:1223-1227`). F2 on `Users`, type `g`:
  - a row starts with `g`: `type_ahead` moves the active row to it and the letter is lost;
  - no row does: `search_focused` is false, so the search opens with `g`, focus leaves, blur ends the rename.
  - Space runs `on_select`, no space is typed. Enter runs `on_open` too: the renamed request opens a tab, a folder toggles.

  Likely why `F2 renames a request in place` and `a collection renames from its menu` are still in `gpui-pending.json`. Paste and IME work.
  Web skips text fields in all three handlers. Fix in the shared owners, not D1: list `key_down` returns unless the list's own focus handle
  `is_focused`; `panel_search` skips when any text input holds the focus. `kira-ade/src/plan.rs` also hosts `InlineEdit`: check it there.
- **D1-2** `panel.rs:910-914`. Tree key context, chords and `key_down` wrap the whole body: search field, strips, section toggle. Web and
  `kira-connect` wrap only the tree. Select a request, press Mod+F, type, press Enter: single-line `Input` propagates Enter
  (`gpui-base` `input/base/state.rs:2756`), so `TreeOpen` opens the selected request. F2 there starts a rename, Mod+D duplicates. With the section
  closed and its toggle focused, Mod+A then Delete asks to delete rows nobody sees. Fix: move the three onto the list wrapper.
- **D1-3** `panel.rs:611-618,385,310`, `ops.rs:177-182`. Rename of a row not in the list never ends. Search `users`, menu "Move to new
  collection": new collection does not match, so `renaming` stays `Some(key, None)` with no editor. Every tree chord, Shift+arrows, Escape and
  drag are then dead until the search is cleared. Same when another window deletes the row being renamed. Fix: drop `renaming` in `refresh_rows`
  when its key is gone from the tree; do not start it on a hidden row (or clear the search).
- **D1-4** `panel.rs:121,242-253`, `tabs.rs:38-45`. `tree_changed` hangs on `observe_self`, so it runs on every notify: selection, each drop-zone
  change of a drag, busy. Each run clones id and name of every item and the full state JSON (request bodies too) of every request tab. Web
  watches `items` only. 3,000 items and one tab with a 5 MB body: a 5 MB deep copy per arrow key. Fix: observe the tree query (or compare the
  data pointer) and borrow tab state.
- **D1-5** `panel.rs:585-600,851`, `kira-studio/src/api/tree.rs`. Every render rebuilds index, sort and all row strings, then a key set, `ListRow`s and
  a selected set; a drag repaints the window per pointer move. Web memoises, and `kira_ui::tree` keeps its rows (`Flat`). Several
  thousand items: whole-tree work per frame. Fix: keep rows until data, expansion or query change.
- **D1-6** duplication, `lint:dup` `rs.prod` 326 against 30. See "Shared seam" below. Blocks merge.

## Minor

- **D1-7** `panel.rs:926-936`. Right click on the search field, a strip, the section toggle or the empty state opens the collection background
  menu. Web: tree body only. Same fix as D1-2.
- **D1-8** `panel.rs:719-729,287-297`. Left arrow during a search opens the row for good. Search rows draw expanded; `on_toggle(false)` calls
  `toggle`, which inserts a key that was not stored. Clear the search: folder is open, and stays so after restart. Web only
  deletes. Fix: call `expand` or `collapse` by the flag.
- **D1-9** `ops.rs:177-182`. Rename opens before the move has finished. Web awaits the move and renames only on success. Failed move: field open
  over an empty collection next to an error. On success the moved rows take the selection while the field is open.
- **D1-10** `panel.rs` drag handlers. No scroll at the list edge while dragging; web `treePointerDrag.ts` has it. A target off screen is
  reachable only with the wheel. `kira-ade/src/plan/drag.rs:140` `auto_scroll` does this already: generalise it, no second copy.
- **D1-11** `row.rs:138-156`. Method is plain text without colour or badge. Web: `Badge` with `methodTextClass`. GET and DELETE look alike. D3's
  method select needs the same colour helper: one owner.
- **D1-12** `panel.rs:133-137`. `MENU_IMPORT_POSTMAN` does not switch to the API module; web `App.vue:211-213` calls `setMode('api')` first. Import from
  the Git module: report and errors land in a panel nobody sees.
- **D1-13** `ops.rs:233-258`. Duplicate of a request deleted elsewhere shows raw `E_NOT_FOUND` text; web shows
  `studio.api.collections.requestGone.error`.
- **D1-14** `menu.rs:207-214`. Copy URL does not announce; web announces `studio.common.copiedUrl.announce`. `kira_core::announce::announce` exists.
- **D1-15** `panel.rs:316-328`. Mod+click that deselects a row leaves the list's active row on it while the selection focus is another row:
  `listed_focus` is set without `list.set_active`. Arrows go on from one row, F2 and Delete act on the other.
- **D1-16** `tabs.rs:64-81`. Comment says the kind's parser fills the state. `TabsStore::open` never calls `parse`, and no kind is registered yet for
  `http-request` or `grpc-request`. A stored `PROPFIND` stays; web coerces to GET (`toBuilderMethod`). D3 must build full state at open.
- **D1-17** `ops.rs` `run`. Reads (GET before duplicate) also clear the error and list the tree again. One wasted whole-tree fetch per duplicate.

## Shared seam (D1-6)

Clone blocks, `kira-api` against `kira-connect`:

| Block | kira-api | kira-connect |
| --- | --- | --- |
| twisty | `row.rs:74-111` | `row.rs:170-217` (adds spinner) |
| name with highlighted match | `row.rs:114-134` | `row.rs:150-168` |
| row shell: indent 14, base 6, role, aria, flex, hover | `row.rs:22-23,195-221` | `row.rs` constants and head of `render` |
| `ListRow` mapping, density height, keyed select/open/toggle/menu | `panel.rs:662-746` | `panel.rs:355-417` |
| tree context, chord, background menu | `panel.rs:910-937` | `panel.rs:419-440` |
| search state: 150 ms debounce, toggle, field, toggle button | `panel.rs:122-129,773-783,852-871,943-951` | `panel.rs:~86-108,~535-608` |
| header button with tooltip and shortcut | `panel.rs:807-825` | `panel.rs:~535-608` |
| menu `item` and `entry`, delete question | `menu.rs:28-73,411-429` | `menu.rs:66-95,~209,496` |

`kira_ui::tree` `row_element` (`tree/widget.rs:134`) holds a third twisty and row shell. Extend that owner, do not add a parallel one. It does not
fit as is: single selection, fixed row body, no spinner, highlight or rename slot.

Proposed, `kira-ui/src/tree/` (also used by `row_element`):

```rust
pub struct RowShell { pub key: SharedString, pub label: SharedString, pub depth: usize, pub has_children: bool,
    pub expanded: bool, pub loading: bool, pub selected: bool }
/// Indent, role, aria, hover, selection colour and the twisty.
pub fn row_shell(shell: &RowShell, expand: String, collapse: String,
    on_toggle: impl Fn(&mut Window, &mut App) + 'static) -> Stateful<Div>;
/// `query` is lowercase; empty marks nothing.
pub fn matched_text(name: &str, query: &str) -> MarkedText;
```

Proposed, `kira-core/src/view/tree_panel.rs` (needs `Scope`, `Shortcut`, `SettingsStore`):

```rust
pub trait TreePanel: PanelSearch + Render {
    fn list(&self) -> &ListHandle;
    fn key_at(&self, index: usize) -> Option<SharedString>;
    fn select(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>);
    fn open(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>);
    fn set_open(&mut self, key: &str, open: bool, cx: &mut Context<Self>);
    fn row_menu(&mut self, key: &str, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>);
    fn background_menu(&mut self, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>);
    fn chord(&mut self, chord: &Shortcut, window: &mut Window, cx: &mut Context<Self>);
}
/// Row height from the settings, all callbacks, key context and background menu, round the tree only.
pub fn tree_scope<V: TreePanel>(testid: &'static str, rows: Vec<ListRow>,
    row: impl Fn(RowAt, &mut Window, &mut App) -> AnyElement + 'static, cx: &mut Context<V>) -> Div;

pub struct SearchField { pub input: Entity<InputState>, pub shown: bool, pub query: String, debounce: Debounce<..> }
impl SearchField {
    pub fn new<V>(window, cx: &mut Context<V>, get: fn(&mut V) -> &mut SearchField) -> (Self, Subscription);
    pub fn toggle(&mut self, searchable: bool, window: &mut Window, cx: &mut App);
    pub fn field(&self, cx: &App) -> Option<AnyElement>;
    pub fn button<V>(&self, cx: &mut Context<V>, get: fn(&mut V) -> &mut SearchField) -> ActionButton;
}
pub fn header_button(id: &'static str, icon: &'static str, label: String, shortcut: Option<ShortcutId>, cx: &App) -> ActionButton;
```

Also `Entry::new(id, label, icon)` and `MenuItem::item(entry, shortcut, danger, run)` in `kira_core::dialogs::context_menu`, and
`Question::delete(title, message, cx)` in `kira_core::dialogs::confirm`. `kira-git/src/repo_list.rs` hand-builds search and entries too: third caller.

`tree_scope` fixes D1-2 and D1-7 by shape. Same commit: `primitives.md` rows for `row_shell` and `tree_panel`, and a `families.ts` family that matches
`"chevron-right"` with a `twisty` id outside `kira-ui/src/tree/`. Owners are shared crates, so this goes through the open request in
`requests-P962-helper.md:29`.

## Not findings

- Match the web: row order and search rules, selection rules, delete plan and texts, menu entries, import and export guards and report, export
  warning, drop zones and refused drags, reuse of an open request tab, orphan open, expansion key.
- Cross-window changes reach the tree: `API_DATA_CHANGED` clears `CollectionsService`. Only paths cross the bridge; no secret or path is logged.
- Crate placement holds: logic in `kira-studio`, views in `kira-api`, no import between slices.
- Owed by D2 or D3: config problems strip, Import curl and Dynamic values menu entries, palette commands.
- No sticky ancestor band while scrolling (web has one). Gap of shared `virtual_list`, `kira-connect` lacks it too: owner request.
- D-1 of `review-P962-d-findings.md` (`is_space`) is still open. D-2 is fixed.
