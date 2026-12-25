# P969 and P964 B1 review: CI checks, Go side of OS events and restart

Commits: P969 `6dcc5506c2 9bc7201cc9 b272cba9e5 13b295e906`; B1 `2e16dd00ed dc8447124f 035ac72318 431d7246b8 c6c69661ee`.
Read at tip `57e4109c70`. All findings state: fixed. CI-1 `6518ef41c8`, CI-2 `370557a118`, CI-3 `7ce341b42f`,
CI-4 `fd22a25b72` and `59d7e120ab`, CI-5 `e77b9872f7`, CI-6 in the commit that wrote this line, B1-1 `51641e62c6`,
B1-2 `f5a95ee483`, B1-3 `7020473f62`.

Counts: critical 0, important 5, minor 4.

Method: diff and source read. Reuse: `primitives.md`, `families.ts`, `codegraph_explore`. Nothing built, linted or tested, and
no CI run was read: each scenario is derived from source. CI-1 was counted with `git log` and `git diff-tree`.

## Important

- **CI-1** `scripts/checks/specLock.ts:192`, `:195-212`. `checks (Linux)` fails on the chapter PR as it stands. Three commits
  authored after `PER_COMMIT_SINCE` (2026-12-24T18:15Z) add lock rows beside other files: `03346b8f36` (5 crate files),
  `96f32e6319` (20 files) and `70f1f5939d` (`docs/architecture/gpui-testing.md`). The base is `origin/main`, so
  `commitViolations` reports 26 hits in `conventions`. All three are merged into the chapter branch, so no new commit clears
  them. Nothing warned the writers: no hook runs the rule. Fix: name these three commits as accepted, or move the cutoff past
  the last one (with its lock row). Then run the rule at join over the wave's commits, before they land.
- **CI-2** `.github/workflows/pr.yml:229-246`, `.github/actions/rust/action.yml:14-23`, `scripts/rust-check.sh:78-79`.
  `rust (Linux)` fails on a cold crate cache, before clippy and tests. `rust-check.sh` runs `cargo-shear --offline --locked`,
  which reads full `cargo metadata` (`MetadataCommand` without `no_deps`), so it needs every locked crate on disk. Nothing before
  it fetches them: `cargo fmt` and `crates.ts` read `--no-deps` metadata, `install-cargo-shear.sh` fetches its own crates only.
  `actions/cache` saves only after a green job, so this job never warms itself. A cache saved by `ui-gpui-shard` does not help
  either: its build of one package skips crates of other platforms, which metadata still wants. Fix: run
  `sh scripts/cargo.sh fetch --locked` before cargo-shear, as `scripts/checks/cargo.ts` does when offline metadata fails.
- **CI-3** `docs/PACKAGING.md:592-598`, `.github/workflows/pr-auto-merge.yml`. The new jobs block no merge. The ruleset list of
  required checks names neither `rust (Linux)`, `ui-gpui (Linux)` nor `app (macOS)`, and the job table above it lacks them.
  Auto-merge waits for required checks only. Scenario: clippy, a Rust test or the app bundle is red, the old checks are
  green, GitHub merges and `release-on-merge.yml` tags. Fix: add the three names to the list and the table; the owner adds
  them to the ruleset before the PR opens.
- **CI-4** `.github/workflows/pr.yml:250-301`, removal in `13b295e906`. No CI job opens a real GPUI window.
  `ui-gpui-shard` runs the in-process test host, `rust` runs crate tests, `app-macos` builds and never starts the app.
  `apps/kira-space-gpui/specs/{terminal,windows,grid-copy,parity}.spec.ts` run nowhere: `test:unit` leaves that directory out
  too. `terminal.spec.ts` launches `examples/terminal`, which is gone. P964 E's planned `specs/shell.spec.ts` (tab move, close
  hold, quit, `kill -9`) would land with the same gap. `openbox`, which it needs, is not in the package list of
  `.github/actions/rust/action.yml:11-12`. The `@desktop` tag and the restart-unsaved spec are in no local branch or worktree yet.
  `playwright.gpui.config.ts:35` drops only `@web` and pending titles, so an `@desktop` spec in `tests/ui` would run on
  the headless host only, and the web `ui` project needs its own exclusion. The removal is not in
  `P969-ci-checks.md` or `known-open-items.md`. Fix: with P964 E, bring back a `gpui-window` job that installs `openbox`, builds the
  binaries in a step before the specs (cold build was the timeout) and runs the ported specs; fix or delete `terminal.spec.ts`.
- **B1-1** `apps/kira-space/internal/appboot/appboot.go:128-131`, `apps/kira-space/cmd/kira-backend/shell.go:143-147`,
  `internal/sidecar/hostadapter/windows.go:162-164`, `:207-211`. A crash with the capture popup open leaves a window that closes
  without the unsaved prompt. The popup has a stored row: every window's boot calls `WindowsService.Ensure`
  (`kira-core/src/view/window_boot.rs:88-95`), so the comment "A popup has no stored row" in `kira-app/src/restart.rs:62` is
  wrong. Sequence:
  1. On `RESTARTED` the shell closes the popup and reports `closed`. That report waits for `Serve`.
  2. Go lists `capture-…` through `ListAll`, registers it and asks for a `normal` window. The shell no longer has the key, so
     it opens a new one. The new backend holds no capture item, so the window takes the main role.
  3. `Serve` starts. The queued `closed` drops the view, registry entry and row of the window just opened.
  4. The window is live and unknown to Go. Its bounds and focus are ignored. The user edits a file there and closes it:
     `closing` gets a nil view, answers Close, and the edit is lost.

  The outcome turns on step 1 beating step 2, which is likely: `RESTARTED` follows the hello, Go lists only after
  `appwire.Build`. `TestFirstWindowsAfterRestart` asserts the wrong behaviour for the capture key. Fix: with `restarted`, delete
  capture rows and leave them out of the list; correct the Rust comment and the test. Also make `closing` answer Held for an
  unknown key whose unsaved count is above 0: the shell reports that count before it asks.

## Minor

- **CI-5** `.github/actions/rust/action.yml:14-23`. `rust` and the `ui-gpui` shards save under one immutable key on
  Linux. The first green job wins. When a shard wins, the entry lacks `.tools/cargo-shear-*` and other platforms' crates, so
  each `rust` run compiles cargo-shear again until `Cargo.lock` changes. `cache-warm.yml` warms neither this cache nor the Go
  caches `rust` and `macos-app`, so every new PR starts cold. Fix: put the job name in the key, warm the caches on `main`.
- **CI-6** `scripts/checks/specLock.ts:224-231`. On a manual `workflow_dispatch` run of `pr.yml`, `GITHUB_BASE_REF` is empty and
  the base is `HEAD`. `commitViolations` then reads an empty range and passes, as do the older history rules. A dispatched
  run before the PR looks green and CI-1 shows up only on the PR. Fix: set `KIRA_CHECK_BASE` to the merge base with
  `origin/main` in `checks (Linux)`.
- **B1-2** `apps/kira-space/cmd/kira-backend/main.go:85-88`, `shell.go:90-97`. On a fresh start, OS events and the first windows
  race: `Serve` frees the report loop before `openFirstWindows` ran. A queued `reopen`, or a click on a note of an earlier run
  (`RaiseWindow`), sees no window and calls `ReopenRecord`. On an empty store both sides can create a row, which gives two
  first windows, stored for good. On a filled store the same key can open twice, and the first view's bounds writer is no
  longer cancelled at quit. Fix: call `openFirstWindows` before `Serve` in both cases. Host calls work before `Serve`; the
  restarted path already relies on it.
- **B1-3** `apps/kira-space-gpui/crates/kira-backend/src/relay.rs:356-358` (Rust side, outside the listed commits). `report_os`
  goes straight to the current backend, also while it is dead. Window reports and quit are held, OS events are not. Scenario:
  the user opens a file from Finder during the 0.25 to 5 s outage. Nothing opens and nothing says so. Fix: hold OS events
  with the window reports and forward them in order in `swap`.

## Checked, no finding

- AC-3 holds for review, opened-files, task Files and proof windows: they are registered before `Serve`, and the shell
  sends the unsaved count and waits for its answer before it asks to close.
- The nested-module loop finds `apps/kira-space/tests/claude`, so it does not pass on an empty list.
- Duplication: `NotificationClick` serves both roots, `queueReport` replaces the inline queue, `ttlcache` is the repo's cache.
- Not verifiable from source: disk and the 60-minute limit of `rust (Linux)`. The shared debug target dir here is 19 GB, over
  several worktrees.
