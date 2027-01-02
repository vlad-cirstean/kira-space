# v0.4.10: Rust backend

Branch `chapter/v0.4.10`, first phase `P1001` (v0.4.9 ends at `P1000`). Basis: `plans/analysis.md`. Where this file
differs, this file wins.

Owner, 2026-12-31: "The least useless work. This will be the next chapter. 2 sessions, 3 agents each, paralelise as much
as possible. Check the ui migration. The tests first, add incremental review rounds regulalry to ensure resonablybsozed
parts are validated". Later: "No minor increase. And only 1 release. I see no point into a partial one. Ofc nothing new
happens until the release is done. And i expect the migrated go code to be deleted. Not have it in paralel".

## Outcome

- One chapter, one release, v0.4.10. Everything except the Go block runs in Rust, inside the app's own process.
- Go block: Studio, the API client, the agent database and command server, kept variables. One separate Go program
  with its own data file. About 77,000 lines, plus about 12,000 lines of helpers it uses. Ported in a later chapter.
- About 166,000 other Go lines are replaced and deleted. Of these about 158,000 are ported in the areas below; the rest is
  wiring that is no longer needed.
- Nothing new, anywhere, until v0.4.10 is out: no features in the app, Studio, API client or phone.
- Running agents need not survive the upgrade. User data must. Hard reliability matters.

## Start condition

- v0.4.9 is merged (`59bf798946`). This branch starts from it.
- Numbers here come from `bun run core:map` on that code. `plans/analysis.md` keeps the older figures.

## When the Go code goes

The task board calls 278 functions of other areas, so deleting area by area needs a bridge at every step. Compared:

| Order | Same code in Go and Rust on the branch | Code written only to be deleted | App on the branch while porting |
|---|---|---|---|
| **Chosen: delete the whole Go core before porting its features** | Only the shared base (storage, files, processes, runner protocol), about 19,000 lines, for wave 3 | About 65 one-line adapters, one wave | Grows area by area. What is not ported answers "not ported" |
| Delete each area when its Rust replacement works, app stays whole | Each area for one wave | About 465 bridge functions, up to 329 at once | Whole |
| Delete only the loose areas early (Docker, system services), the core in one switch at the end | The core, about 150,000 lines, waves 3 to 8 | About 42 bridge functions plus the adapters | Whole, but the new code does not run in it until the end |
| Delete everything in one switch at the end | All 163,000 lines, waves 3 to 8 | The adapters | Same |

Why the first is possible: nothing ships before the end, so the branch does not need a whole app in between. It needs a
Go version to compare with, and that is a build, not source in the tree.

- **Reference.** P1021 pins one commit whose Go code passes every converted test. Both machines keep that commit in a
  read-only worktree and build one test program from it. Flow tests run against it with `KIRA_TEST_BACKEND=reference`.
  Porters and reviewers read the old code there.
- **P1022 deletes the Go core.** From then on nothing is migrated and still in the tree.
- **Go that stays after P1022,** all of it on purpose:

| Go code | Until | Why |
|---|---|---|
| Go block, its own wiring, doors and data file | Later chapter | Owner decision |
| Helpers the block uses (file access, config files, file watching, SQLite, encryption, processes, ids; full list in P1004), about 12,000 lines | Later chapter | Two programs need them. The Rust twins are the only code that exists twice |
| Flow tests, their harness and fake tools | Stay | They test from outside, so their language does not matter |
| Release index and retention tools (221 lines) and the version rules they share with the updater | P1027 | Release workflow uses them; moved with the updater |

- **Tests go first.** All flow tests are off the Go internals before P1022. About 1,400 unit tests cover code that moves.
  They call Go functions, so they cannot run against Rust. P1022 may only delete a package when each of its unit tests
  has a row in the test ledger: target phase, and "port", "covered by flow test <name>" or "drop, with reason". Their data
  files move to the Rust side in P1022. The port phase closes only when its rows are done. The old tests stay runnable in
  the reference.
- **Way back.** P1022 is one commit range that can be reverted. Going back costs more with
  every wave after it. So all trials with a possible "no" (P1006) are decided before it.

## What v0.4.6 taught

Sources: `docs/HISTORY.md` (v0.4.6), its plans at `5120f6566:docs/v0.4.6/`.

| Then | Here |
|---|---|
| Worked: all 429 UI spec files moved to one surface first, old app as the reference (P959) | Wave 2: all flow tests move first, Go as the reference |
| Worked: pending list, 2,347 of 2,392 at first, 0 at the end | Same list for the Rust backend. It only shrinks |
| Worked: compare script proved no test or assertion was lost; blank app run found tests that pass with nothing built | Both reused in P1001 |
| Worked: shared crates reviewed, then frozen before the screens (P960) | Contracts reviewed in P1007, shared base in P1021 |
| Worked: rolling review in packets of about 6,000 lines, 3 seeded breaks each | A review row after each wave, same packets |
| Worked: one shared build folder, writers only `check`, one runner builds | Same rules, per machine |
| Review found a data loss bug (stale text saved over a newer file) that every test passed | Reviews are never dropped because tests are green |
| Went wrong: fixes added new defects | Fix commits are in the next review's range |
| Went wrong: shared parts came late, screens were reworked | Shared base is wave 3, with its rows and guards |
| Went wrong: macOS first compiled at the very end; 5 more phases after the owner's Mac trial (P973 to P977) | macOS build at every review row, three owner trials |
| Went wrong: rows called finished with no phase check and open findings | A row is Done only with a stamp line and a Result |
| Went wrong: one change checked by clippy about 23 times | `docs/WORKING_AGREEMENT.md` "Checks" as it is now |
| Went wrong: 2.6 GB free at one point; timed tests red under load | Disk rules below; timed tests alone |

## Tests first

One set of scenarios, two backends. Flow tests stay Go programs and talk to the backend only as the app does. They are not
rewritten in Rust: that would be work with no gain.

- **Harness.** The test plays the app: starts the backend program, speaks the sidecar protocol, answers host calls
  (dialogs, clipboard, browser, windows) with today's fakes.
- **Own types.** Tests decode into Go types today owned by the core. Those types would go with it, so the harness gets
  its own test-only copy, made once from the wire definition.
- **Inside access.** 547 of 2,686 uses reach inside Go, in at least 278 tests. Each becomes an app call, a look at files,
  or a named test-only call. 198 uses of 33 harness options become one start-up options document both backends read.
  Test-only calls exist only in test builds; a packaging check refuses them in the app.
- **Pending list.** Tests the Rust backend cannot serve yet, by name. A listed test that passes fails the run. No skips.
- **Same values.** Recorded contract files (`apps/kira-space/tests/contract`) are never rewritten from the Rust side.
- **Data upgrade.** Real files written by v0.3.40 and every released v0.4 version, upgraded, compared row by row,
  interrupted at each step, upgraded again.

## Upgrade

This is a patch release, so an install may come from v0.3.40 or any v0.4 version.

- Rust carries every upgrade step of `kira.db` since v0.3.40 (15 today, all SQL files, reused as they are), of
  `review.db`, and every step done in Go code or on task and config files. P1005 lists them, P1000's included.
- Order at first start: lock, back up, upgrade `kira.db`, copy the block's rows to its new file, compare, remove them from
  `kira.db`, then start the Go program. An interruption at any point continues or starts again from the backup.
- The move of rows is written once, in Rust, after the cut. The Go core never gets a version of it.
- Going back to v0.4.9 means restoring the backup, as after any release that changes the database today.
- Runners left behind by older versions, local, in containers and on hosts, are stopped with a notice.
- The key in the macOS keychain was created by the Go program. The Go data program reads it and hands it to the app
  (`plans/P1016.md`, "Key fallback"); the first real read is checked in the first owner trial. The open item that
  prompts do not name Kira Space stays open.

## Boundary and its guard

Measured: 46 functions out of the block, 19 in, 42 packages.

1. **One door each way.** One Go package holds every call out, one every call in. Wave 3 fills them in process, then P1022
   puts them on the wire. After that Go starts no other route to Rust.
2. **Import check.** Extends `internal/layeringtest` (used by `apps/kira-space/internal/layering_test.go`) and the
   `depguard` rules in `.golangci.yml`. The block may import itself, the named helpers and the doors. After P1022 the
   check is stricter: any Go package outside block, helpers, doors and tests fails the build check.
3. **Call list.** A test holds the names in both doors. It may shrink; growth needs a spec change.
4. **Data.** One owner per file. A check over table names fails when the block names a `kira.db` table or Rust names a
   data file table outside the one-time move.
5. **Rust side.** Backend crates may not depend on GPUI or a screen crate; screens reach them only through the `Backend`
   trait. Extends `lint:crates`.
6. Each new seam gets its `primitives.md` row, and a `families.ts` entry where a pattern can show a hand-made copy.

## Two sessions

**Decisions (owner, 2027-01-01).** During the chapter neither session waits for the owner's answer: it decides itself.
Only a non-obvious decision is added, one line, to "For the owner at the end" below. The close reports that list. Dropped
features and blocks by the harness' permission check stay with the owner.

Each session has its own machine, one checkout for joins, worktrees `wt-1` to `wt-3` and the read-only reference. At most
3 agents run at once per session, planners and reviewers included. This raises the writer cap to 6 for both together.

| Area | Owner |
|---|---|
| Test harness, app wiring, Rust workspace files, backend base, storage, files, Docker, system services, git, code hosts, proofs, phone. Task board: records, files, worktrees, board | Session 1 |
| Go block, doors, all Go deletion, guards, data move, approvals, runner, hosts, terminals, agents, config sync, scripts, packaging, workflows. Task board: sessions, messages, reviews | Session 2 |

Shared files:

| File | Rule |
|---|---|
| `apps/kira-space-gpui/Cargo.toml`, `Cargo.lock` | Session 1. Crates and libraries of a wave are added at the join before it. Later needs by request. Lock conflicts: take the remote file, run `cargo.sh check`, never merge by hand |
| `appwire`, `appboot`, `cmd/kira-backend` | Session 1 in waves 1 and 2, session 2 from wave 3 |
| Service registration of the Rust backend | Both, one line per service |
| Generated wire types, recorded values, table names | Never merged by hand: take the remote file, generate again |
| `primitives.md`, `families.ts`, i18n catalogs, pending list, test ledger | Both, one line per edit |
| `SPEC.md` | Each session edits only its own rows. The runner of a review row edits the checkpoint table |
| `plans/requests-W<n>.md` | One section per session, append only. The durable channel; a message is only a nudge |

**Sync and push.** The only shared state is `origin/chapter/v0.4.10`. Stream branches stay local (the push hook refuses
them).

1. Join: `git fetch`, fast-forward the join checkout, rebase own streams onto it, combination check.
2. Push. If refused: `git fetch`, `git rebase origin/chapter/v0.4.10` (moves only own unpushed commits), run the checks
   whose inputs changed (stamps decide), push again.
3. Never force, never `--force-with-lease`, never amend or rebase a pushed commit, no merge commits.
4. A conflict outside the shared files means the ownership table is wrong: stop, write it in the requests file, fix the
   table first.
5. Each session joins and pushes once per wave; P1022 is pushed alone. The second one to push runs the wave gate on the
   result, writes the tip into the checkpoint table and names it to the other session.
6. A session with no work left in its wave writes plans for the next wave.

## Reviews

A review row follows every wave.

- Base is the tip in the checkpoint table of the previous review row, for the first one the chapter start commit. All
  commits since are in range, fixes included.
- Limit about 15,000 changed lines per reviewer. One reviewer per session area, reading the other session's work; a third
  when an area passes the limit. One of them also owns duplication across all.
- An area much larger than planned gets its review as soon as it lands, as its own part of the row.
- Moved test code and deleted Go count by what changed: the compare script and the test ledger are checked, not each line.
- Port reviews read Rust next to the reference: missing branches, order of effects, locks, cancel, error texts.
- Findings in `plans/review-W<n>-<area>.md`, committed before fixes start. Each session fixes its own files.
- The next wave starts from the tip with all important findings fixed. A phase that touches no file with an open finding
  may start from the pinned tip.
- No CI run is started by hand (owner, 2027-01-01). A review row rests on `check:phase`; CI runs on the chapter PR.

| Checkpoint | Base | Tip after fixes | Wave gate | Pending tests | CI run |
|---|---|---|---|---|---|
| P1007 | chapter start | `ce35830a4f` | `check:phase 132673ab58` green | 56 lines in `pending-rust.txt` | `53130874096` at `132673ab58`, green |
| P1014 | `5c64d52c44` | `9efefa931a` | `check:phase ba43530ad7` green | 40 lines in `pending-rust.txt` | `53111971206`, green |
| P1021 (pins the reference) | `9efefa931a` | `5442f94dc1` | `check:phase 210576d7da` green at `c92a299052` | 56 lines in `pending-rust.txt` | none started by hand |
| P1029 | | | | | |
| P1036 | | | | | |
| P1043 | | | | | |
| P1050 | | | | | |
| P1056 | | | | | |
| P1060 | | | | | |

## Phases

S1 and S2 are the sessions. Every row is sized for one writer, ports at 3,000 to 7,000 Go lines. Rules for every row:

- Plan has the reuse search of `CLAUDE.md` "Shared primitives": `primitives.md`, then `codegraph_explore` on each need and
  owner (old code: index of the reference worktree), then `families.ts`, hits named.
- Rust libraries must be fully open source; the plan names the licence. Existing Rust seams come first: `kira-backend`
  (`Backend` trait, relay, frames), `kira-wire`, `kira-core`.
- A port row is Done when its flow tests are off the pending list, its ledger rows are done, and the app serves the area
  from Rust. A test that also needs a later area stays pending with that phase named.
- A port row takes its app methods, its tables and its wire types with it. No row leaves code that is built but not used,
  except where the next wave's caller is named in the plan. Wave 3 exception: unused port code is allowed when the plan
  names its first later caller; P1021 checks that list.

**Wave 1: contracts**

| Phase | S | Scope | Needs | Status |
|---|---|---|---|---|
| P1001: Measure again, wire harness | S1 | First, alone: commit the measuring scripts, run them after v0.4.9, correct this file. Then the flow harness starts the backend program and speaks the protocol; own test types; typed calls, events, streams; kill and restart of the real process (closes the open item on a missing crash harness); compare script; empty backend run | v0.4.9 merged | Done. Result: `core:map` prints the chapter figures (1,014 flow tests, 520 methods, block 76,861; at the tip 280,758 Go lines, 167,047 replaced, the growth being this phase's tools and harness; 198 uses of 33 options). `wireapp` runs the built backend over the sidecar protocol with typed calls, checked events, git and engine streams, windows, host fakes, quit, restart, kill and revive; `wiretypes` and `wirestream` are its copies and clients; `flows:compare` and its empty run. Differs from the plan: `App.W` calls through the app, so it survives a restart; `genwire` writes `api.CheckEvent`; `fakeagent` keeps its `agentmcp` import (the copy sits under the app), left to P1014; a git stream key with no window keeps its backend connection until the backend ends; `check:phase` skips `testdata`. Green: `check:phase fa5d4cec90` (stamps go-test `d27fccbb5ba7`, gpui-desktop `3ce0570f0498`, dup `63ef1a170df4`), `journeyflow`, `gitflow`, `dbflow`, `wireapp` 20 times alone with no process left, `flows:compare` and its empty run on `wireapp`. Not verified: the backend ignores the options document until P1002; Docker cases and macOS not run; the wire recorder not run end to end; a window move followed by a quit within 300 ms loses the bounds (open item). |
| P1002: Test options and test-only calls | S1 | One options document for the 33 options (clocks, limits, fakes), read by the Go program; named test-only calls; packaging check that the app has neither | Options format in P1001's plan | Done. Result: `testopts` is the one options document (`KIRA_TEST_OPTIONS`) for all 33 options; only a `kiratest` build reads it (`testseam/testbackend`). Typed `Test` calls and `test.*` host calls, each seam row required to cross the wire. `wireapp` has each option in use by a test; the document echo test is gone. `kiratest,production` does not compile; `verify-packaging.sh` scans for the markers. Differs from the plan: a closed git window key opens again (`Reset`, not `Close`). `check:phase` now tests `testseam` with its tag. Green: `check:phase 10f79c3b78` at `5c03e8fe0e`, `wireapp` 20 times in a row with no process left, `flows:compare` and its empty run. Not verified: `package-app --stage` not run, so the scan saw sources and its self-test only; macOS and Docker cases not run (the boot probe is asserted only where an engine answers). |
| P1003: Rust backend base | S1 | Backend library with no window code: runtime apart from the window thread, service router behind the `Backend` trait (Rust in process, the block's services to Go), events, errors, logging, cancel, clean stop. A panic in a service fails that call and leaves the app running. Headless program for tests. Pending list. Crate rules | | Done. Result: `kira-service` (runtime, router, context, events, cancel, stop, panic guard), `kira-assembly`, `kira-headless`, and `serve` in `kira-backend`; `genwire` emits the method list and error codes; crate rules cover the new layers; `flows:compare pending` runs `wireapp` on Rust, all window tests listed for P1027. Nothing in the app uses the base until P1016. Differs from the plan: a `Test` call answers `E_UNKNOWN_METHOD`, not `E_NOT_PORTED` (`Test` methods are not in the method list); the Rust options reader checks version, unknown fields, names and times, fewer rules than Go `testdoc`; the Rust test home moved to `kira-backend/src/testkit.rs`, since only that crate may name the Go program. Green: `check:phase 10f79c3b78` at `5c03e8fe0e`, `flows:compare pending` on `wireapp`. Not verified: macOS not run. |
| P1004: The two doors | S2 | Both door packages with full lists, message shapes for the wire, helper list, import check, call list and data check in report-only mode | P1001's numbers | Done. Result: doors in `internal/door` (31 rows out, 17 in, 14 channels) with Rust types in `kira-wire`; `door.Secret` stays hidden from logs in every message type holding one. Import check, call list and data check run as Go tests; `depguard` keeps the doors leaves. Known list: 41 lines (12 package, 28 file, `history.go -> tabs`), P1015 empties it. Helper list: 44 packages, 15,618 lines (not about 12,000). `core:map` lists 14 block files using core declarations of their folder, block now 76,784 lines. |
| P1005: Old data files, upgrade list, test ledger | S2 | Files written by the released v0.3.40 and v0.4.x programs, rows in every table; upgrade, interruption and compare harness; list of every upgrade step in the Go code; ledger of about 1,400 unit tests with target phase; a count check the owner can run on a copy of their own data | | Done. Result: ten homes (v0.3.40 to v0.4.9, about 52 KB each) with `upgradeflow`, green on Go; they come from the tags' Go packages run on Linux, not from a released macOS program. `bun run homes:make` remakes them (peak about 2.1 GB, first tag about 2 min, each further one 25 to 90 s). Owner count check: `bun run home:check <copy>`, upgrade only, no app start. Upgrade steps listed in the plan and `flowharness/oldhome/steps.go`. Ledger: 1,411 rows (port 1375, keep 27, drop 8, covered 1), `bun run tests:ledger` in `lint:rules`. Four of the `keep` rows are the door tests of P1004. The ledger allows `keep` only for `areas.Stays` (helpers, doors, `cmd/genwire`). `upgradeflow` is listed under P1005 in `core:map`'s flow phases. Seeded breaks of the plan are not recorded. Green: `check:phase 10f79c3b78` at `ccac8e49aa`, `flows:compare` against `59bf798946`. |
| P1006: Trials | S2 | Each with go or no-go: runner stream multiplexing (`smux` version 2) in Rust; static Linux builds of the runner for both processors; SQLite library on the old files; Docker library; shells and process groups on macOS; reading today's keychain key from the app; Touch ID from Rust | | Done. Result: go on all of T1 to T5, no fallback taken: own `smux` version 2 module (moved to `kira-runner-proto` by P1017); static musl probe through `cargo-zigbuild` with `mimalloc`, linked on `macos-26` and run on arm64 (a real runner's size is not measured); `rusqlite` on Go's files; `bollard` over an own transport (fails a whole list on an unknown enum value: P1026 decodes those itself); `pty-process` and `rustix`. Three CI runs of job `trials`, the third on `eba3e73fe1`. The owner dropped the Mac session: no trial code or CI job is left (history: `f80264517c`). T6 and T7 take their fallbacks (storage key read by the Go data program, P1016 'Key fallback'); the real item read, the Touch ID sheet and the owner's login shell are not checked. Open: (1) arm64 runner: `zsh` stops at a `compinit: insecure directories` prompt when it has a terminal; P1019 and P1040 start the environment probe in a new session with none, not yet run there. (2) `busy_timeout` 5 s took up to 7.3 s by the clock in Rust on macOS, and a write held 7 s still got through once: no wall-clock bound. (3) process start time from `sysinfo` has one second resolution; P1019 reads it from the system. |
| P1007: Review 1 | both | Contracts and guards, before anything is built on them. Then harness, options, router and door lists are frozen: a change needs a request | P1001 to P1006 | Done. Result: `plans/review-W1-s1.md`, `plans/review-W1-s2a.md`, `plans/review-W1-s2b.md`. All fixed; the storage key fallback has a design (`plans/P1016.md` "Key fallback") |

**Wave 2: every flow test over the wire** (1,014 tests; Go stays the backend, no product change)

| Phase | S | Scope | Needs | Status |
|---|---|---|---|---|
| P1008: Task board tests, first half | S1 | `adeflow`, 145 tests | P1007 | Done. Result: all 145 tests run over the wire; `core:map` shows 0 inside uses in `adeflow` (290 tests with P1009). `flows:compare` has no finding; the empty backend run passes no name. Seeded breaks, each turned its test red: review request read as Approve, artifact title emptied, audit status replaced, "ready at <path>" cut to "ready", unmerged count zeroed, "Issue #" renamed. Not caught by the targeted tests: audit `StepName` and `Summary`, the prepare result's `Next`, change-request `Ref`, reply counting in `reviewforward.go`. Weaker check: `TestReviewWindowAgentTransfer` starts a new agent terminal in the review window in place of `Reown`, so it no longer moves the existing session. Differs from the plan: `dialSession` uses its own MCP client with a 30 s limit; the database tools token is read from the test home's file. Join: old in-process `flowharness` deleted with its 3 self tests and the in-process event type check (`wireapp` checks events); `passivegone`'s running-session case now keeps its agent alive (it passed by timing); a new `repoflow` test calls `CodeWorkspaceService.Shutdown`; terminal output and wire error readers moved to `wireapp`; `deadcode` got a `kiratest` pass; a failed typed call with no error result now fails its test, not the whole package run. Green: `check:phase 23a183883b`, all flow and `flowharness` packages. Open: `go test ./internal/conventiontest/` fails with 71 findings, the same number at d177d8fa50; not fixed here. Not verified: macOS, CI shard times (`adeflow` takes 350 s unsharded). |
| P1009: Task board tests, second half | S1 | `adeflow`, 145 tests; file split fixed in both plans | P1007 | Done. Result: all 145 tests run over the wire, `spaceops` through the new `Test.StartOperation`; `Test.ExecuteWithoutOpID` added. Rows no call can make are no longer inserted: tests start and spawn real sessions. Seeded breaks, each red: reserved name `user` removed, stop gate silenced, mail not delivered, no session marked for restore, quit "stop" ignored, older usage reading wins, host stop skips the backend, outside save not attributed, files window kept. Weaker check: `grantArgs` sets `SpawnAgents` on every grant, step grants included, so the role limit on `agent.spawn` is not exercised by them. `compare-exempt.txt` lines: removed `InsertTUI` checks, `FirstWindows`, both quit-ends-pending tests, RAM probe (reads the backend process from outside, no heap figure or profile; `docs/PERF.md` updated). `restarted` asserts stored window rows and Live state, not `Boot.FirstWindows`. The timeline contract drops spawn and Kira-actor events before comparing. Commits follow shared fixtures, not the plan's groups. Green: as P1008. Not verified: `TestDetailsWatch` on macOS. |
| P1010: Agent, terminal, phone and window tests | S1 | `termflow`, `mobileflow`, `agentflow`, `claudeflow`, `harnessflow`, `usageflow`, `journeyflow`, `notifyflow`, `promptflow`, `llmpromptsflow`, `appflow`, `captureflow`, `windowflow`: 216 tests. Also the 9 files of `apps/kira-space/tests/claude` that use the old harness | P1007 | Done. Result: 216 tests of the 13 packages run over the wire, 0 inside uses; the claude module uses the built backend; `tests/contract` unchanged. `flows:compare` and the empty run have no finding. Seeded breaks: runner's held pipe sessions dropped (2 `termflow` tests red), reveal note sent to a wrong window (4 `notifyflow` tests red, `windowflow` stayed green). Weaker checks: `TestAdeMailboxDelivery` asserts `message.send` status `done`, not one delivered and none queued; `appflow.TestQuitFlushHandshake` asserts exit code 0, not in-process handle counts. Inside access left: the claude module inserts a session row with no process through `repos.AdeSessionsRepo` (`stopgate_test.go`), as no call makes one; named exception until P1022 deletes the Go repos. Open: a refused global shortcut shows raw JSON (`known-open-items.md`). Green: as P1008; claude module compiles, vets and lints; `kira-headless` checks and tests. Not run: any real `claude` test, Docker cases (no engine here), macOS. |
| P1011: Agent database server tests | S2 | `dbmcpflow`, 163 tests | P1007 | Done. Result: `dbmcpflow`, 163 tests over the wire; new `internal/dbmcp/contract_tables_test.go`. Changed checks as `plans/P1011.md` lists; also `TestOpIDs` checks the minted id on a disconnect row (`Test.ExecuteWithoutOpID` can restore the Execute case). One `compare-exempt.txt` line. CI split into `containers/dbmcpflow1` and `dbmcpflow2`; `test-matrix` timeout 30 min, not yet measured on CI. Green: `check:phase 23a183883b` at `e0db37ca14` (session 1's run, which includes this join). |
| P1012: Studio and API tests | S2 | `dbflow`, `apiflow`, `httpflow`, `grpcflow`, `envflow`: 141 tests | P1007 | Done. Result: `dbflow` 77, `apiflow` 28, `httpflow` 19, `grpcflow` 15, `envflow` 2, over the wire, Docker tests included. Changed checks as `plans/P1012.md` lists. Green: `check:phase 23a183883b` at `e0db37ca14` (session 1's run, which includes this join). |
| P1013: Git, review, Docker and proof tests | S2 | `gitflow`, `repoflow`, `githostflow`, `reviewflow`, `proofflow`, `configflow`, `configsyncflow`, `dockerflow`, `coverage`: 204 tests. Also the 5 test files of `internal/hosts/dockerhost` that use the old harness | P1007 | Done. Result: 204 tests in nine flow packages plus the `dockerhost` files over the wire; contract files unchanged. Weakened checks as `plans/P1013.md` lists. `compare-exempt.txt` 3 lines, `empty-exempt.txt` 2 lines. Found: a proof image over about 48 MiB cannot be saved (`known-open-items.md`). Green: `check:phase 23a183883b` at `e0db37ca14` (session 1's run, which includes this join). |
| P1014: Review 2 | both | All flow tests green over the wire, complete suite included. No lost test or assertion. Old inside access deleted. Reviewers read samples and every weakened check, and seed breaks in Go code to see tests fail | P1008 to P1013 | Done. Result: `plans/review-W2-s1.md` 2 important, 8 minor; `plans/review-W2-s2.md` 7 minor. All fixed. Approved guard change: `flowharness/wiretypes` exempt from the error code literal rule only. `pr.yml` run `53111971206` green, macOS build included, after the phone app build moved ahead of lint |

**Wave 3: boundary and shared base** (the only wave with the same code in both languages)

| Phase | S | Scope | Needs | Status |
|---|---|---|---|---|
| P1015: Route everything through the doors | S2 | Every call across goes through the doors, by one-line adapters in process. Guard strict, report mode deleted | P1014 | Done. Result: every call across the Go block goes through a door, by one-line adapters in process; `Old`, `Block.Deps()` and the block fields of `appcore.Deps` removed; the guard is strict with no known list, plus a `depguard` rule `block-no-core`. Five seeded breaks each turn a flow test red (two needed a new assertion). Defaults written on both sides (approval and MCP call timeouts, expensive-query default, `dbAudit` channel and payload, session server name) have no shared home: only the channel list is pinned by a test. `check:phase` green |
| P1016: Go data program | S2 | Program that starts only the block: own small wiring, own data file and schema, doors over the wire, encryption key received at start. Part B adds door call `DoorKey.Read`, answered before Start: the program reads the keychain for the Rust app (`plans/P1016.md`, "Key fallback"). The block's own tests pass on it with a stand-in for Rust | P1014, door messages; own files, not P1015's; its real-block part needs P1015 | Done. Result: `apps/kira-space/cmd/kira-block` runs only the block on its own small wiring, own data file and schema, with the doors over the wire and the storage key received at start; `DoorKey.Read` is answered before Start (Part B), and CI job `go split (Linux)` covers it. The block's tests pass on it with a stand-in for Rust. Review findings closed (`plans/review-W3-p1016.md`). No real keychain item has been read yet |
| P1017: Runner protocol and journal in Rust | S2 | `proto`, `journal`, `transport`, packing: about 3,000 lines | P1014 | Done. Result: `kira-runner-proto` (framing, own `smux` version 2 session, handshake) and `kira-runner-journal`, in layer `runner`; background work returns as driver futures the caller spawns. The cross-review's four findings (`plans/review-W3-s2.md`) are fixed: a session now closes its process link in order. `check:phase` green |
| P1018: Storage in Rust | S1 | Open, lock, backup, all upgrade steps, schema check, settings, operation log, windows and tabs, encryption and key: about 8,000 lines, a quarter of it generated table names. P1005 files upgrade | P1014 | Done. Result: `kira-svc-store`, `-settings`, `-tabs`, `-oplog` and `-secrets`. Rust locks the home, backs up, upgrades `kira.db` and `review.db`, and answers settings, layout, tabs `List`, `Save`, `Inbound` and the operation log in `kira-headless`; `upgrade --home` with stop points; cipher, key states and door seam ready for P1022. Command upgrade tests pass on every old home, kills and full disk included. Differs from the plan: no direct keychain reader, the key source is P1022's (`plans/requests-W3.md`, 20); the settings write guard skips the backend service crates (owner approved, 21). Left: golden schema moves with P1022; app-boot upgrade flows pending at P1027, P1037 and P1053. Green: `check:phase 9efefa931a` at `fc8c01c994`. `flows:compare pending` no findings on `upgradeflow` and `wireapp`. Review 3 (`plans/review-W3-s1.md`) findings fixed, finding 9 moved to P1022; `check:phase 9efefa931a` green at `e65f849096`. Not verified: macOS not run. |
| P1019: Processes and small helpers in Rust | S1 | Starting programs, process groups, login shell, tool lookup, logging, local sockets, tokens, ids, errors, frames, texts: about 3,500 lines | P1014 | Done. Result: leaf crates `kira-base`, `kira-process`, `kira-messages` and `kira-log` in layer `base`; app and backend crates use them, no second copy. Differs from the plan: `process-wrap` starts the session, so no crate needs `unsafe` and `UNSAFE_ALLOWED` stays empty. The phase check now runs the tag-only `doorpeer` tests with their tag. Green: `check:phase 9efefa931a` at `fc8c01c994`. Relay tests (`kira-backend` with `fake`, `kira-headless`) green. Review 3 findings (`plans/review-W3-s1.md`) fixed (`e65f849096`). Not verified: macOS not run. |
| P1020: Files and config files in Rust | S1 | `fileservice`, `configfs`, `fswatch`, `filelock`, embedded files, file types: about 4,600 lines | P1014 | Done. Result: `kira-files` and `kira-config`, with guards and recorded answers equal to Go's. Go packages stay for the block. Differs from the plan: none in behaviour beyond the planned edit-in-place; no Rust guard for a hand-rolled `tokio` debounce (`primitives.md` says why). Left: `SecretSource` P1035, `embedded.Service` P1054; parts without a caller are listed in `plans/P1020.md` for P1021. Green: `check:phase 9efefa931a` at `fc8c01c994`. Review 3 findings (`plans/review-W3-s1.md`) fixed (`e65f849096`). Not verified: macOS-only tests not run. |
| P1021: Review 3 | both | Doors and upgrade steps deepest. Test ledger complete. Then pin the reference on both machines: all flow tests green on it | P1015 to P1020 | Done. Result: wave 3 and early wave 4 reviewed (`plans/review-W3-p1015.md`, `review-W3-p1016.md`, `review-W3-s1.md`, `review-W3-s2.md`, `review-early-w4.md`) and fixed. Unused wave 3 port code has a named first caller in the plans of P1018 to P1020. An HTTP response over 64 MiB now reaches the app. Pinned `5442f94dc1` in `scripts/reference-commit`. Against it, with `KIRA_FLOW_COMPLETE=1`, every flow and `flowharness` package is green; the Docker packages also ran with `KIRA_FLOW_DOCKER=require`. Not run on macOS; the other machine makes its own reference worktree from the pin file. Green: `check:phase 210576d7da` at `c92a299052` |

**Wave 4: the cut, then the ground** (P1022 lands first and alone; the others rebase on it)

| Phase | S | Scope | Needs | Status |
|---|---|---|---|---|
| P1022: Delete the Go core | S2 | App starts the Rust backend and the Go data program. Storage key on macOS: `DoorKey.Read` of the data program before its Start. All Go outside block, helpers, doors and tests deleted, adapters too. Wire types of deleted services become plain Rust source; the generator serves only the block. Test data files moved. Import check to its final form. Pending list: what fails now, by target phase | P1021 | Done. Result: Go core deleted (1,367 files, 285,501 lines), then 1,336 more lines of helpers only it called; the app runs the Rust backend and starts `kira-data`. 1,070 flow tests pending by phase in `internal/flows/pending-rust.txt` (449 P1027, 313 P1053). Held: real-window specs, package smoke window and Quit (P1027); runner packaging (P1033); real `claude` tests (P1035, P1041). Review findings closed. `check:phase` green; macOS and CI not run |
| P1023: Move the block's data | S2 | 15 tables and `ade_db_audit` to the data file, as in "Upgrade". Three shared tables split by row (`secret_values`, `config_last_valid`, `runner_grants`). Three links across become "removed" messages plus a clean-up at start. All P1005 tests green | P1022 | Open |
| P1024: Prompt texts, approvals, notices | S2 | Registry of agent texts, approvals, prompts, notifications: about 3,500 lines. The block's side of approvals over the doors | P1022 | Open |
| P1025: Runner client and runner test suite | S2 | `client` (1,800 lines) and the suite (`runnertest`, 3,600 lines) in Rust, chaos and long-run tests included. Passes against the reference's Go runner program | P1021 | Done. Result: `kira-runner-client` and `kira-runner-testkit` in Rust; 45 Go suite tests ported, 121 tests pass against the Go runner, five seeded breaks each red. Review findings closed (`plans/review-p1025.md`). An abandoned upload's `.d` file is kept, as in Go (known open item) |
| P1026: Docker | S1 | `internal/docker`, 4,900 lines, 30 app methods, streams, restore | P1021 | Open |
| P1027: System services | S1 | Updater, version rules and the two release tools (their Go deleted), keep-awake, CPU and memory figures, Touch ID, clipboard images, start failures, windows, quit, shortcuts: about 4,600 lines | P1021 | Open |
| P1028: Git client | S1 | Running git, parsers, object and log sessions, credentials, askpass, commit graph: about 5,500 lines | P1021 | Open |
| P1029: Review 4 | both | Data move deepest. Leftover Go check. `dbflow`, `apiflow`, `httpflow`, `grpcflow`, `envflow`, `dockerflow` off the pending list. **Owner Mac trial 1:** upgrade a copy of real data, Studio, API client, keychain, Docker | P1022 to P1028 | Open |

**Wave 5: engines**

| Phase | S | Scope | Needs | Status |
|---|---|---|---|---|
| P1030: Git sessions | S1 | Locks, queues, operations, checks before an operation, fetch and push, stash, worktrees, auto fetch: about 6,500 lines. One writer, moved whole | P1029 | Open |
| P1031: Code hosts | S1 | GitHub and Azure, change requests: the change request index and sync (from P1030), about 6,100 lines | P1029 | Open |
| P1032: File workspace | S1 | Code workspace, open files, file handlers, search, external editors: about 3,800 lines | P1029 | Open |
| P1033: Runner program | S2 | `daemon`, stop command, git helper, `cmd/kira-runner`: about 4,700 lines. Whole suite of P1025 green. Older runners stopped with a notice | P1029 | Open |
| P1034: Hosts and agent placement | S2 | `hosts`, `agentrunner`: about 5,500 lines | P1029 | Open |
| P1035: Agent providers and settings | S2 | Claude and OpenCode providers, install of agent servers, `agentcfg`: about 6,600 lines | P1029 | Open |
| P1036: Review 5 | both | Git locking and queues, process handling, kill and restart paths first | P1030 to P1035 | Open |

**Wave 6: git, terminals, agent tools**

| Phase | S | Scope | Needs | Status |
|---|---|---|---|---|
| P1037: Git review | S1 | `gitreview`, `review.db`, comments, working review, incremental and change request review: about 6,600 lines | P1036 | Open |
| P1038: Git for the app | S1 | `gitrpc`, streams, graph, search, saved state, git windows: about 5,300 lines | P1036 | Open |
| P1039: Task board 1: records | S1 | Tasks, branches, details, timeline and their tables: about 6,500 lines. Its plan also fixes the module cut of the whole task board: every file of `ade` with its phase and the interfaces between them | P1036 | Open |
| P1040: Terminals | S2 | PTY, output drain, replay, moving a terminal between windows: about 2,100 lines | P1036 | Open |
| P1041: Agent hooks, sandbox, servers | S2 | Hooks, `agentsandbox`, `agentctx`, `agentmcp`, tokens: about 5,800 lines | P1036 | Open |
| P1042: Config sync, script definitions | S2 | `configsync`, `scripts`: about 6,500 lines | P1036 | Open |
| P1043: Review 6 | both | Three reviewers: git; task records with the module cut; session 2's area. **Owner Mac trial 2:** git, files, terminals, hosts | P1037 to P1042 | Open |

**Wave 7: tasks run**

| Phase | S | Scope | Needs | Status |
|---|---|---|---|---|
| P1044: Task board 2: task files | S1 | `taskfiles`, `state.yaml`, repo settings, watching, saves, their upgrade steps: about 6,500 lines. File-backed task details (`details*.go`, from P1039) | P1043 | Open |
| P1045: Task board 3: worktrees | S1 | Worktrees, setup, archive, rebase, integration, git facts: about 6,000 lines. `gitprepare` (from P1030; needs `termtext` of P1040) | P1043 | Open |
| P1046: Proofs | S1 | Proof pages, screenshots, cache: about 3,000 lines | P1043 | Open |
| P1047: Task board 4: agent sessions | S2 | Tracker, launch, restart, restore, supervision, sandboxed terminals: about 6,500 lines | P1043 | Open |
| P1048: Script runs | S2 | Runs, schedules, outcome, their agent calls: about 4,900 lines | P1043 | Open |
| P1049: Agent config import, usage | S2 | `agentport`, `agentusage`: about 3,500 lines | P1043 | Open |
| P1050: Review 7 | both | Lost saves, double starts, races between sessions, saves and git work first. `dbmcpflow` off the pending list: every door call is served | P1044 to P1049 | Open |

**Wave 8: board, reviews, phone**

| Phase | S | Scope | Needs | Status |
|---|---|---|---|---|
| P1051: Task board 5: messages and orchestrator | S2 | Mailbox, receipts, wake-ups, orchestrator, stop rules, automation, agent tools: about 4,500 lines | P1050 | Open |
| P1052: Task board 6: reviews and links | S2 | Review threads, forwarding, pull request watch, artifacts, links: about 5,500 lines | P1050 | Open |
| P1053: Task board 7: the board | S1 | Board assembly, facts, cache, events, remaining app methods: about 6,600 lines | P1050 | Open |
| P1054: Phone server | S1 | Pairing, network, web server, phone terminals: about 4,900 lines. Task routes last, after P1051 to P1053 fix their interfaces | P1050 | Open |
| P1055: Packaging | S2 | App bundle with one Rust app, the Go data program and three Rust runners; host images; CI and release workflows; size and licence checks | P1050 | Open |
| P1056: Review 8 | both | Task board as a whole against the reference. Pending list is empty | P1051 to P1055 | Open |

**Wave 9: prove and ship**

| Phase | S | Scope | Needs | Status |
|---|---|---|---|---|
| P1057: Prove behaviour | S1 | All flow tests on reference and Rust, empty pending list; kill at any point, disk full, low memory, long runs; speed and memory against the start commit (`docs/PERF.md`); real `claude` rows of `DEV_ENVIRONMENT.md` | P1056 | Open |
| P1058: Prove upgrade and install | S2 | v0.4.9 on macOS updates itself to a release build of this branch, with real old data, old runners alive and an interrupted upgrade; v0.3.40 as well | P1056 | Open |
| P1059: Docs and leftovers | S2 | Architecture docs, primitives, guards, known open items; "not ported" answer, test ledger and unused Go dependencies deleted | P1056 | Open |
| P1060: Review 9, whole chapter | both | Changes since P1056, plus one reading of the whole for duplication and for seams between sessions. Fixes | P1057 to P1059 | Open |
| P1061: Fixes from the owner's Mac trial | both | **Owner Mac trial 3:** daily use on the release build. Fixes, each with a test; one reviewer reads them. Split into parts if needed | P1060, owner | Open |
| P1062: Chapter close | S1 | `CLAUDE.md` "Closing a chapter". Reference worktrees removed | P1061 | Open |

## Finished when

- Go holds only the block, its listed helpers, the doors, the data program and tests. The import check proves it.
- Every flow test passes over the wire on Rust. Count not below P1001's. Pending list empty, ledger rows all done.
- Both call lists equal the agreed set. No bridge, adapter, or unused Rust code left (dead code checks green).
- Every old file upgrades with equal rows, also after an interruption. The owner's own copy passed the count check.
- v0.4.9 updates itself to the release build on a Mac.
- A panic in a Rust service leaves the windows open. A killed Go program restarts.
- Speed and memory are not worse than at the start commit.
- `check:phase` and one `pr.yml` run green on the final tip, macOS included. No important finding open.

## Disk and builds

Measured on one machine, 2026-12-31: 12 GB free, Rust build folder 12 GB, Go build cache 12 GB, each prepared worktree
1.3 GB, 4 processors, 15 GB memory. Plan for about 14 GB free per machine.

- One Rust build folder per machine, through `scripts/cargo.sh`. No second one for a worktree, a trial or a test.
- Reference: one worktree without `node_modules`, one built program. The Go build cache is cleared once after P1022.
- Writers run `check` on their own crate and their own tests only. One runner builds and runs the batch after the join.
- A wave starts with at least 12 GB free, a build with at least 6 GB. Below that, clean in this order: temp folders and
  test results, the Rust build folder, the Go build cache. Only between builds, never tracked files or unlanded work.
- Release and other-processor builds happen in CI. Locally only in P1006 and P1055, in the shared folder, removed after.
- Never compile while tests run. Timed tests run alone. One heavy batch per machine, through `scripts/build-gate.sh`.
- Backend crates keep today's dev settings (no debug info, no incremental files). No remote cache.

## For the owner at the end

- You told Session 1 (2027-01-02) that check-rule changes this chapter needs are approved. Each one used is listed here.
- `gpui-file-dialog` and `gpui-repo-removal` will skip `kira-svc-workspace`'s `dialogs.rs` and `service.rs` when those
  six methods are registered.
- Rust Docker: `rustls-pki-types` reads the client key from its path (no Docker library in Rust); Kira code never holds
  the bytes. Exception to "only the CLI's own library reads key material".
- A response body up to `api.maxResponseMb` reaches the app: only the result of `HttpService.Send` may pass 64 MiB (up
  to 6 times 2048 MiB plus 64 MiB, on both ends). The response view shows the first 8 MiB of a body; the rest cannot
  be read in the app.
- A failed start shows the app's own window, not a system alert.
- An agent's redirect into a file is refused until the task board has bound git at start.
- Check rules: `gpui-settings-write` skips the backend service crates (owner approved); `watchPromptTexts` renamed
  `followPromptTexts` so `file-watch` does not count it.
- Touch ID: only "no passcode", "no biometry" and "not enrolled" fall back to the in-app confirm; any other system error
  refuses. Check the logged code at the first Mac trial (an ad hoc signed build may report another).
- `llm-prompts.json` and the prompt-size snapshot are written as compact JSON, not indented; Go reads both.
- Data move: a filled `data.db` found before the move is set aside in `backups/data-<time>/`, not refused, so a hand
  restore of v0.4.9 still starts; block data changed in v0.4.10 then exists only in that folder.
- Data move: the history of an unsaved request goes when its tab closes, not at the next launch.
- Shipping settings into a container refuses links that lead out of its folders and never copies Kira's database or key
  files. Go allowed both.
- Config sync: a pull keeps hand formatting of `settings.yaml`; a local settings file with YAML aliases is shown as a
  problem, not merged; a sync journal with an unknown module or an outside path is refused.
- Check rules: the CLI-credential guard (N34) now allows one exact line, the agent hook script's header with Kira's own
  hook token. Every other token variable, scheme and header still fails.
- Script schedules: a cron pattern with a bad later item is always refused; Go accepted some of them depending on the time
  it started.
- Config sync files: YAML anchors, merge keys and number or date keys in a synced entry are refused; Go accepted them.
  The unit is blocked and keeps its base.
- Script sharing check: `export PASSWORD=value` passes, in Go and in Rust. Only token shapes and addresses with a
  password are caught. Tightening it is not part of this chapter.
- Imported native agent config: new files get two-space indent, not Go's tabs with aligned values; an older tab file gets
  new entries on one line. Import keeps the layout of `settings.yaml`; Go rewrote the file.
- Script run log: when the log store falls over 5,000 lines behind, the oldest waiting lines are neither stored nor shown.
- Script run with a missing fixed folder and a task worktree: a failed environment binding still blocks the run; Go
  dropped the blocker and ran without the environment.
- Adopted script runs: when the run's mask cannot be read, the agent's summary and reason text are not stored (Go stored
  them unmasked). Adoption reclaims the worktree claim of a script with `use_ade_dir`; Go's condition never matched.
- Check rules: the wire types moved from `kira-wire/src/generated/` to `core/` are exempt from the duplication
  check (E5, the whole folder), as they were while generated. Hand edits there are not checked for copies.
- A `data.db` found before the data move with other rows goes to `backups/data-<time>/`, not refused, not deleted.
- After going back to v0.4.9 by hand and upgrading again, block data changed in v0.4.10 is in that folder only.
- History of an unsaved request now goes when its tab closes, not at the next launch.
- `TestStopDuringQuery` of the data program now waits its 8 s stop bound, not 5 s: a slow kernel close can take longer.

## Risks

| Risk | Answer |
|---|---|
| Branch has no whole app from P1022 to P1056, so gaps between areas show late | Each area runs in the app the day it lands; flow tests name what is missing; three owner trials |
| Largest release so far, all at once | 9 reviews of limited size, reference to compare with, real old data, P1057 and P1058 |
| Subtle task board differences | 290 `adeflow` tests, recorded values from Go, 7 phases with one agreed module cut |
| Data move damages user data | Backup first, compare before removal, interruption tests, deepest review, trial 1 in wave 4 |
| Test conversion weakens a check | Compare script, seeded breaks, own review before anything is ported |
| Unit test lost with the deleted Go code | Ledger row per test, checked by script; old tests runnable in the reference |
| One process: a memory fault, stack overflow or full memory closes the windows too | Panics caught per call; unsafe code only in named crates; the runner stays its own program |
| No good Rust match for the runner's multiplexing | P1006. Fallback: a new protocol version, as old runners need not survive |
| The two sessions block each other | Ownership table, one push per wave, requests file, contracts frozen after P1007 |
| Urgent bug in the released app during the freeze | Fixed on `main` with a flow test, then in Rust here. The reference stays as pinned |
| v0.4.9 changes the core numbers | P1001 measures first; later plans use only its numbers |

## Owner decision

| Question | Recommendation |
|---|---|
| Delete the Go core before porting (P1022), and accept that the branch has no whole app until wave 8? | Yes. It is the only order without parallel code and without a bridge. The other choice is one switch after wave 8: the branch keeps a working Go app, and both versions, for six waves. The phases stay the same; only P1022 moves |

Owner actions: the count check of P1005 on a copy of your own data, and the three Mac trials.
