# P964 review: packet D (application menu) and the A/C fixes

Commits `24f4b2b642`, `fb6243f88c`, `d16bbc89b6`, `50802bf2d9`, and fixes `5615bd2cc4..9907998160`, tip `efb90ad328`. All
findings state: open. Paths are under `apps/kira-space-gpui/crates/` unless they start with `apps/` or `internal/`.

Counts: critical 0, important 1, minor 5.

Method: diff and source read against the plan, the Go side of each call and the GPUI 0.3.0 source. Reuse: `primitives.md`,
`families.ts`, `codegraph_explore`. Nothing compiled or run: each scenario is derived from source, none was reproduced.

## Important

- **D-1** `kira-backend/src/relay.rs:154-175`, `:356-374`; `internal/sidecar/server.go:302`, `:342`, `:364`, `:408`, `:435`.
  Quit or close soon after a restart can still lose unsaved edits (rest of AC-1). The fix covers only a quit asked before
  `swap`: that one waits for the unsaved answers (`kira-app/src/restart.rs:136-160`). After `swap`, `quit` and
  `request_close` go straight to the new backend. `swap` runs once the child said hello. Go says hello in `NewServer`,
  before `appwire.Build` and `Serve` (`apps/kira-space/cmd/kira-backend/main.go`). Until `Serve`, the quit, each call and the
  report loop wait in separate goroutines, and `close(s.ready)` releases them in no order. Scenario: edit a file, backend
  dies, Cmd+Q or window close after `swap` while Go still boots. Go can read 0 unsaved before `SetUnsaved` ran, so it quits
  or closes with no prompt. Fix: the relay holds quit and close until the app says its unsaved counts were answered, or
  `window::quit` and `begin_close` wait for reports in flight (`unsaved.rs` `tell` fires and forgets them). Test: quit and
  close between `RESTARTED` and the `SetUnsaved` answers.

## Minor

- **D-2** `kira-app/src/menu.rs:192-197`. Review code does nothing, and `.disabled(true)` probably does not grey it on macOS.
  GPUI sets `setEnabled`, but its delegate also implements `validateMenuItem:`, which answers `is_action_available` only.
  That is true when a global listener for the action type exists, and `Shortcut` has one. AppKit auto-enabling is not
  turned off, so its answer should win. Same cause: every chord item looks enabled with no handler. The missing command is
  known (`P962-review.md` R8, `P962-sessions-helper.md`), but no `SPEC.md` row names it. Fix: leave the item out, or give it
  an action type with no listener, until R8 lands. Give R8 a row or a known-open item. Check the look on a Mac.
- **D-3** `kira-app/src/window.rs:634`, `:748`. Close window (menu and chord) does nothing in a window without a frame:
  still booting, boot failed, capture popup, failure window. `WindowClose` is registered only by `build_frame`, and
  `app_wide` does not serve it. The Wails role closed any window. Fix: serve it in `menu.rs` for the active window, through
  the same path as its close button.
- **D-4** `kira-app/src/menu.rs:102-107`. Settings and Check for updates can open in the wrong window. The fallback takes the
  first key of `Registry::keys`, which is `HashMap` order. Scenario: two main windows, review window in front, Cmd+comma. An
  arbitrary main window is raised. Fix: take the frontmost main window from the window stack, then a stable one.
- **D-5** `kira-studio/src/connections.rs:120-138`, `kira-ops/src/docker/logs.rs:90-94`, `:144-146`. The AC-2 and AC-7 fixes
  hang on `on_resync`, which also fires when the hub drops a backlog over 4096 events (`kira-query/src/hub.rs:64-94`). Then
  the backend and its connections are alive. States are cleared first, so live databases show "disconnected" until `hydrate`
  answers, and stay so when it fails. Log panes lose their lines and reopen. Fix: clear only on `RESTARTED`. On a plain
  resync, replace the states with the answer.
- **D-6** `kira-app/src/menu.rs` tests. The plan (`P964.md:287`) asks for a test that each action reaches the active window's
  handler and that New connection opens its dialog. `items_run_with_and_without_a_window` counts a subscriber of its own and
  runs New window. No test covers the real subscribers, or which window `app_wide` picks. Fix: add both with two windows.

## Checked, no finding

- Global action order: `app_wide` runs before `Commands`, and no command runs twice.
- Menu pushes (`push_local`) reach only the active window. New request and Import Postman work with the side bar closed: the
  API panel is made with the window. Menu paste in the terminal does not double with its key handler.
- Fixes: boot retry, tab save on resync, close timer, reports after give-up, and quit or close after give-up hold in source.
  AC-3 is fixed: kept windows are registered before `Serve`. D-1 is the only part still open.
- Menus are set once. The plan wants a rebuild on a language or shortcut change, but neither changes while the app runs.
- Performance: menus are built once, and `is_gone` adds one non-blocking wait per report.
- Security: no new outside input. Duplication: `stop_all` and `open_window` are shared, not copied; the menu has its
  `primitives.md` row.
