# P964 review: packets A (windows, quit) and C (backend restart relay)

Commits `b9dca7bc31` and `dd084effaf..87e1ef9f5a`, merges `2ca78de160` and `65161cbfda`, tip `2b5c9ec85a`. All findings
state: open. Paths are under `apps/kira-space-gpui/crates/` unless they start with `apps/` or `internal/`.

Counts: critical 0, important 6, minor 9.

Method: diff and source read against the plan and the Go side of each call. Reuse: `primitives.md`, `families.ts`,
`codegraph_explore`. Nothing compiled or run: each scenario is derived from source, none was reproduced.

## Important

- **AC-1** `kira-backend/src/relay.rs:167-169`, `:351-355`. A quit held during a crash can lose unsaved edits. `swap` sends
  `quit` to the new backend right after it queues `RESTARTED`. The UI thread sends unsaved counts again only when it handles
  that event (`kira-app/src/unsaved.rs:47-53`). Go's `ShouldQuit` (`internal/shell/quit.go`) reads those counts, and quit is
  sent first. Scenario: edit a file, backend dies, Cmd+Q before the replacement is up. Go sees 0 unsaved, flushes and exits
  with no prompt. The draft is gone. The comment "the next backend asks" does not hold, and the relay test
  `a_crash_brings_a_new_backend…` asserts this order. Fix: `restarted` in the app releases the held quit after its
  unsaved calls were answered; change the test with it.
- **AC-2** `kira-studio/src/connections.rs:86-144`. Connection states survive the restart. The store reads once at boot, then
  only follows pushes; it has no `on_resync`. The new backend has no live connection and pushes no state for it. Scenario:
  connected database, backend dies and restarts. The tree and console still show "connected". Every query fails with
  "connection … is not connected" (`apps/kira-space/internal/adapterhost/browse.go:48`), and `tree/mod.rs:258` skips the
  connect because of the stale state. The user must disconnect and connect by hand. Fix: on resync, clear states and hydrate.
- **AC-3** `kira-app/src/start.rs:96`, `kira-app/src/restart.rs:56-59`. Go ignores `--restarted` at this tip (packet B1 owns
  it). `FirstWindows` (`apps/kira-space/internal/appboot/appboot.go:122-137`) purges review, capture, files and proof rows, so
  Go does not know the windows the app kept. Scenario: Files window with an unsaved edit stays after a restart, user closes
  it. `closing` gets a nil view and answers Close at once (`internal/sidecar/hostadapter/windows.go:208-211`). No prompt, edit
  lost. Focus and bounds reports of that window are dropped too. Fix: B1 must land before the phase ends and register kept
  windows, not only keep rows. Test: close a kept dirty window after a restart, expect the prompt.
- **AC-4** `kira-app/src/restart.rs:56`, `:101-112`. The opened-files window is kept for its unsaved edit, but the edit cannot be
  saved when the file is outside every known repo. Go's `opened` allow-list was in memory only, so `Write` answers
  `ErrNotOpened` (`apps/kira-space/internal/openedfiles/openedfiles.go`). User can only copy the text or discard it, and nothing
  says so. `gpui-backend.md` names the lost list, not this result. Fix: register the kept window's paths again after a
  restart, through a path the user already approved; else tell the user in that window.
- **AC-5** `kira-core/src/tabs/save.rs:1-2`, `kira-core/src/tabs/store.rs:1002-1064`. A tab save that failed during the outage is
  not sent again. The store has no `on_resync`. Scenario: type SQL in a console during the restart (0.25 to 5 s), then stop
  typing. The text is stored only at the next tab change or an orderly close. A second crash or a killed app loses it. Fix:
  on resync, enqueue the waiting snapshot.
- **AC-6** `kira-app/src/window.rs:230`, `:256`, `kira-app/src/main.rs:129-139`, `kira-backend/src/relay.rs:351-355`. No safe way
  out after the relay gives up. `main.rs` promises that windows stay so unsaved text can be copied. But closing the failure
  window, or its button, ends the app at once with no unsaved warning. The failure window comes to the front, so closing it to
  reach the text is the natural move. Meanwhile close buttons of other windows do nothing (`request_close` fails) and
  Cmd/Ctrl+Q does nothing. The writers know the last one. Its cause: `held` stays `Some` for ever, so `quit` only sets a flag.
  Fix: after give-up, quit goes to one app-side path that reads `FileBuffers` and asks when anything is dirty. Failure
  window, Cmd+Q and window close use it.

## Minor

- **AC-7** `kira-ops/src/docker/store.rs:299-324`, `:773`, `kira-ops/src/docker/logs.rs:74`. Docker's subscriptions are
  not renewed. `DOCKER_SERVICE_WATCH`, stats and an open log stream lived in the dead backend. `feed_again` runs only on Docker
  pushes, which need that watch. Scenario: Docker module open during a crash. Stats and live list updates stop, logs freeze with
  no "ended" mark, until the user leaves the module and returns. Fix: on resync, send watch again, `feed_again`, reopen logs.
- **AC-8** `kira-backend/src/relay.rs:233-237`. Quit and window reports get lost between child death and `held = Some`. That gap
  holds the stderr drain, the exit wait and `why`, from reading about 1 s, up to about 2 s. `quit` then goes to the dead
  backend. Scenario: Cmd+Q or logout in that gap does nothing; macOS shows the app as blocking logout. Fix: in `report_window`
  and `quit`, hold when the inner backend is gone; or set `held` before `why`.
- **AC-9** `kira-backend/src/relay.rs:257-261`, `:338-339`. After give-up every window report is pushed to `held` and never
  sent. The vector grows with each move, resize and focus while the app stays open. Fix: drop reports once `failed` is set.
- **AC-10** `kira-app/src/restart.rs:74-84`. The 10 s timer is not tied to its restart. Second restart within 10 s: the first
  timer takes the second `Doomed` set early and closes windows before the backend asks for them. The backend then opens
  them anew, the case line 31 guards against. Fix: keep the `Task` in `Doomed`, so a new restart drops the old timer.
- **AC-11** `kira-app/src/window.rs:291`. `raise` activates the app for every window kind. Scenario: capture popup open over
  another app, hotkey pressed again. Go calls `FocusWindow` (`apps/kira-space/internal/bridge/capture.go:284`) and all Kira
  windows come forward. The popup is a non-activating panel that must raise no other window. `Ready` calls `FocusWindow` too, so
  a first open is affected the same way. Fix: skip `cx.activate` for the capture role.
- **AC-12** `kira-app/src/window.rs:306-314`. `reopen` takes the maximum of `hidden` over all entries. With none hidden all are
  `None`, so a random window wins (map order), the capture popup included. Fix: filter to hidden windows, fall back to a main one.
- **AC-13** `kira-shell/src/notify.rs:51`, `:159`. The focus report is not sent again after a restart: `sent` equals the current
  report. Plan line 204 asks for the focused window to be sent on resync. Scenario: restart while a terminal or task is in
  view. Go does not know it and shows notes for it until focus or tab changes. Fix: on resync, clear `sent` and send.
- **AC-14** `apps/kira-space-gpui/Cargo.toml:50`. `kira-app/src/macos.rs` calls `NSScreen::deviceDescription`, which needs the
  `NSGraphics` feature of `objc2-app-kit`. It is not listed. The build relies on feature unification with GPUI's macOS crate, so
  a GPUI update can break it. Fix: add the feature.
- **AC-15** `kira-core/src/boot.rs`, `kira-core/src/view/window_boot.rs`. A window that boots during an outage fails and stays on
  the failure view. No resync retries it; the user must press Retry although the backend is back. Fix: retry a failed boot on
  resync.

## Checked, no finding

- `macos.rs` memory safety: main-thread use, view cast, `Retained` window in the spawned `orderOut`, `class_addMethod` type
  string, no existing `applicationShouldTerminate:`. The callback touches only atomics and the short relay lock.
- Relay: in-flight calls fail once, nothing is sent twice, `RESTARTED` precedes the new backend's events, no lock cycle found
  in `swap`. Hub backlog keeps `RESTARTED`. Script runs correct themselves: Go pushes each ended run at start.
- Geometry matches `internal/shell/window.go`. Security: no new input surface.
- Performance: one atomic load per call, one short lock per window report. Only AC-9 grows.
- Duplication: none found. New seams have `primitives.md` rows. No guard fits the three fixed restart delays.
- Merge `65161cbfda`: conflict only in module lines of `kira-app/src/lib.rs`, both sides kept.
- `backend.shutdown()` can block the UI thread up to 30 s on quit. Planned grace period, windows are already flushed.
