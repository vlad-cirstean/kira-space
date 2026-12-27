# P973 and P974: code review

Base `4a6dec6299`, tip `00927b85e7`. Whole diff read: P973, P974, CI fixes (login-shell probe, grid spec, duplication,
license). P975 and P976 builds are out of scope. Source only: nothing built, linted or run. Crate paths are under
`apps/kira-space-gpui/crates/`. Read with `codegraph_explore`, `primitives.md` and `families.ts`.

Result: no important fault introduced by the diff. 3 medium (2 of them older faults), 4 minor, 1 question.

## Medium

### M1. Terminal and Operations menus stay open on a press outside their view (older; P976 lead confirmed)

- `ContextMenu::render` (`kira-ui/src/overlay/menu.rs`, from 1155) draws its backdrop as `absolute().inset_0()` in the
  parent's box, as `point_popover` does. `deferred` changes paint order, not layout.
- `kira-terminal/src/view.rs:1350`: the parent is the terminal view's root. `kira-shell/src/operations/detail.rs:619`:
  the parent is the `OpsPanel` root. A press in a sidebar, another pane or a bar closes neither menu.
- No blur or outside-press listener closes them. If that press moves focus, Escape goes elsewhere and the menu stays.
- Only these two hosts, outside the gallery. `MenuHost` (`kira-core/src/view/menu.rs`) hosts every other menu.
- Differs from `point_popover`: this backdrop occludes. Made window-wide, it closes and swallows the press, as the
  app's other menus do. So fix it in `ContextMenu` itself, without a press-through or `toggle`.
- P976 section 8 parks it. Same root and same crate: take it in P976, or give it a row.

### M2. Four toggling popovers reopen on the second click (older; the cause P974 fixed for two hosts)

- `open_partitions` and `open_calendar` (`kira-data/src/stream/filter.rs:275,310`), `toggle_saved`
  (`kira-data/src/console/view/saved.rs:73`), `toggle_variables` (`kira-api/src/request/popover.rs:100`).
- Each popover is a child of the bar or view root that also holds its trigger, so the backdrop covers the trigger. The
  press closes, does not stop, and the click toggles it open again: the case in P974 section 9.
- The new sentence in `primitives.md` says a toggled `point_popover` sets `under_toggle`. These four do not.
  P974 section 9 checked three triggers and missed them.
- Fix: P976's `toggle(..)` on each, with one spec per crate. Not probed on the test host.

### M3. Cmd+Q does nothing while the keychain prompt is open (new with `419f04e772`)

- `main.go` calls `appboot.NewCipher()` after `server.Start()` and before `server.Serve`. No window exists until
  `openFirstWindows`, which comes after the prompt.
- Quit goes to the backend (`kira-app/src/window.rs`, `ask_backend_to_quit`). `tQuit` waits in `awaitReady`
  (`internal/sidecar/server.go`), so it runs only after the prompt is answered. No window, no message, no time limit.
- `signals` is already registered and nobody reads it yet, so SIGTERM is held too. After a force quit the backend sees
  its input end, but `run` still blocks and keeps the instance lock: the next start says another instance owns the home.
- Before, the 30 s handshake limit ended this with an error window. Removing the limit is right; the way out is missing.
- Fix: read the key in a goroutine and select on it, `signals`, `server.Done()` and an early quit. On the last three,
  exit. Nothing is wired yet, so there is nothing to tear down.

## Minor

### m1. A take over or launch that lands late drops another task's link card

- `Panel::show_session` (`kira-ade/src/panel.rs:123`) calls `links.drop_card()` with no task check. `Links` belongs to
  the task on screen (`Links.task`).
- `sessions_menu.rs:497` and `launch.rs:374` call it after an async answer. Start a take over in task A, open or edit
  a link card in task B: the answer closes B's card and the typed title is lost. Focus inside the card goes nowhere.
- `acknowledge_denial` in the same change does check its task. Fix: drop only when `links.task == task_id`.

### m2. The axis lock can let go inside one gesture

- `OngoingScroll::filter` (`gpui-0.3.0/src/gestures.rs:59`), used by the grid, the editor and
  `restrict_scroll_to_axis`:
  a packet of 6 px or more, 1.9 times stronger across the axis, sets the axis to none. Both axes then
  pass until the gesture ends. A gap of 28 ms or more between packets starts a new choice of axis.
- So "keeps to the axis it set out on" (`kira-grid/src/view.rs`, `KIRA-PATCH.md`) and P973 done-when 4 ("never")
  say more than the code does. A slow drag or a frame over 28 ms can still shift the grid sideways.
- The specs cannot show it: every packet is `(15, 60)`, and their last step, a sideways packet, relies on the release.
- The library choice stands. Correct the two texts, and add "slow drag with pauses" to owner check 7. Change code only
  if the owner still sees drift.

### m3. A failed `appwire.Build` leaves the login shell running

- `opts.UserEnv.Start()` runs early in `Build`; a later step can return an error (`appwire.go:443`). `main.go` then
  calls `reporter.Fatal`, and no `Stop` ran. The shell has its own session and outlives the process until its profile
  ends. `823ff9cbbf` closes this for teardown and for the runner's failed start only.
- Fix: stop it on the error path of `Build`.

### m4. An editor reused for another text keeps `engaged`

- `Editor::set_text` (`kira-editor/src/view.rs`) clears `engaged` only when the old text was empty. The cell editor
  keeps one `Editor` over all cells (`kira-data/src/celleditor.rs`, `seed`).
- Click in the editor of cell A, select cell B, reach the editor with Tab: B's first word is marked before any act in
  it. Marks need focus, so a plain selection change shows none.
- The plan names only the empty case. Fix: a way to say "new document" that `seed` uses. `set_text` cannot clear always:
  formatting the same text goes through it too.

## Question for the owner

- The phone's box still cuts at two lines (`apps/kira-space/frontend/src/ade/v2/sessions/AdeLastSaid.vue:23`, used by
  `PhoneTaskRow.vue`). The request came from the Mac trial, and P973 does not mention the phone. Keep 2, or 3 there too?

## Checked, no finding

- **P973 against the row.** Three lines with newlines counted, `clamp_lines` and its guard; newest first with
  millisecond text on both sides; marks; `AppleFontSmoothing` in the registration domain with read-back; velocity
  answered with no code. The keychain move is held, as the row says.
- **P974 against the row.** Pick closes before the callback, by click, Enter and custom value; a disabled row and a
  bad custom value do not. No host of `picker_popover` keeps its own close. Jumps of the branch popover, link card and
  sandbox close; a refused Acknowledge stays. `show_session` and `reveal_session` callers match the plan.
- **Security.** No key or item data is logged. Boot order: nothing reads the cipher before `Build`, calls wait for
  `Serve`. A cancelled probe is killed as a group, and its values are never logged.
- **Concurrency.** `UserEnv.Stop` before, during and after `Start` closes `done` once and never blocks past the grace.
  The runner starts the probe only with the lock held.
- **Performance.** `sort_by` only with runs listed; `cut_probe` is test host only; no new work per frame of note.
- **Duplication.** No parallel helper. Axis lock is the library's at each place; `gpui-line-clamp` and
  `gpui-panel-popover` have rows in `primitives.md`. The spec helpers were folded.
- **Tests.** No spec was loosened. The grid spec's extra click removes a real double-click race.
- Mac-only behaviour (text weight, prompt, trackpad) stays with P973 section 10.
