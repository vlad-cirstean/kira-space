# Review P962 helper slices, round 2

Tip `14dc2aba300fe80fd12df8787ec6f58b8c87c3f5`. No single base; per slice: D3 `c5c637a9`, D4 `2f396a98f`,
D5 `0b0d544bd5`, C3 `1f95c372`, C4 `aa21f8ca80`, C5 `e6e1728fc3`, F2 `34b4f7f9`, F3 and F4 `52bc719916`,
D and C leftovers `2bf98c5fa5`. Line numbers are at the tip. Source read only: nothing built, linted, run or
seeded. No race or performance item was observed or measured. Paths are under `apps/kira-space-gpui/crates/`.

Counts: 0 critical, 6 important, 25 minor. Items already recorded in earlier files are listed last, not counted.

## Suspected bug: moved tab loses its state

Confirmed by reading. See H-1.

## Important

- **H-1** `kira-api/src/request/mod.rs:357-370` (`drop_resources`), reached from `kira-core/src/tabs/window_move.rs`
  (`run_move`) and `kira-core/src/tabs/store.rs:452-463` (`drop_all_pages`). `Shared` is one global for all windows,
  keyed by tab id. Source drops its tab only after the MOVE reply, and defers the cleanup again. Go pushes to the
  inbox and emits `kira:tabs:inbound` before it returns (`apps/kira-space/internal/bridge/tabs.go:285-296`). So the
  receiver can take the tab and register its view first; the source cleanup then removes that entry.
  Failure: receiver's `views` entry is gone. `confirm_close` (`mod.rs:321`) returns `None`, which
  `confirm_closes` (`store.rs:535-541`) treats as consent. A dirty request then closes unasked: edits lost. Dirty dot
  and rail colour stay off until the next notify. An op the receiver already started is cancelled.
  Same path, same cause: `kira-data/src/console/view.rs:107` to `console/view/session.rs:64` (`closed`) ends the
  receiver's transaction record and cancels its runs under that tab id; `kira-data/src/view.rs:156` clears its dirty
  flag; `KeptState` goes through `TabRuntime::cleanup`. The private mark already has its fix (`5af666b7c5`).
  Fix: skip global cleanup when another window's store holds the tab, or key by window. Also make a dirty tab
  with no view decline the close.
- **H-2** `kira-core/src/view/frame.rs:143-154` with `kira-api/src/request/mod.rs:309` (`is_dirty`). Only the active
  tab's view is built, and `is_dirty` reads only marks that built views set. A restored modified or scratch
  request that was not shown since start counts as clean. Middle click, Close others or Close all drops it without
  the question. Web derives it from tab state (`state/wiring.ts:24`, `isRequestDirty`).
- **H-3** `kira-ops/src/automations/file_params.rs:121-145` (`secret_row`) with `form_parts.rs:34-70` (`line`). Box key is
  the row index, but the first `typed` closure stays and holds the param name of that time. Secret params A, B, C;
  remove A; type in C's row: value goes to B, and Save overwrites B's saved secret with it. C's box clears itself.
  Tick Secret while a new param's name is still empty: later typing is dropped, value cannot be set.
  Fix: read the name from the model per keystroke, or key the box by a stable row id.
- **H-4** `kira-ops/src/automations/file_smart.rs:142-155`. Budget box is rewritten from the parsed number on every
  keystroke: "0." turns to "0". A decimal cannot be typed; "0.5" ends as "05", a $5 cap in place of $0.50.
  Clearing snaps back. Web is a number input with step 0.1.
- **H-5** Dialog closed while its call is out: the continuation hangs on the dropped dialog, so its outcome is lost.
  - `kira-ops/src/automations/run_dialog.rs:200-272`: start token comes back, no terminal opens, script never
    runs, no message. A smart run starts with no tab.
  - `kira-ops/src/automations/restore.rs:235-300`, `confirm.rs:247,283,325`: same shape; error or follow-up lost.
  - `kira-api/src/http/dialogs.rs` (`SaveDialog.submit`): row is created, tab is not bound, close question hears
    "not saved". Next save makes a second row.

  Close is not blocked while the call runs. Web `RunScriptDialog.vue` does this in mutation `onSuccess`, which
  survives unmount. Fix: open and bind in an app-level task.
- **H-6** (duplication) Config-file form dialog now exists three times: `kira-ops/src/automations/file_dialog.rs`
  (`ask_form`, `apply_model`, `finish_apply`, `refetch`, `discard`), `kira-api/src/environments/dialog.rs:247-469`,
  `kira-connect/src/file_dialog.rs:572-741`. D2-7 predicted the third. Only `GuardedDraft` and `ApplyQueue` are
  shared. The copy carried D2-9 with it: `file_dialog.rs:262-307,444-455`, a form answer that lands after Discard,
  or after typing in YAML, calls `draft.edit(result.text)`. Discarded edits come back, or YAML is overwritten.
  Web has one `useConfigFormDraft`. Fix once in a shared owner, with its `primitives.md` row.

## Minor

Correctness:

- **H-7** `kira-api/src/request/tab.rs:417-444`. `save` and `save_then` do not check `loading_saved`. Mod+S while the saved
  row loads opens Save as: duplicate row, tab rebound. `dirty` (`:394-400`) compares with blank defaults
  meanwhile, and after a failed read, so an untouched tab shows modified.
- **H-8** `kira-shell/src/settings/mcp_kept.rs:85-86,184-202`. `save` sets `shown` to the new value while the setting still
  holds the old one, so a render before the reply puts the old text back. Typing 120 over 60 can store 600.
- **H-9** `kira-api/src/grpc/call.rs:219-234`. An event with an error drops `event.status`; one with neither error nor result
  clears `result`. Status chip and trailers are lost where web keeps them.
- **H-10** `kira-core/src/view/config_secrets.rs:108-113,156`. Write goes out before `action.run` can refuse. A second
  Enter or Delete during a pending one is still sent, and its answer dropped.
- **H-11** `kira-ops/src/docker/edit_store.rs:212-236` (`recreate_confirmed`). Exec sessions of the old container stay open;
  web closes them (`ContainerEditView.vue:150`). Their views live as long as the window.
- **H-12** `kira-ops/src/docker/edit_store.rs:261-275` (`reload_edit`). Read failure is swallowed: Refresh does nothing.
- **H-13** `kira-ops/src/automations/file_dialog.rs:382-397`. A successful `flush_secrets` also clears secrets typed while the
  call ran.
- **H-14** `kira-ops/src/automations/side.rs:740-770` (`want_next_fire`). Asked once per cron and zone, then cached. After
  the schedule fires the row shows a past time. A failed ask never retries. Web asks again after each fire.
- **H-15** `kira-ops/src/automations/run_log.rs`. A failed first read leaves `loaded` false: later chunks pile up in `early`
  with no limit and never show; no retry.
- **H-16** `kira-api/src/request/history.rs:181,208`. No order guard: older answer can land last. Success never clears
  `error`. A send during `view_entry` gets covered by the history entry.
- **H-17** `kira-api/src/grpc/schema.rs:237`. Failed variable read becomes an empty list; Describe goes out with literal
  `{{var}}`. Describe is not cancelled when the tab closes.
- **H-18** `kira-connect/src/mcp_settings/rule_dialog.rs:203-218`. Save replaces the exec rule at an index re-read at save time.
  If another window changed the list, a different rule is overwritten. `exec.rs:99` (`write`) silently drops a change
  while another is pending.
- **H-19** `kira-ops/src/automations/run_view.rs:59-77`, `docker/store.rs:893`. Errors of stop, kill and review are swallowed;
  the button does nothing visible. At least use `kira_core::log::fire` (`kira-core/src/log.rs:16`).
- **H-31** `kira-editor/src/diff.rs:229-248` (`move_caret`). Up and Down move the caret line but do not scroll to it, and step
  through folded lines. Past the visible edge the caret line and its blame note leave the view.

Security:

- **H-20** Secret values held as plain strings, not `Secret`: `kira-core/src/view/config_secrets.rs:46`
  (`SecretChange::Set`), `kira-ops/src/automations/file_dialog.rs:81`, `automations/params.rs` (`values`, `initial`),
  `kira-shell/src/approvals/kinds.rs:1526` (`revealed`), `kira-core/src/approvals.rs` (`Inputs`). No leak into a log,
  mark or error found; the type no longer guards against one.

Performance:

- **H-21** `kira-ops/src/docker/logs.rs:211`, `automations/run_log.rs:95`. `Rc::make_mut` runs while the drawn element holds a
  clone, so each batch copies the whole list; docker keeps up to 20,000 lines.
- **H-22** `kira-api/src/request/tab.rs:403` (`publish`). Every self-notify touches `default_global::<Shared>()`: tab strips of all
  windows redraw per keystroke and stream batch.
- **H-23** `kira-api/src/request/find.rs` rescans the full text per render; response panes clone the full response per render;
  `http/edit_raw.rs` parses per draw; `pretty`, `http/compare.rs` and `grpc/view.rs` `beautify` run on the UI thread.
- **H-24** `kira-shell/src/approvals/kinds.rs:2857-2960,3105` (`Preview::table`). Up to 2,000 rows without virtualising,
  text shaped again per cell, redrawn by hover and by the 1 s countdown. `approvals/mod.rs` clones all items and
  compares payload JSON per draw.
- **H-25** `kira-data/src/proof/step.rs:227`. Clones the full step detail per render; entry list is not virtualised;
  JSON parse and image decode run on the UI thread.
- **H-26** `kira-ops/src/automations/side.rs:789` (`is_key_live`). Decodes every tab's state per script per draw, 1 s tick included.

Duplication and nits:

- **H-27** "Text box follows the model value" is written five times: `kira-ops/src/docker/edit_form.rs:261-383`,
  `automations/form_parts.rs:19-108` (`line` and `area` bodies are the same), `automations/params.rs:19-103`,
  `kira-api/src/http/settings.rs:88-131`, `environments/dialog.rs` (`shown`). The copies differ in the parts that cause
  H-3 and H-4. No `primitives.md` row. Make one seam.
- **H-28** Reveal with grace and confirm exists twice: `kira-api/src/environments/reveal.rs:97-173` and
  `kira-shell/src/approvals/kinds.rs:1587-1640`; the second holds a plain string.
- **H-29** Small copies: `glyph(Tone)` in `approvals/card.rs:49` and `approvals/exec.rs:80`; time parsing in
  `approvals/kinds.rs:1432`, `kira-connect/src/mcp_settings/server.rs:310`, `kira-core/src/oplog.rs:151`; `cell_text` in
  `approvals/kinds.rs:2502` and `kira-data/src/proof/page.rs`.
- **H-30** Misplaced or doubled doc comments: `approvals/mod.rs:80`, `kept_box` in `approvals/kinds.rs`, save-as request in
  `kira-api/src/http/dialogs.rs`.

## Still open at the tip, already recorded

- D2-9 in `environments/dialog.rs:463`: `discard` does not cancel the pending apply. See H-6.
- D2-10 in `environments/secrets.rs:95`. D2-11 in `environments/history.rs:29`.

## Not read

- `kira-editor`: only its diff from `c5c637a9` was read, not the whole crate.
- `kira-api`: tails of `grpc/schema.rs` and `http/tables.rs`; parts of `environments/` `cells.rs`, `data.rs`,
  `actions.rs`.
- `kira-core`: `tabs/kinds.rs`, `terminals/file_links.rs`, `terminals/mobile.rs`, rest of `restore/dialog.rs`.
- `kira-shell`: `approvals/exec_glyphs.rs`, `approvals/exec_value.rs`.
- `kira-ops` docker: `resource`, `resources`, `stats`, `common`, `containers`, `disk`, `unavailable`; most of `overview`; rest of
  `detail` and `panel`.
- `kira-ops` automations: `ade`, `preview`, `panel`, `strip`, `vars`, `runs`; rest of `file_tabs`.

## Data view specs

GPUI run of the documents, grid, keyvalue and stream specs after `0ffe86bccb`. Two failures, neither
caused by the dedup (`7ccc090d15`, `b069d7aad8` compared with their parent by reading).

- `studio/data-view.spec.ts:1032`: `run-state` stays `FG_SUBTLE`, not `INFO`, after a synthetic running
  op. Cause not found. The dedup touched neither `run_state.rs` nor `observe_ops`.
- `studio/grid-commit-in-flight.spec.ts:153`: calls `webPage`, which the GPUI driver has no page for.
  Tracked in `gpui-pending.json`.
