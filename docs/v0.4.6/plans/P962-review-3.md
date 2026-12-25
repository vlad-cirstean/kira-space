# P962 review 3: functional and port commits

- Base: `1b0a230189`, tip read by the last review session (`0f85f5c1fb`, closed in `bb021807de`). Two
  reviews happened after round 2: `9a96723d44` (base `480e1c1707`, tip `24b73d6065`) and that one.
- Tip: `d7e3ad8440`.
- Method: diff, GPUI source, Vue source and Go service read. Nothing built, linted, tested or seeded:
  every finding comes from reading.
- Counts: 0 important, 7 minor.

## Commits read

- Git: `b6a10f6f23` `e4af950076` `198293a428` `f5311fa150` `6aac04559a` `6418b46caa` `e2ff7186b8`
  `ee3fa4a8b6` `aa7fbaf676` `e7a9b61831` `6ef09e4583` `3de91b2c92`.
- Other screens: `97bbc30872` `5c5b03571b` `4469bbcfd2` `e9e4285194` `161e23f992` `5fb440a48b`
  `f60893d1be` `e2fc246a9e` `516a575181`.
- Shared: `cd47255e80` `3e3ed3201e` `0684d8ceaf` `7e615a4e1b` `7b0964f14b` `4fd48f0854` `6969cb93f5`
  `db236ed9c5`, and `d7d286e222` (style guard).
- API, before base but absent from both later reviews' tips: `605645d8b8` `ce3061ab49` `a580f316b9`
  `3eb20fdc1b` `6cb523543d` `bacfbe1034`. Nothing found.

Not covered:

- P965 Part 2 style migration of screens, and `kira-ui` files still being edited (excluded by scope).
- `e16b966353`: only its query-state, approval and part of its table and surface changes were read.
- Docs, tests, baselines. Commits after the tip.

## Findings

### 1. Minor, functional: graph counts as shown while its repository is not. Owner: kira-git

`apps/kira-space-gpui/crates/kira-git/src/view.rs:218` (`shown`), used by `focus_changed` at `:223` and
by the tabs observer that calls `set_suspended`.

`shown` reads only the active tab of the view's own repository slot. That slot keeps its active tab
when the window shows another repository or another module. Web `appFocused`
(`packages/git-ui/src/App.vue:1161`) needs `graphVisible`, which
`packages/workbench/src/components/MainView.vue:46` derives from the active workspace and `suspended`.

Failure: open graph of repository A, switch to repository B or to Studio. A never sends
`focused: false`, so Go polls its change requests every 5 minutes instead of 15 and pending checks
every 2 (`gitsession/crsync.go:145`, `:629`). Hidden graph also goes on applying refreshes. Back on A,
no sync is sent, so pull requests can be minutes old.

Fix: in `shown`, also compare `WorkspaceStore::visible_workspace` (`kira-core/src/workspace.rs:154`)
with `code_repo_id`. Observe the workspace and mode stores next to the tabs store.

### 2. Minor, functional: view built in an inactive window starts as focused. Owner: kira-git

`kira-git/src/view.rs:430`, `app_focused: true`.

Failure: graph view is built while the window is in the background. First activation finds
`focused == app_focused` and sends no sync. Web computes the start value from real focus.

Fix: start from `window.is_window_active()`. Same change as finding 1. When it starts false, tell the
backend, whose syncer also starts focused (`crsync.go:120`).

### 3. Minor, functional: disabled "Add row" button loses its name. Owner: kira-data

`kira-data/src/grid/tools.rs:400`. `tool_button` (`kira-data/src/paged.rs:346`) sets a tooltip and no
name, so the tooltip text names the button. `7e615a4e1b` had `.name(..)`; the merge with `5c5b03571b`
dropped it.

Failure: on a read-only, masked or lost connection a screen reader hears "read-only" text as the
button's name, never "Add row". Web keeps `aria-label` apart from the tooltip
(`DataToolbar.vue:295`).

Fix: add `.name(say(studio::GRID_ADD_ROW_LABEL, cx))`.

### 4. Minor, functional: leaving the window undoes an earlier dialog resize. Owner: kira-ui

`kira-ui/src/overlay/modes.rs:133`, activation observer in `Dragged::keep`.

Observer acts on any active drag, not only its own, and sets `size = before`. `before` is written only
when a resize starts.

Failure: resize a dialog, later drag something else in it, switch window mid-drag. Dialog jumps back to
its size before the last resize. A size set by keyboard is lost the same way.

Fix: keep `before` as `Option<Size>`, set at resize start, taken at drop. Act only when it is `Some`.

### 5. Minor, functional: character diff marks scatter over rewritten lines. Owner: kira-editor, vendored gpui-component

`kira-editor/src/diff/mod.rs:370` picks `DiffInlineUnit::Character`.
`vendor/gpui-component/src/diff/presentation.rs:281` then skips `MIN_INLINE_SIMILARITY`, and `push_run`
joins only touching runs.

Failure: a line replaced by an unrelated one shares scattered letters, so it draws many one-letter
marks. Monaco, the web's editor, joins runs across short unchanged gaps.

Fix: join runs separated by a short match, or keep the similarity threshold for characters too and mark
the whole line below it.

### 6. Minor, duplication: opening a change request, written twice. Owner: kira-git

`kira-git/src/view.rs:1255` repeats `kira-git/src/detail_pane.rs:190` and the noun fallback of `words`
(`detail_pane.rs:215`): same host call, same noun rule, same error message.

Reuse search: `codegraph_explore` shows both as the only callers of `Host::open_change_request`
(`kira-git-state/src/host.rs:334`). No row in `primitives.md`, no family in `families.ts`.

Fix: one helper in kira-git that opens the request and returns the error text. Each view announces it.

### 7. Minor, duplication: two `tipped` wrappers. Owner: kira-ui overlay

`kira-git/src/refs_popover.rs:1181` (also used by `review_comments_pane.rs`) and
`kira-data/src/celleditor/view.rs:79` both wrap a child in an id, `delayed_tooltip` and `tooltip_card`.
Only the first records `data-kira-tip`.

Reuse search: `primitives.md` tooltip row names `kira-ui/src/overlay/mod.rs`; `codegraph_explore` finds
`Badge::tip` (`kira-ui/src/controls/badge.rs:182`), which covers pills only. Family `library-tooltip`
catches a direct library tooltip, not this wrapper.

Fix: one `tipped` in `kira-ui/src/overlay/tooltip.rs`, both callers on it, named in the tooltip row of
`primitives.md`.

## Dimensions

1. Architecture, maintainability, security: nothing found. No read commit touches a credential of a
   driven CLI.
2. Functional: findings 1 to 5.
3. Performance: no separate finding. Finding 1 costs extra polling.
4. Duplication: findings 6 and 7.
