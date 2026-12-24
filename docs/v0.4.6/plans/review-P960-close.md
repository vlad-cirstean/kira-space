# P960 closing review

Base `8a926251c` (early review base). Tip reviewed `ecc371577`. Scope `git diff 8a926251c..ecc371577`.
Paths without prefix are under `apps/kira-space-gpui/crates/`. Group names one fixer commit.

## Important

### I1. Tab kinds cannot give rail colour or status badge (group tabs)

`kira-core/src/tabs/kinds.rs`, `kira-core/src/view/tabs.rs:93`. Web `apps/kira-space/frontend/src/state/tabKinds.ts` gives
repo tabs a repo colour, terminal tabs a colour and a session badge, script runs a loading, error, warning or bell badge.
`SpaceKind` implements neither `rail_colour` nor `badge`. `TabKind::rail_colour(&self, tab)` gets no `cx`, and
`SpaceTabHooks` has no repo colour, session status or run state. `TabStripView` observes only the tab store and workspace,
so a badge source changing elsewhere does not redraw the strip.
Failure: every P961 to P965 view meets a frozen API that cannot express what the web strip shows.
Fix: pass `cx` to `rail_colour`, add hooks for repo colour, session status and run state, implement both methods, and let
the strip observe the entities behind them.

### I2. Removed repo keeps its workspace open (group repos)

`kira-core/src/repos.rs:85-96, 133-165, 168-205`. `apply_list` reports ids missing against the previous `records`. Web
`coderepos.ts` closes every open workspace absent from the live list. Removals are lost in three cases:

- first list after start: `records` is empty, so a workspace restored for a removed repo is never closed;
- successful reorder: `this.records = list` skips `apply_list`;
- failed reorder: `reload(|_, _| {}, cx)` raises `seq`, drops a push reload in flight and discards what it would report.

Failure: workspace stays open, every call on it answers `E_NOT_FOUND`.
Fix: keep the callback in the store and hand it the live ids after every accepted list; caller closes workspaces not in it.

### I3. Refused action has already sent its call (group actions)

`kira-core/src/behaviour/action.rs:47-60`, used by `update.rs` `check_for_updates` and `install`. `run` takes a started
future. `client::call` sends before it returns, and `run` checks `pending` after that.
Failure: double press on Install sends `InstallUpdate` twice, then drops the second call, which cancels it on the backend.
Every later view that follows this signature repeats it.
Fix: `run` and `run_latest` take `FnOnce(&mut Context<V>) -> W`, built only once accepted. `draft.rs` already does so.

### I4. Update dialog opens in every window (group update)

`kira-core/src/update.rs` `dialog_open` sits in the app-wide `Shared<AppUpdate>`; `kira-app/src/window.rs` `Shell::hosts`
mounts `UpdateView` in every window, popup windows included. Web keeps `dialogOpen` per window
(`createAppUpdateStore.ts:62`).
Failure: opening the dialog in one window puts a modal and a focus layer over all others.
Fix: keep status and dismissal shared, move `dialog_open` and `check_requested` into a per-window state.

### I5. Picker popup stays open after a pick (group picker)

`kira-ui/src/picker/popover.rs:16-68`. Body closure gets no way to close the popup, and `PickerPopover` takes no `open`
state. Module doc claims a pick closes it. Proven with a scratch test: option clicked, `on_select` ran, popup still open.
Failure: every P961 to P965 picker stays open after a pick; user must press Escape or click outside.
Escape closes at once even with typed text: the popover's own key binding runs before `Keys::key_down`. Web clears the
text first (`PickerCombobox.vue:93`), and module doc promises "Escape on an empty search".
Fix: hand the body a close callback, or take `open` and `on_open_change`; let the combobox handle Escape first.
Web `PickerPopover.vue` also has `disabled`, trigger detail, `align`, `footer`; add what consumers need.
`tests/ui/widgets/pickers.spec.ts` has no popover case; add pick closes, Escape clears then closes.

### I6. Menus draw without a surface (group menu)

`kira-ui/src/overlay/menu.rs:438-466` (`Menu`), `:859-893` (`ContextMenu`). Only submenus go through `surface()` (`:626`).
Root panel is a bare `div`; neither `ContextMenu` nor `kira-core/src/view/menu.rs` adds background, border or shadow.
Failure: context menu and dropdown rows paint straight over the page behind them. Specs read marks, so they stay green.
Fix: draw level 0 through `surface()` too. Add a max height with scroll in same change: long menus run off the window (web
has `max-h` from available height and `overflow-y-auto`).
Scratch test drew the open menu with one painted quad in the window. `menus.spec.ts` checks no background; add that.

### I7. Dialog body clips long content (group dialog)

`kira-ui/src/overlay/dialog.rs:264-277`. Body is `overflow_hidden` inside a surface with `max_h` 0.8. Web `dialogBodyClass`
is `overflow-auto`. Failure: fields and buttons below the fold are unreachable in a tall form or small window.
Fix: give the body an id and `overflow_y_scroll`.

### I8. Second question inherits focus on Confirm (group dialog)

`kira-core/src/dialogs/confirm.rs:86-108`, `kira-ui/src/overlay/dialog.rs:197-210`, `overlay/chrome.rs:8`. `ask` replaces an
open question. An answer callback may also ask again before a frame draws. `was_open` is keyed by test id
`confirm-dialog`, so the dialog counts as already open and focus stays on Confirm. The rule "a destructive dialog opens
on X" is skipped. Failure: key repeat or second Enter confirms the new, possibly destructive question.
Scratch test: primary question clicked, danger question drawn next, focus still on Confirm, Enter confirmed.
Fix: number the questions and key the dialog state by that number.

### I9. Disabled number stepper and read-only textarea stay editable (group forms)

`kira-ui/src/forms/input.rs:652-667` (`NumberStepper`): `disabled` and `readonly` change only the look; `NumberInput` gets
neither. `FormTextarea` passes `disabled` but drops `readonly`. `FormInput` passes both.
Failure: greyed field still takes edits and steps; read-only text can be changed and saved.
Scratch test: typing changed disabled `12` to `912` and read-only `keep` to `xkeep`.
Fix: forward both flags in every `render_box!` caller. `forms.spec.ts` has neither case; add both.

### I10. Long log lines cannot be read (group log)

`kira-ui/src/log/lines.rs`. Rows are `whitespace_nowrap` with neither sideways scroll, wrap, selection nor copy. Handover
lists "never wraps" as a gap, not that the rest of the line is out of reach. Web `LogLines.vue` has `wrap` and selection.
Failure: end of a stack trace or JSON line is lost to the user in docker logs, script runs and CI logs.
Fix: add sideways scroll and copy now; `wrap` needs variable row heights (gpui `list`), decide before the API freezes.

## Minor

### M1. Slices cannot register commands (group commands)

`kira-core/src/slices.rs` `Slice::register_commands(&self, cx: &mut App)`. `Commands::register` needs a `&Window` and
returns a `Registration` the caller must hold. The hook runs once before any window exists, so no slice can use it.
Fix: pass the window, return registrations, call per window from `Shell`.

### M2. Closed menu gives focus to a dead handle (group overlay)

`kira-ui/src/overlay/layers.rs:23-34`, `kira-core/src/view/menu.rs:142-155`. `FocusReturn::restore` focuses any remembered
handle, also when its element is no longer drawn. The menu fallback for a scrolled-away row runs first, then loses focus
to that handle. Failure: keyboard focus lands nowhere after a menu closes on a virtual row that left the list.
Fix: restore only a handle still in the drawn tree, and run the fallback after that check.

### M3. Closing a lower layer strands the upper host (group overlay)

`kira-core/src/view/layers.rs:85-104`. `Layers::close` cuts off every layer above. The upper host stays visible with
`top = false`: Escape does nothing and nothing re-syncs it. Reached when the hourly update poll closes its dialog, or the
palette toggles, while a confirm is open above.
Fix: remove only the closed layer, or re-sync every slot when the stack changes.

### M4. Operations log order and resync (group oplog)

`kira-core/src/oplog.rs`.
- `buffered` is a `BTreeMap`, so new operations replay in id order. Web replays in arrival order. Newest-first list is
  wrong after a load with several new operations. Keep arrival order.
- A failed read after a resync finishes with an empty snapshot and wipes up to 500 shown records. Web hydrates once and
  has no such path. Keep the old records.
- A resync after Clear brings the cleared rows back. Drop snapshot rows older than `cleared_at`.

### M5. Picker recents overwrite each other between windows (group persisted)

`kira-core/src/prompts/picker_recents.rs:20-37`. Each palette loads its own copy and writes the whole map. The last window
to pick erases what others added. Web syncs through the storage event. Fix: re-read the map in `note`, or share one entity.

### M6. Gated prompt never opens by itself (group prompts)

`kira-core/src/prompts/gate.rs`. `typing` is polled; nothing notifies when the quiet time ends. Web uses a reactive
auto-reset ref. Failure: a prompt arriving while the user types waits until an unrelated event redraws.
Fix: hold a timer that notifies at the end of the quiet time.

### M7. File link resolver cannot be called (group terminals)

`kira-core/src/terminals/file_links.rs:68-83`. `pub async fn resolve(.., cx: &App)` borrows `App` across an await, so no
task can own it, and it sends only when polled. No caller. Fix: return a `Task` or `Call`, as `external::call` does.

### M8. Relative times go stale after sleep (group clock)

`kira-core/src/view/relative.rs`, `clock.rs`. The clock re-anchors after a jump but running `RelativeTime` timers are not
rescheduled, and nothing observes the `Clock` global. "5m ago" can stay for an hour after wake.
Fix: observe `Clock` in `RelativeTime` and reschedule.

### M9. Undecodable push is overwritten by an older snapshot (group query)

`kira-query/src/hydrate.rs:112-122, 165-175`. A push that fails to decode sets `error` but not `pushed`. A snapshot read
earlier then lands, clears the error and shows the older value as current.
Fix: mark the push as seen and re-read.

### M10. Unreadable settings file is replaced (group persisted)

`kira-core/src/persisted.rs:105-127`. On a read error other than "not found", or when the `.bad` rename fails, the store
starts empty and the next `set` replaces the file. One transient permission or IO error loses all small settings.
Fix: refuse writes for that run when the old file could not be read or kept.

### M11. Flush handles leak their window key (group persisted)

`kira-core/src/windows.rs` `FlushHandle::drop` leaves an empty list under the closed window. Closed windows pile up and
still count as flushed. Fix: remove the key when its list is empty.

### M12. Failed adopt compares claims by value (group terminals)

`kira-core/src/terminals/registry.rs` `fail_adopt`. A status event between claim and failure changes the entry, the
comparison fails and the dead session stays listed. Fix: compare by claim id.

### M13. Tab strip scrolls twice per wheel turn (group tabs)

`kira-ui/src/panel/tab_strip.rs:104, 241-250`. GPUI's own scroll listener already turns a vertical wheel sideways when only
x overflows. The custom `on_scroll` then adds the delta again. Fix: drop handler and `wheel_offset`.
Scratch test: 30 px wheel moved the row 60 px. `tabs.spec.ts` wheel test passes at double speed; assert the distance.

### M14. Tab strip differs from web in what a user can do (group tabs)

`kira-ui/src/panel/tab_strip.rs`.
- Dirty tab shows a dot in place of the close button, so X cannot close it. Web keeps both.
- Badge tooltip is only recorded with `data("tooltip")`; no tooltip is ever drawn. Spec passes on text nobody sees.
- Rail colour overrides the active underline and gives inactive tabs a full coloured edge.
- Middle-button release closes a tab even when the press began elsewhere.

### M15. Tree and virtual list cannot be driven by their host (group lists)

`kira-ui/src/tree/widget.rs`: `expanded` is read on first render only, so `rows::reveal` keys never take effect and a host
cannot expand or collapse later. `list/`: `VirtualList` has no way to set the active row, scroll to a row, open a row menu,
or learn the visible range (web: `activeKey` model, `focusKey`, `menuFor`, `visible`). Frozen-API gap for repo tree, files,
history. Tree also flattens and clones every row each frame. Fix: controlled `expanded`, active and reveal inputs.

### M16. Inline edit cannot save asynchronously (group forms)

`kira-ui/src/forms/inline_edit.rs`. `on_commit` returns a `Result` at once. Web `inlineEdit.ts` takes an async commit with
pending and error state, plus `once`, `trim`, `allowEmpty`. Rust fixes those flags. A rename the backend refuses closes the
editor as if saved. Fix: let the commit return a task, expose the flags.

### M17. Pane sizes cannot be saved (group panels)

`kira-ui/src/panel/split.rs` has no `on_resize`, though gpui-base's resizable does. `kira-core/src/layout.rs`
`set_project_width` and `set_operations_height` thus have no caller. `WorkbenchFrame` bottom panel is a fixed 8 rows.
Fix: forward `on_resize` and use the split in the frame.

### M18. Keyboard highlight leaves the visible area (group picker)

- `overlay/palette.rs:274`, `overlay/autocomplete.rs:182`: no scroll handle, highlight moves out of sight.
- `picker/combobox.rs:453`: `scroll_to_item(at)` counts options, but group headings are children too. Off by one per heading.
- Up and Down stop on disabled options, where Enter does nothing.

### M19. Combobox ranks and clones every option each frame (group picker)

`picker/combobox.rs:60, 210-240`. `rank_options` runs in `render`, on a `Vec` the caller rebuilds per render. With 10,000
branches each cursor blink costs a full rank and clone. Fix: keep the ranked result in the keyed state, re-rank only when
query or options change; take `Rc<Vec<_>>`.

### M20. Toasts hide newer errors (group toast)

`overlay/toast.rs`. First three of the queue show. Three sticky or pending toasts hide every later one, errors included.
vue-sonner shows the newest. `resolve` also starts the timer of a toast still waiting, so it may never be seen.
Fix: show newest three, start the clock at first show.

### M21. Prompt loses typed text on a stray click (group dialog)

`overlay/prompt.rs`: scrim click closes. Web `TextPromptDialog.vue` does not. Fix: ignore the scrim.

### M22. Dialog lacks modes later phases need (group dialog)

`overlay/dialog.rs` has no counterpart of web `DialogContent.vue` `prompt` mode (neutral start focus, 700 ms grace for
modifier chords, hide chord) nor `resizable`. Agent approval prompts depend on first. Fix before the freeze, or name the
phase that may reopen this file.

### M23. Log follow stops on a large first batch (group log)

`log/follow.rs:31`, `lines.rs:250`. `unseen` is "no lines seen yet". An empty log whose first batch exceeds the viewport
counts as opening, then sees "not at end" and stops following. No `follow` input or output as web `v-model:follow`.
`log.spec.ts` never starts empty and has no long line; add both.

### M24. Log escapes shown raw or misread (group log)

`log/ansi.rs:90`. Doc claims all non-SGR escapes are dropped; only CSI is. OSC 8 links and title sequences print as text.
Colon parameters (`38:2::r:g:b`) parse as 0 and reset the style. Parser is hand-rolled without a named reason; `vte` is
already in `Cargo.lock` through `alacritty_terminal`. Fix: parse with `vte`.

### M25. Find bar and settings frame keyboard (group panels)

`panel/frames.rs:520`: `capture_key_down` on the whole bar turns Enter on focused Previous or Close into Next.
`:282` and nav column: settings content and nav have no scroll, and nav rows take no keyboard focus.

### M26. Siblings share keyed state (group panels)

Constant ids: `panel/tabs.rs:150` `"tabs"`, `log/oplog.rs:168` `"code-block"`, `controls/surface.rs:239, 322`
`"empty-state-delay"`, `"inline-state-delay"`. Two of a kind under one parent share scroll offset or delay timer.
Fix: derive from the test id.

### M27. Two button and two text input primitives (group widgets)

`kira-ui/src/widgets.rs` `Button`, `TextInput` beside `controls::ActionButton`, `forms::FormInput`. Palette, prompt,
combobox, find bar, log jump and `kira-core/src/view/update.rs` use the first pair, all else the second. Focus, tooltip and
disabled rules are kept twice. No requirement is named. Fix: move callers to `controls` and `forms`, delete `widgets.rs`.

### M28. Primary confirm opens without focus on Confirm (group dialog)

`kira-ui/src/overlay/confirm.rs:121`, `controls/press.rs:14`. `focus_for` keys its handle by the id stack of the caller.
`Confirm::render` calls it outside the dialog surface, the button inside it, so they hold two handles. Initial focus goes to
a handle no element tracks. Scratch test: focus lands on the dialog, Enter runs nothing. Web focuses the confirm button.
Fix: pass the handle to the button instead of looking it up twice. `focus_for` doc must state the scope rule.

### M29. Token and vendor pushes run no Rust check (group hooks)

`scripts/hook-scope.sh` `rust_targets`. `packages/theme/src/tokens.css` is read at build by `kira-ui/build.rs:8`; a renamed
token breaks compile. `apps/kira-space-gpui/vendor/` holds the patched gpui-component. Both print no target, checked by
running the function. CI runs no Rust check, so a push with only these files is never checked.
Fix: map `tokens.css` to `kira-ui`, `vendor/` to all crates.

### M30. Token guard refuses correct token use (group hooks)

`scripts/check-tokens.sh:59-61`. Pattern `(rgb|rgba|hsl|hsla)\(` also matches `colours::X.hsla()`. `.bg()` needs that call,
as `Colour` has no `Into<Fill>`. First view crate outside `kira-ui` that colours anything is refused.
Fix: do not match the method call without arguments, and add a case for it.

## Weak tests (seeded breaks that stayed green)

Breaks of one crate ran together, then were reverted. A pushed fix for these is a test, not product code.

- T1 (group query, minor). `kira-query/src/hub.rs`: `client::invalidate_all` removed from the lost-events path. No
  test failed for it; `lost_events_mean_a_snapshot_again` covers only `hydrate`. Plain queries would
  show stale data after dropped events. Add an open `Query` to that test. Removing `channels::renew` was caught.
- T2 (group dialog, minor). `kira-core/src/view/confirm.rs:63`: `Tone::Danger` drawn as primary. 108 `kira-core` tests
  passed. Every destructive question would lose its safe focus and red button. Test the mapping through the drawn host.
- T3 (group repos, minor). `kira-core/src/repos.rs`: `reload` after a failed reorder removed. Green; list keeps an order
  the backend refused.
- T4 (group repos, minor). `kira-core/src/repos.rs` `reload`: sequence check disabled. Green; an older answer can replace
  a newer list. Same test can hold two calls open and answer in reverse.
- T5 (group update, minor). `kira-core/src/update.rs:187`: dismissal written under a wrong key. Green; dismissed update
  returns after every restart. Test write, new `AppUpdate`, `load_dismissed`.

## Nit

- N1 (group tidy). `kira-app/src/window.rs:373` comment cites a review finding id; `kira-app/src/host.rs:276-279` cites a
  phase in a runtime string.
- N2 (group query). `kira-query/src/mutate.rs`: with overlapping writes, a later success clears the error of an earlier one.
- N3 (group tabs). `kira-core/src/view/tabs.rs:70-140`: pinned tab shows Close and Duplicate entries that do nothing. Web
  shows only Copy name, which the Rust menu lacks although its doc comment claims a copy.
- N4 (group picker). Default English in widgets: combobox "Show more", "Current"; find bar "Previous", "Next", "Close"; log
  "Jump to latest". Catalog check cannot see them. Make labels required arguments.
- N5 (group picker). `picker/rank.rs` `match_term`: a label whose lowercase has another byte length ("İ") matches no query.
- N6 (group tidy). Empty `impl TextPrompt {}`, `impl Menu {}`, `impl EmptyState {}`.
- N7 (group hooks). `docs/architecture/gpui-testing.md` table "Attributes without a mark field" says `aria-pressed`,
  `aria-invalid` and `placeholder` are read as `data-*`. `driver/selectors.ts` now maps all three.
- N8 (group tidy). `examples/terminal/src/view.rs:222`: doc comment of `cell_at` sits on `locked_cell`.
- N9 (group tidy). `kira-ui/src/lib.rs:8`: `pub mod gallery` has no feature gate, so about 2,250 lines of gallery pages and
  sample text compile into the production crate.
- N10 (group tidy). `kira-gallery/src/coverage.rs` matches `{name}(` as a substring: `context_menu(` satisfies `menu(`. Needs
  a word boundary.

## Close before the freeze

Already parked or in the handover, not counted as new. Freeze makes each one costlier.

- W6. `settings.rs` `patch` returns `false` while a write is pending, so a quick second toggle is lost. `mode.rs` A, B, A
  leaves the backend at B.
- W4. Four reorder rules: `scripts.rs` `place_ordered`, `repos.rs` `move_id`, `tabs/store.rs` `move_block`, `kira-ui`
  `tree/reorder.rs` `move_key`. Overlapping reorders flicker.
- W3. Still open: `kira-app/src/main.rs:48-49` runs `backend.shutdown()` and exit code 5 after `run()`, which macOS never
  reaches; `on_app_quit` (`:94`) only flushes `Persisted`.
- W10. Hourly update poll closes a dialog the user opened by hand for a dismissed target.
- W12. Fire-and-log write copied in `workspace.rs`, `update.rs`, `file_links.rs`, `external.rs`, `oplog.rs`, `agents.rs`,
  `git_credential.rs`.
- Handover gaps still true: no Tab loop in dialogs, no submenu flip, no pointer drag reorder, picker popover without input
  focus on open, Shift+F10 on a tab unbound, `FrameParts` empty in `Shell`, `operations_visible` and palette command list
  without a caller, 3 GPUI widget spec failures.

## Nothing found

`kira-i18n`, `kira-css`, `kira-backend` diff, `kira-testhost` diff, `kira-gallery` logic other than N10, `examples/grid`,
example harness, `specs/compare.ts` and `specs/look` (pure split), lint stamp and lint runner changes, spec lock,
`check-conventions`, `check-catalog`, dedup baseline (lowered 49 to 30), pre-commit and pre-push stamping, `primitives.md`.
In `kira-ui`: nav, list keys, tooltip, surface colours, badge, tone, kbd, icon, style, tokens, fonts, marks, save bar.
Diff holds no Go file.

## Coverage

- Read fully: `kira-backend` diff, `kira-query`, `kira-core`, `kira-app`, `kira-ui` outside `gallery/`, `kira-i18n`,
  `kira-css`, `kira-gallery`, `kira-testhost` diff, example and harness diffs, scripts, hooks, widget specs, TS driver,
  architecture docs diffs except `ui-conventions.md`.
- Sampled: `kira-ui/src/gallery/`, web gallery twin pages, `gallery.json`, `spec-lock.json`, format case tables,
  `ui-conventions.md`, `DEV_ENVIRONMENT.md` and `WORKING_AGREEMENT.md` diffs.
- Skipped: running any UI spec; they were read only. `kira-wire` has no change in the diff.
- Seeded: `kira-query` 2 breaks (1 caught), `kira-core` 4 (0 caught), `kira-ui` 5 scratch tests that prove I5, I6, I8, I9,
  M13, M28. `kira-app` and `kira-backend` had no seed.
