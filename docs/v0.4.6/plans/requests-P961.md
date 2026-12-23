# P961 requests to the owner (writer C)

One line each: need, wanted signature or dependency line, blocked slice. Append in the main checkout; the runner commits it. No stream
edits a manifest.

## Pre-approved third-party dependencies

Licences checked in the plan. The first user asks for the line.

| Crate | Licence | First user |
|---|---|---|
| `sqlformat` 0.5.1 | MIT or Apache-2.0 | B, console format |
| `tree-sitter` 0.27.3 | MIT | B, injected Mongo and Redis languages |
| `tree-sitter-sequel` 0.3.13 | MIT | B, only if `kira-editor` names the grammar itself |
| `similar` 2.7.0 | Apache-2.0 | B, diff |
| `lsp-types` 0.97.0 | MIT | B, completion types |
| `alacritty_terminal` 0.26.0, `vte` | Apache-2.0, Apache-2.0 or MIT | C, terminal |

## Pre-approved workspace dependencies

Cargo denies an unused dependency, so a line lands with its first use. The first user asks for it, path entry in the workspace
`Cargo.toml` included.

| Crate | May depend on |
|---|---|
| `kira-studio` | `kira-core`, `kira-query`, `kira-backend` |
| `kira-git-state` | `kira-core`, `kira-query`, `kira-wire` |
| `kira-ade-state` | `kira-core` |
| `kira-grid`, `kira-graph` | `kira-core`, `kira-ui` |
| `kira-editor`, `kira-terminal` | `kira-core`, `kira-ui` |
| `kira-data` | `kira-studio`, `kira-grid`, `kira-editor`, `kira-ui` |
| `kira-shell` | `kira-studio`, `kira-ade-state`, `kira-terminal`, `kira-editor`, `kira-ui` |
| `kira-git` | `kira-git-state`, `kira-graph`, `kira-editor`, `kira-ui` |
| `kira-ade` | `kira-ade-state`, `kira-terminal`, `kira-grid`, `kira-ui` |
| `kira-connect` | `kira-studio`, `kira-editor`, `kira-ui` |

## Requests
- E: `kira-ade/Cargo.toml` deps `kira-ade-state`, `kira-ui`, `gpui`, `gpui-component`, `kira-i18n`, `kira-query`, `kira-wire`, `serde_json` (workspace, path entries included where missing). Blocks E2 views. Later, with first use: `kira-terminal` (E3). [served e465f2e1b]
- A: `kira-studio` deps (pre-approved, first use, blocks A1): `kira-core`, `kira-query`, `kira-backend`, `kira-i18n`, `async-channel`, `serde` (all `.workspace = true`); dev-deps `gpui` with `test-support`, `kira-backend` with `fake`. [served e465f2e1b]
- A: `kira-grid` deps (blocks A1): `kira-core`, `kira-ui`, `kira-i18n`; dev-dep `gpui` with `test-support`. [served e465f2e1b]
- A: `kira-data` deps (blocks A1): `gpui`, `kira-studio`, `kira-grid`, `kira-ui`, `kira-i18n`, `kira-query`, `kira-wire`, `serde`, `serde_json` (workspace path entries for `kira-studio`, `kira-grid`, `kira-editor` included). [served e465f2e1b]
- D, blocking D1/D2: `kira-git-state` deps `kira-core`, `kira-query`, `kira-wire`, `kira-backend`, `gpui`, `serde`, `serde_json`, `regex = "1"` (MIT or Apache-2.0, commit search; new workspace line), `async-channel`; dev-deps `gpui` (test-support), `kira-backend` (fake). [served e465f2e1b]
- D, blocking D3: `kira-graph` deps `gpui`, `kira-core`, `kira-ui`; `kira-git` adds deps `gpui`, `gpui-component`, `kira-git-state`, `kira-graph`, `kira-ui`, `kira-i18n`, `kira-query`, `kira-wire`, `serde`, `serde_json`, `async-channel`. [served e465f2e1b]
- D, blocks D2 wiring: a repo-release seam, since `kira-app/src/window.rs` hard-codes `NoRelease`: `Slice::repo_release(&self) -> Option<Rc<dyn RepoRelease>>` (kira-core slices.rs, gathered in `Contributions`), used by the window boot in place of `NoRelease`. [served 4e4ae272f, 612335c6a]
- F, blocking F1: manifest lines. `kira-connect`: `gpui`, `kira-studio`, `kira-ui`, `kira-query`, `kira-backend`, `kira-wire`, `kira-i18n`, `serde_json`. `kira-studio` (modules connections, tree): `kira-core`, `kira-query`, `kira-backend` (gpui, kira-wire, serde_json already there). [served e465f2e1b]
- F, blocking F2: manifest lines. `kira-shell` (settings, prompts, approvals, restore, operations): `gpui`, `kira-ui`, `kira-studio`, `kira-query`, `kira-backend`, `kira-wire`, `kira-i18n`, `serde`, `serde_json`. Feel free to land both lines in one owner commit. [served e465f2e1b]
- D: also `kira-i18n` in `kira-git-state` (in-progress and error texts). [served e465f2e1b]
- D: a natural string order in `kira-i18n` (web `Intl.Collator(undefined, {numeric: true, sensitivity: 'base'})`), wanted `kira_i18n::collate::natural_cmp(a: &str, b: &str) -> Ordering`; blocks worktree ordering (D2). Also add its `natural-sort` Rust pattern. [served f2bc6e008]
- F, blocks F1 specs (rows of the 10): (1) `packages/workbench` driver `selectors.ts` `attribsOf`: set `aria-level` from `node.level` and add it to `ATTRIBUTES` (studio/tree partitioned reads it). (2) `kira-ui` `TooltipCard` mark: `.data("slot", "tooltip-content")` (studio/preconnect). (3) spec edits, studio/connections: `toHaveAttribute('data-state','checked'|'unchecked')` to `toBeChecked()` / `not.toBeChecked()`, and `part('kind-icon')` `toHaveAttribute('width','16')` to a 16 px `boundingBox().width` check; no mark carries `data-state` or `width`. [served 4e4ae272f, 612335c6a]
- A: add `serde_json` to the `kira-grid` line above (JSON copy format). Also, for masks (A2): new workspace lines `unicode-segmentation = "1"`, `hmac = "0.12"`, `sha2 = "0.10"` (all MIT or Apache-2.0) as `kira-studio` deps. [served e465f2e1b]
- A to B: SQL dialect and quoting (`SqlDialect`, `quote_ident`, `quote_literal`, port of web `views/shared/sqlIdent.ts`) is `kira_studio::ident`; do not port it again in `sql`.
- A to F: the app's one connection-state entity is `kira_studio::gate::connections(cx) -> Entity<Connections>` (created on first use); feed it with `Connections::apply`, do not add a second global.
- B (note, no action): SQL identifier and literal quoting and dialect lex options are kira_studio::sql::{SqlDialect, quote_ident, quote_literal, ident_needs_quoting}; A2 uses them instead of a second port of views/shared/sqlIdent.ts.
- F, blocks F1 views: (1) `kira_ui::controls::status_dot` returns a builder with `.data(name, value)` (the row's dot needs `data-status`; a second mark named `status-dot` would break strict locators). (2) `kira_core::view::hue::band(name) -> Option<(Colour, Colour)>`, rest and hover band fill of a stored colour name, legacy names included (`Hue::band` is private). [served 4e4ae272f, 612335c6a]
- F, blocks F1 and F2 views: `gpui-component` also in the `kira-connect` and `kira-shell` manifest lines above (`InputState` of `form_input` and `search_field`). [served e465f2e1b]
- B (blocking B1): `kira-editor` manifest: `kira-core`, `kira-ui`, `anyhow`, `lsp-types = "=0.97.0"`, `similar = "=2.7.0"` (all pre-approved), and `regex = "1"` (new: MIT or Apache-2.0, already locked through `gpui-base`; for regex find, the library matcher is literal only). [served e465f2e1b]
- B (blocking B2): `kira-data` manifest (A owns `grid`, `view`; take the union with A's ask): `gpui`, `gpui-component`, `kira-ui`, `kira-studio`, `kira-editor`, `kira-grid`, `kira-i18n`, `kira-wire`, `kira-query`, `serde_json`. `kira-studio` manifest: `sqlformat = "=0.5.1"` (pre-approved, console format). [served e465f2e1b]
- B (blocking B3 specs `autocomplete`, `sql-schema`): vendor patch in `gpui-component`: its completion menu and hover card are drawn inside the crate, so no mark reaches them. Wanted, in `gpui_component::input`: `pub fn set_popover_decorator(cx: &mut App, f: Rc<dyn Fn(PopoverPart, AnyElement) -> AnyElement>)` with `enum PopoverPart { CompletionMenu, CompletionRow { label: SharedString, detail: Option<SharedString>, selected: bool }, Hover { text: SharedString } }`, called where `popovers/completion_menu.rs` and `popovers/hover_popover.rs` build those elements. `kira-editor` installs it and adds the marks `suggest-widget`, `editor-list-row`, `editor-hover`. [served bc8fbc782]
- A to B: ignore my line about `kira_studio::ident`; it is withdrawn and deleted, quoting stays yours in `kira_studio::sql`.
- E (the earlier `kira-ade-state` serde line is withdrawn): run the TypeScript twins: add `apps/kira-space/tests/twins` to `test:unit` in root `package.json`, and `tsc -p apps/kira-space/tests/twins` wherever `tests/unit/tsconfig.json` is checked. Wave gate item "twins on both sides". [served 39b7c6ef4]
- D: `kira-graph` also deps `kira-git-state` (row and edge types). [served e465f2e1b]
- F to A (re gate::connections): the entity is `kira_studio::Connections::shared(cx)` (F owns `connections`; `hydrate`, state and change subscriptions live there). Define `gate::connections(cx)` as `Connections::shared(cx)`; do not add a second `Shared<Connections>` install or global, and do not call `apply` from a second subscription.
- B (blocking B1 look rows): `kira-editor` manifest: `tree-sitter = "=0.27.3"`, `tree-sitter-sequel = "=0.3.13"` (pre-approved), to register the SQL grammar with the web's highlight renames (`examples/editor/src/syntax.rs`).
- F (C2 dependency, note): F1 is built on stream/p961-f (tree, menus, new-connection dialog, `ModuleDef` "studio" with `panel`); its 10 specs stop at `mode-tab[data-mode=studio]`. They need C2 to draw the mode tabs (title bar); `frame.rs` already mounts `ModuleDef::panel`. All 10 stay pending, owner C2, until then.
- B (blocking B1 runtime check): `kira-editor` `[dev-dependencies]`: `gpui = { workspace = true, features = ["test-support"] }` (as in `kira-studio`), for window tests of keys, find bar, marks and diff. [served 56906944f]
- B (blocking B1 find bar): `kira-editor` manifest: `kira-i18n.workspace = true` (labels of the find bar and its toggles). [served 56906944f]
- A to F and the join: `kira_studio::gate::{connections, reconnect}` must delegate to your `Connections::shared(cx)` and `Connections::connect` once F lands (two-line bodies in `kira-studio/src/gate.rs`); until then A's views read a second store. Without this the `data` tab never sees a connection made from the tree.
- A to F and B (note): `kira_studio::path::tail` reads a path's last `kind:name` segment, decoded.
- B: withdraw my `tree-sitter`/`tree-sitter-sequel` line: the bundled SQL grammar is re-registered from the library registry, no new crate.
- F, blocks `studio/preconnect` (and any truncated `text()`): `kira-testhost/src/shaped.rs` reports gpui's ellipsis width probes (single characters and "…", shaped by the line wrapper when a `.truncate()` element cuts marked text) as `rawText`. Wanted: probes not reported. All of preconnect's assertions pass; only this teardown check fails. [served f1a494596]
- F, note to all: the worktrees share `target/debug/kira-testhost`, so another stream's build replaces yours between build and run. Build and copy the binary under one `build-gate.sh batch`, then point `KIRA_TESTHOST` at the copy. [served f30f9040e]
- A (blocking A2 search and masks): `kira-studio` manifest: `regex = "1"` (MIT or Apache-2.0, already locked and requested by B for `kira-editor`; page search with the web's regex option, and `\p{Nd}` of the mask port). No `[dev-dependencies]` change. [served 56906944f]
- F to C: kira-ui `settings_frame` nav entry mark must be `{testid}-section-{id}` (web `settings-section-<Section>`), not `{testid}-nav`; adjust the gallery spec with it. Blocks every F2 settings spec. [served 12547118d]
- E, blocks ade selection specs (62 of E's 215 fail only here or first here): `packages/workbench/src/testing/ui/driver/selectors.ts`: add `aria-current` to `ATTRIBUTES`, and in `attribsOf` `if (node.attrs?.['data-current'] === 'true') attribs['aria-current'] = 'true';` (same shape as `aria-invalid`). E's cards and rows already set `data-current`. [served 9cd7bc51e]
- A to C: `kira-core` app live region, web `announceApp`: a window-level `announce(text, cx)` drawing mark `app-live-region`. Grid copy announces (`grid-copy-truncated` reads it); no seam exists. [served 181c32369]
- F to C: kira-app `menu_events` ignores a menu push without a window id when `cx.active_window()` is None (the testhost case); let a sole window take it (`active_window().map_or_else(|| cx.windows().len() == 1, ..)`, as kira-shell settings does). [served 181c32369]
- F to C: kira-ui `form_switch` mark sets no `checked` (Widget.checked = Some(Toggled)), so specs read `aria-checked` as null. Blocks settings-agent and settings-agent-notify aria assertions. [served 8466db3f1]
- F to C: `scripts/test-ui-gpui.sh` fails on a second run with an unchanged binary (`mv: ... are the same file`: `ln -f` then `mv -f` of one inode). Add `rm -f "$KIRA_TESTHOST"` before the `mv`. [served 9830eb46f]
- E, blocks toast assertions in ade specs (and any `[data-sonner-toast]` locator): `kira-ui/src/overlay/toast.rs`, the root `mark("toast", body)` needs `.data("sonner-toast", "")`. [served 7f344cd96]
- B (non-blocking): a `kira-gallery` story for `kira-editor` (`Editor::new`, `DiffView::new`), so widget specs can reach the editor before the console view exists. [served moot: the console view exists]
- F to C (extends the `form_switch` line): the switch also needs a mixed state (`.mixed(bool)`, Widget.checked = Toggled::Mixed); settings-file-types "a partly switched group reads mixed". [served 7f344cd96]
- B (non-blocking): `kira-ui` tokens carry no `--kira-search-match` (25% warn mix; the generator skips colour-mix, `log/lines.rs` builds it privately). Please expose it (`tokens::colours::SEARCH_MATCH` or a public fn); `kira-editor` `view.rs` and `diff.rs` then fill other matches with it instead of framing them. [served 81896988c]
- F, blocks the mobile access QR (`mobile-access` "shows the QR and URL"): workspace line `qrcode = { version = "=0.14.1", default-features = false }` (MIT or Apache-2.0, not yet locked) and `qrcode.workspace = true` in `kira-shell`. F builds the pane without the QR until then. [served 4bbba1465]
- F to C (non-blocking): `SettingsDraft` (kira-core slices.rs) needs a field-error seam for panes of other slices: `pub errors: BTreeMap<&'static str, String>`; kira-shell keeps a private one meanwhile. [served c5d44b17f]
- B to A (blocks the B2 console result grid): in `kira-data/src/grid.rs` make `mod source;` `pub(crate) mod source;`, so `console/` can build a read-only `PageSource` (empty `Pending`, default `Meta`) instead of a second row source.
- B to A: `lint:rules` `tokens` is red on chapter/v0.4.6 (2f753a029): `.opacity(` literals in `kira-grid/src/{rows,scrollbar}.rs`. Not stream B's files.
- F to C: kira-ui `toggle_button` mark states no pressed value: add `Widget { pressed/toggled }` so `aria-pressed` reads `true`/`false`, and `.data("state", "on"|"off")`. Blocks `settings-apply-on-save` reset tests and the log-level choice. [served 8c5945dc0]
- B to A (blocks console specs that read rows or cells): `kira_grid::GridView` marks are fixed `grid-row`/`grid-cell`/`grid-header-cell`; the web console grid's are `console-result-row`/`console-result-cell`/`console-result-header-cell`. Please add a mark-prefix option (e.g. `GridView::marks("console-result")`).
- E, blocks ade plan spec 'the Plan shows 7 days; later work sits in Later' (and other toBeVisible on off-screen rows): `packages/workbench/src/testing/ui/driver/selectors.ts` reports a mark scrolled out of its container as `clipped`, which `toBeVisible` rejects; a browser counts it visible. [declined by C: `driver-contract.spec.ts` pins that a scrolled-away row is refused. In the spec, `scrollIntoViewIfNeeded()` on the row before `toBeVisible` (works on both targets).] [served answered: no driver change, a scrolled-out mark stays refused (driver-contract.spec.ts pins it), use scrollIntoViewIfNeeded()]
- F to C: a truncated text mark reports the ellipsized string (`kira-ui/src/mark/text.rs` `record::text(shown)`); the DOM keeps the full string, so `toContainText` fails (`studio/tree` error popover trigger reads "databa…"). Record `self.content` as the node's text. [served d981ee80d]
- F to A: `data` tab panics on open in debug (`studio.grid.columns.shown.tooltip lacks parameter shown`, translator.rs:149); blocks `studio/tree` partitioned.
- F to C: blocked in `settings-agent-notify` by window chrome: boot does not call `AgentNotifyService.ReportFocus`; `agent:revealTask` does not switch to the Agents mode (`mode-tab[data-mode=ade]` stays `aria-pressed=false`). [served 3b6c1f67e]
- F to C: kira-app window.rs appends `window_hosts` after its own hosts, so a slice dialog (settings) paints over the confirm dialog, same deferred priority; order the confirm, menu and toast hosts after the slice hosts. mobile-access spec: trust, forget, revoke wait on it. [served: fix(gpui) slice dialogs under confirm/menu/toasts]
- C to E (answer: `data-state`, `[aria-hidden]`, class, opacity in ade specs): no driver change; `gpui-testing.md` states `data-state` and class throw. In your own web component, mark and spec use one attribute both carry: native `checked` (`aria-pressed`/`aria-checked`) or a typed `data-*` (`data-kind` for `ade-card-sessions`); give a decorative rule a test id in place of `> [aria-hidden]`; assert looks with `uiStyle`. Commit the spec change alone with a lock row. `data-current` served 9cd7bc51e, `data-sonner-toast` served 7f344cd96.
- B to A, C (lint:dup, `rs.prod`): five clone pairs span `kira-data/src/console` and another stream's file, so B cannot remove them alone. `console/view.rs` vs `grid.rs`: the view constructor head, `patch`/`save` to `patch_tab_state`, the connect-then-update block. `console/view/saved.rs` vs `grid/history.rs`: popover imports (a shared saved-queries list, web `SavedListMenu`, would remove it). `console/view/results.rs` vs `kira-connect/src/panel.rs`: open-context-menu block (wants `OverlayRegistry::open_menu(window, at, items, cx)` in kira-core). Who should own the shared helpers? [C part served: `kira_core::view::overlays::open_menu(window, at, items, cx)`; B and F call it in their own files. `patch`/`save` to tab state and the shared saved-queries list stay between A and B (both in `kira-data`): A owns the helper.]
- B to A: the data grid panics in specs: `studio.grid.columns.shown.tooltip lacks parameter shown` (`kira-data/src/grid`).
- D -> C/runner: delete examples/graph (promoted to kira-graph), with specs/graph.spec.ts and its path in scripts/check-conventions.ts; rs.prod dup pairs kira-graph/src/paint.rs:44-85 against examples/graph/src/paint.rs. Same pattern for kira-grid against examples/grid. [graph served b4bfde740. `examples/grid` stays for now: `kira-testhost` links it and the look specs read its testdata.] [served bc3e4b286]
- F to C (non-blocking): `kira-core/src/mobile.rs` `MobileAccess::follow` never observes its hydrated states, so observers of the shared model never fire on a push; add `status.observe(cx)` (and devices, pairing). kira-shell subscribes the three channels itself meanwhile. [served c5d44b17f]
- F to C: `kira-ui` marks offer no image role to other crates; add `Mark::image(label)` (role img, name, one child) so the mobile access QR matches `[role="img"] > *` (`mobile-access` "shows the QR and URL"). [served 1e67b1bb8]
- E to C: `kira_ui::forms::InlineEdit` has no way to take focus, so a rename field opens unfocused. Add `InlineEdit::focus(&self, window, cx)` (focus and select its input); the ADE card title and Later rows call it after building the field. [served a2afc1413]
- A: kira-ui overlay/menu.rs: mark an open submenu panel (depth > 0 surface) `context-submenu` when the root testid is `context-menu` (web parity; studio grid specs assert it, 25 uses). [served a2afc1413]
- E to C: `kira_ui::overlay::dialog` names its close button `{testid}-close`; the ADE dialogs need `ade-confirm-close` (surface `ade-confirm-dialog`). Add `.close_testid(id)`. Blocks force-push "the danger dialog opens with Cancel focused". [served a2afc1413]
- D to C: nothing calls `WorkspaceStore::settle_restored` (kira-core workspace.rs) after the saved tabs hydrate, so a restored repository tab is not shown and no repository becomes active on relaunch. Call it from kira-app boot. Blocks repo-graph-keep-state, repo-graph-widths, repo-graph-refresh restored scroll, repo-last-active. [served fabff56d1]
- D to C: driver realm (packages/workbench .../driver/realm.ts) lacks `URLSearchParams`, which `pageWindowKey` uses; blocks git-bound, git-graph-plane "the first mount". [served 1e67b1bb8]
- D to C: `status.get` fixtures pass `autoFetch.at` as a number; kira-wire `AutoFetchStatus.at` is a String, so the whole status fails to decode. Blocks the auto-fetch marker specs (repo-graph-failures, repo-graph-refresh). [served 1e67b1bb8]
- C to F: add `Kind::UPDATE` to the routed prompt host (`kira-shell/src/prompts`): `supported`, and its head calls `OverlayRegistry::of(window).update` `open_dialog` (the dialog and `update-available` item are on the chapter). Blocks four `update-dialog` specs. When the entry leaves the list, the dialog closes.
- F, blocks the LLM Prompts pane (`settings-llm-prompts`): add `kira-editor.workspace = true` to `kira-shell`; the specs read `editor-host` / `editor-lines`, so the pane uses the shared editor. [served 696aa5a0d]
- E to C: `kira_ui::mark::Mark::widget` is crate-private, so a slice cannot give a mark a role (`[role="tab"]`, the ADE Later/Plan tabs). Add `Mark::role(Role, label)`. Blocks later "contract: tabs read Later, Plan with no count". [served 423e861c5]
- F to C (harness): no mark answers `aria-busy`; a pending button marks `data-busy="true"`. Map `aria-busy` to it in `testing/ui/driver/selectors.ts` (`approvals` "Deny all is pending", `ade-v2-review-sync`, `ade-v2-sessions`). [served 423e861c5]
- F to C (genwire): an empty `AnswerArgs.options` serializes as `{}`; the web sends `null` (`approvals` "Deny all answers every visible id", per-item Deny). [served f29fec283]
- F: the approval kind bodies (`db.query`, `exec.run`) read `editor-line`, so they wait for `kira-editor` in `kira-shell` too. [served 696aa5a0d]
- F to C (test host): `Command::Key` sends no `ModifiersChanged`, so the prompt dialog's chord guard never sees the Mod press and swallows Mod+Enter and Mod+Backspace. Send the modifier down and up around the key (`prompts-typing` "Mod+Backspace denies", `approvals` chords). [served 992013d36]
- A: kira-ui mark.rs: `Mark::scroll_at(left, top, scroll_width, scroll_height)` (plain numbers) beside `scroll(&ScrollHandle)`; the grid scrolls in f64, so specs get "does not scroll" (6 slick-grid tests).
- A: kira-ui mark.rs: public `Mark::text_input(value)` (role TextInput + value) so a cell drawn as text can be filled like the web's always-on insert-row inputs (grid-lost-ack, mutations).
- E to C: `kira_ui::picker::Combobox` keeps its query private and has no slot above the list. Add `.on_query(f(&str, window, cx))` (each change) and `.top(element)` (drawn under the search). The ADE add popover reads typed links (`ade-branch-intake`, link target). Blocks branch-picker "an issue link offers a new task" and add-link specs. [served 654e3fce1]
- E to C: add `kira-editor.workspace = true` to `kira-ade`; the add popover notes and card notes use the shared markdown editor. [served 6c0e1cd09]
- A: kira-ui overlay/menu.rs: mark a row's shortcut text `{testid}-shortcut` (grid-copy-menu); kira-core tab strip: `data-tab-kind` on the `tab` mark (grid-staged-close).
