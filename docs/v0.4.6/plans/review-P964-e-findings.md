# P964 review: packet E (real-window specs, `--window` host, two product fixes)

Base `c10b471661`. Reviewed: first-parent commits of `stream/p964-e` up to `b38bc34f4a` (`3882bb4d04` to `6c762bbac7`) and
the resolutions in merges `76ac8e0bad` and `b38bc34f4a`. Read at chapter tip `5041e9b944`. All findings state: open. Paths
are under `apps/kira-space-gpui/` unless they start with `apps/`, `packages/`, `scripts/` or `docs/`.

Counts: critical 0, important 5, minor 9.

Method: diff and source read. Reuse: `primitives.md`, `codegraph_explore`, grep of owners. Nothing built, linted or run:
each scenario is derived from source, none was reproduced.

## Important

- **E-1** `crates/kira-query/src/hub.rs:75-84`. The hub delays almost every event, not only a flood. `since` is set at install
  and after a yield, never after a `recv` that waited. After 8 ms without a yield, the next event finds the slice used up, so
  it waits for a 1 ms timer first. A lone event after idle time always does. Results:
  - Order breaks. `Backend::events` and `docs/architecture/gpui-backend.md` ("Order") promise that an event sent before a
    result arrives before it. The hub now holds the event across the timer while the call's task runs. A mutation's
    answer is then handled before the push that invalidates its cached reads, so the view can show the old value first.
  - Every key echo in a terminal gets the timer's delay on top.
  - The UI test host is hit harder, see E-2.

  Fix: take with `try_recv`; only when the queue is empty await `recv`, then set `since` to now. Check the slice only on the
  `try_recv` path. A real flood still lets results pass a held event: say so in the "Order" text, or yield without a held
  event and accept that it is still queued. Add a hub test: advance the clock 10 ms, publish, `run_until_parked`,
  expect the event with no further clock step.
- **E-2** `crates/kira-query/src/hub.rs:78-81` with `packages/workbench/src/testing/ui/driver/gpui.ts` (`pump`) and
  `crates/kira-testhost/src/app.rs:242` (`settle`). Specs that expect nothing after an event can pass without the event. The
  host's clock is virtual and `settle` does not move it, so the 1 ms timer of E-1 never fires inside `emit`. The event stays
  in the hub until some later wait jumps to the next timer. A positive `expect` jumps and still passes. A check with no wait
  does not: `apps/kira-space/tests/ui/ade-v2-review-uncommitted.spec.ts:78-79` emits, then expects 0 calls at once;
  `apps/kira-space/tests/ui/module-actions.spec.ts:204-206` does the same for `terminalOpen`. Both hold on GPUI even if the
  handler is wrong, once 8 ms of virtual time have passed. The fix of E-1 removes it, since one event never waits then.
- **E-3** `specs/shell.spec.ts:347-360`. "three backend deaths in a row" does not test the rule and depends on timing.
  `CRASHES` is 3 (`crates/kira-backend/src/relay.rs:32,247`): the third crash inside 60 s ends the relay with no new
  backend. The test kills, waits for a new process three times, then kills a fourth. Its third `restarted()` can only
  succeed when a kill lands before the new backend's hello: that is a failed start, which `restart()` retries
  after 1 s and 4 s, not a crash. So a green run proves "all three start attempts failed". When a backend says hello within
  the 50 ms poll, the count shifts: the third crash gives no new process and `restarted()` times out, or a start attempt is
  left over and `boot-failure-quit` never shows. Fix: wait until a call works after each restart, kill three times in all,
  expect the failure view after the third. If the owner wants three restarts (plan, owner question 3), change `CRASHES`
  instead. A second test may keep the failed-start path, on purpose.
- **E-4** `specs/terminal.spec.ts`. Terminal coverage got weaker than the commit message says.
  - Resize of `claude` proves nothing: `cell = width() / longest`, then `longest * cell > before`. That product is
    `width()`, which the `until` above already found greater than `before`. A terminal that never tells its process the new
    size passes. This is the exact fault commit `506349f10b` fixes. Compare `longest` with the longest line from before the
    resize, or read `stty size` again.
  - `less` by wheel: exact rows (303, 298) became "some way down, some way up".
  - Dropped: colours, styles, wide characters and box drawing; scrollback of 5,000 lines with its oldest line; reflow to
    narrow and back; OSC 8 and plain links; replay. "Cases only it could show" is not right for most of them. `--window` has
    `wheel` and `resize` and returns row text, and text carries `runs` with colours. No crate test covers `palette.rs`,
    `screen.rs`, `links.rs` or `view.rs`, so ANSI colours, history size and reflow are now checked by no test.

  Fix: port scrollback, reflow, text and colours of the style rows. State in the plan which web specs own links.
- **E-5** `.github/workflows/pr.yml`, `.github/actions/rust/action.yml:12`, `README.md`. `shell.spec.ts` and `terminal.spec.ts`
  run nowhere but by hand. No CI job, no `check:phase` step and no package script names them. `openbox`, `vim`, `less` and
  `tmux` are in no install list, and neither README nor `docs/DEV_ENVIRONMENT.md` gives the command. The plan's "Verified
  where" table rests on these files for tab move, close hold, quit gate and restart. A break in E-3 or in the quit path
  shows only when someone runs them. Repo rule: full runs belong in CI. Fix: add a job with the packages, leave out or gate
  the `claude` case (it needs the CLI), and add a script plus one line in `docs/DEV_ENVIRONMENT.md`.

## Minor

- **E-6** `crates/kira-terminal/src/view.rs:273-284`. The resize fix is right by reading: only a new size restarts the wait,
  the old size cancels it. No test holds it. The specs print slower than the 100 ms delay or read the size while the program
  is silent. One `gpui::test` with a redraw every 50 ms is enough.
- **E-7** `scripts/checks/webTag.ts:6`, `scripts/checks/specLock.ts`. `@desktop` works today: the web `ui` project leaves it out,
  `playwright.gpui.config.ts` runs it, CI job `ui-gpui` includes it, and it is not on the pending list. But nothing counts it,
  while `@web` has a ceiling. Any web spec can leave the web run by tag, and a test with both tags runs nowhere. Fix: count
  `@desktop` in the lock and refuse both tags on one test.
- **E-8** `packages/workbench/src/testing/ui/fixtures.ts`, `driver/webState.ts`. The mirror is honest: it copies real classes, so an
  assertion still follows the app's own state. It is installed for every web run though, also `ui-timing` and `ui-heap`. A
  document-wide `MutationObserver` with a `querySelectorAll` per added node adds work to the scroll budgets those measure.
  Leave it out of these two projects.
- **E-9** `specs/desktop.ts` (`App.close`). After 10 s the app is killed and the test stays green, so a hang at shutdown is
  hidden, and the backend may outlive it. Throw when the timer fired.
- **E-10** `specs/desktop.ts` (`Stage.launch`). When the first window never shows, `launch` throws before it returns the app, so
  `afterEach` cannot close it: process and backend stay until the display ends, and `afterEach` closes the previous test's app
  again. Close it in `launch` on failure.
- **E-11** `crates/kira-testhost/src/real.rs:64-67`. The host ends the process inside its quit handler, so `main.rs`'s own way out
  (loop returns, windows and stores drop, `ExitCode` from the shared code) runs in no spec. Exit codes 0 and 5 are proven for
  the host only. Note it in `gpui-testing.md`, or run the quit case once on the `kira-app` binary.
- **E-12** `docs/v0.4.6/plans/P964.md:308`, `docs/v0.4.6/SPEC.md:255`. The 22 WebKit failures are part of this packet. The branch
  adds the grid attribute mirror, but no file says which of the 22 pass, which are web only and go to P966, or that the batch
  ran. Write the outcome down before the row is marked Done.
- **E-13** `crates/kira-testhost/src/real.rs:28-32`, `crates/kira-app/src/main.rs:9-12`. `VERSION` is defined twice with the same
  `option_env!` and default. It must match the backend, so export one from `kira_app::desktop`.
- **E-14** `crates/kira-app/src/desktop.rs:29-32`. `data_dir` only forwards to `start::data_dir` and repeats its comment. Make the
  one in `start.rs` public through a re-export.

## Checked, nothing found

- Quit and close path in `desktop.rs`: compared with the chapter's `main.rs` at `66fb0639d9`. Dock Quit and logout go through
  `window::quit` as there, and the dropped `failed()` branch matches the chapter. The quit handler still writes, ends the
  backend, then sets the exit code. No behaviour change on macOS or Linux.
- Hub backlog under a flood: Go joins output for 16 ms or 64 KiB, so 50 MB is about 800 events against a backlog of 4,096. The
  yield does not cause drops there. Events among themselves stay in order.
- `gpui-pending.json`: two keys removed, none added. The merges changed only its `base`.
- Merge resolutions: `storage` and `screenshot` in `real.rs`, `written` over `dyn Storage`, both imports in `fixtures.ts`.
- `approval-chord-approve-shortcut`: no spec or other code used the old id.
- Duplication: XTEST code moved to `harness/src/xtest.rs`, the example uses it; `xvfb.ts` had no user left. Both new seams have
  a `primitives.md` row. No parallel start sequence remains.
