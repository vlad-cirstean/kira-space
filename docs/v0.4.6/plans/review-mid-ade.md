# Mid-chapter review: kira-ade, kira-review, kira-review-window

Base `e7c1453fb3`, tip `8b327c9d12`. Paths below are relative to `apps/kira-space-gpui/crates/`.
Read from diff and source; nothing built, linted or run, so scenarios are traced, not reproduced.
Line numbers are at the pinned tip.

Counts: 0 important, 6 nits.

Coverage:

- Read in full: the whole diff of the three crates (71 files).
- Source around the diff, whole or most: `kira-ade` `launch.rs`, `port.rs`, `links.rs`, `plan/ask.rs`,
  `plan/flow.rs`, `plan/day.rs`; parts of `plan/row.rs`, `plan/card.rs`, `repos.rs`, `workflows.rs`;
  `kira-review/src/diff_view.rs` toolbar; `kira-review-window` `files/search.rs`, `review/submit.rs`,
  `review/sync.rs`, `review/send_bar.rs`.
- All other files: diff only, surrounding source not read. Vue was compared only where a hunk
  changed behaviour. A clean result there is weaker evidence.

## Mod+Enter submit in launch, ask and port

Absent at the pinned tip: the three dialogs use a bare `primary_button`. It lands later, in
`8f09b61ed5`; that commit was read as well.

Within its own dialog a held chord does nothing unintended:

- `submits` runs one submit per press and waits for release.
- `plan/ask.rs` submits only when the send button could: draft ready, not blocked, no send pending.
  It never picks "Delete anyway" or an override.
- `port.rs` covers import and export only. A finished import or export leaves no preview, so a second
  submit is a no-op. Backups has no chord, so restore cannot fire.
- `launch.rs` `save_hosts` returns while a save is pending.
- `review/submit.rs` checks `ready`, which includes `posting`, before it posts.

One risk stays, outside these crates: the latch dies with the dialog. On X11 a held chord that closes
the ask dialog can answer an approval that opens next. That is finding 2 of `review-mid-shell-core.md`;
its fix covers these dialogs.

## Nits

### 1. A refused `AsyncAction::run` has already sent its call

`kira-core/src/behaviour/action.rs` promises a refused run sends nothing. That holds only when `work`
creates the call. `Backend::call_raw` writes the request at once (`kira-backend/src/sidecar/mod.rs:180`),
and a dropped call is cancelled, so the backend may or may not have done it.

New in this diff: `kira-review-window/src/review/actions.rs:230`, `review/send_bar.rs:100` (its
`if sending` guard was removed too), `review/sync.rs:138` and `:157`.
Same pattern, older: `kira-ade/src/launch.rs:465`, `port.rs:307,331,372`, `workflows.rs:353,375`,
`repos.rs:244` (`write` takes a made call).

Scenario: most buttons are disabled while pending, so it needs a control that is not. `repos.rs` has
them: the colour picker, hide and remove share one action and only "Add folder" shows pending. Pick a
colour, then another before the first answers. The second is sent, cancelled and dropped with no
message; the page keeps the first colour whatever the backend stored.

Fix: build the call inside `work`, as `activity.rs:847` and `forward.rs:68` do. Make `write` take a
closure. In `repos.rs` also disable the controls while the action is pending, or give each its own.

### 2. Every sent dialog leaves an `AsyncAction` behind

`kira-ade/src/plan/flow.rs:139`, `plan.rs` `sends`. The map gets one entry per dialog instance and
nothing removes one. `sessions_menu.rs:447` `taking` does the same per session id.
Scenario: a long session with many sends; small per entry, but it only grows, and each settled entry
keeps its error text.

Fix: remove the entry when its run has settled and the dialog is closed.

### 3. Comment on dialog sends promises more than the code does

`kira-ade/src/plan/flow.rs:144` says a send runs to its end even if the window closes. The held future
awaits a task made by `cx.spawn_in(window, …)`, whose later steps update that window. Once it is gone
they fail, and the send stops at the next step.
Scenario: close the window between a flow's first call and its next. The remaining calls are never
made, yet the comment says they are. Behaviour is older than this diff; the claim is new.

Fix: run the steps on the app context, or say only that closing the dialog does not stop the send.

### 4. Link columns search for their height one pixel at a time, on every draw

`kira-ade/src/links.rs:64-87`, called from `flow` at `:836`. `weights` are pixel heights. `balanced` starts
at the tallest section and adds 1 until the sections fit, with a new `Vec` per step.
Scenario: a task with many small sections and one short of fitting costs hundreds of steps and
allocations per frame while the panel redraws.

Fix: binary search over the limit, or keep the result by weights and column count.

### 5. `open_agent_terminal` exists twice

`kira-ade/src/plan/flow.rs:466` has the body of `kira_core::view::agent_start::open_agent_terminal`, which
`kira-review-window/src/review/agent.rs` uses. The size literals are gone since `7908d63f22`; the copy
stays. Same as finding 3 of `review-mid-shell-core.md`, listed here so its owner sees it.

Fix: call the shared one and delete the copy.

### 6. Leftovers

- `kira-review/src/parts.rs` holds one doc comment and no code; `lib.rs:12` still declares it. Delete both.
- `kira-review/src/diff_view.rs:119` "Numbers the reads" and `review/layer.rs:66` "Each read's turn"
  describe counters that are gone. Drop the lines.
- `kira-ade/src/plan/tip.rs:50` `tone: Option<Tone>` is always `Some` (`:382`). Make it `Tone`.

## Checked, nothing found

- "Go to file" stays hidden on deleted and uncommitted files, as in Vue.
- File search drops an older start's reply and its early batches; a failed start shows its error.
- A setup retry runs from inside the finished send without being refused by it.
- Right click and menu key on nested card and row menus open one menu.
- Session read marks and the working poll stop on hidden windows.
- Playbook editor height went from 288 to 180 px by intent, to match what the web draws.
