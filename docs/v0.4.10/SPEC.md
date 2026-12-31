# v0.4.10: Rust backend, part 1

Branch `chapter/v0.4.10`, first phase `P1001` (v0.4.9 ends at `P1000`). Basis: `plans/analysis.md`. Where this file
differs, this file wins.

Owner, 2026-12-31: "The least useless work. This will be the next chapter. 2 sessions, 3 agents each, paralelise as much
as possible. Check the ui migration. The tests first, add incremental review rounds regulalry to ensure resonablybsozed
parts are validated". Later the same day: "Why 3 releases if theres just one split?"

Decided before: Studio, the API client, the agent database and command server and kept variables stay one Go block and
are ported later. Everything else moves to Rust, inside the app's own process. Running agents need not survive the
upgrade. Hard reliability matters. Least useless work means: no throwaway bridge, no temporary code.

## Start condition

v0.4.9 is not finished. P994 to P1000 change task files, messaging, review threads and `state.yaml`, all in the core.

- No phase starts before v0.4.9 is merged. This branch is then rebased onto `main` once, before its first push.
- All core numbers here are from `8809be9de0` and `df1d9efa10`. P1001 measures them again and corrects this file. The
  measuring scripts are in a session scratch folder, not in git: keep them until P1001 commits them as a repo tool.

## Two releases, not three

There is one split (Go block, everything else), so there are two releases.

| Release | Version | User gets | Go lines ported |
|---|---|---|---|
| Part 1: tests, boundary, system layer | v0.4.10, this chapter | Docker, updater and agent runner in Rust; Studio and API data in its own file | about 27,000 |
| Part 2: the connected core | v0.5.0 (decision 2) | Everything but the Go block in Rust | about 126,000 |

What each arrangement throws away (functions between Rust and Go that exist only until the next release; lines not
measured):

| Arrangement | Thrown away | Note |
|---|---|---|
| **Chosen: two releases, only bridge-free pieces go live in part 1** | about 5 functions | Docker's 3 saved-row calls and 2 restore calls |
| Two releases, whole system layer live in part 1 | about 95 | 111 to the core, less about 15 window and event calls Rust owns already |
| Three: tests and boundary, then system layer, then core | 0 more | Release 1 shows the user nothing, the core switch stays as big. Costs a third close, review round and release |
| Three, core cut after git and files | 282 | The best cut there is; still shipped once and deleted |
| One release | 0 | Data split and runner reach users the same day as the core. Too much at once |

No third release was found that delivers something or lowers risk without throwaway. The one real gain, the data file
split proving itself with users before the core moves, is already in part 1.

**The split is unbalanced, on purpose.** Part 2 ports over four times as much. For scale: v0.4.6 replaced about 186,000 lines of
web code in one release, 28 phases, 6 writers, 6 days. So part 2 is not too big to build. It is too big to check at the end.
So it is checked per area: each area must pass its own flow tests in Rust, and a review, before the next starts.
Balancing lever, if a session runs dry in part 1: pull code hosts (4,200 lines) and the git command client forward. They
are not linked into the app, so release 1 does not wait for them.

### Live, built and later

| State after part 1 | Pieces |
|---|---|
| Live in Rust, Go copy deleted | Docker (4,800 lines), updater (1,500), runner program (about 7,300: it already talks to the app through its own protocol) |
| Live if its plan finds no bridge, else built | Keep-awake (700), Touch ID (400; the Go block asks Rust for it for good) |
| Built and proven, not linked into the app | Storage base, runner client and agent placement, hosts, terminals, windows and quit, CPU and memory figures |
| Part 2 | Everything else outside the Go block |

"Built" code is used as is in part 2: nothing is thrown away. Until then its Go twin runs the app. A fix to that Go code
must come with a flow test, which then fails on the Rust side until it is fixed there too.

## What v0.4.6 taught

Sources: `docs/HISTORY.md` (v0.4.6), its plans at `5120f6566:docs/v0.4.6/`.

| Then | Here |
|---|---|
| Worked: all 429 UI spec files moved to one surface first, old app as the reference (P959) | Wave 2: all flow tests move first, Go as the reference |
| Worked: pending list, 2,347 of 2,392 at first, 0 at the end (P959, P966) | Same list for the Rust backend. It only shrinks |
| Worked: compare script proved no test or assertion was lost; blank app run showed tests that pass with nothing built | Both reused in P1001 |
| Worked: shared crates reviewed, then frozen before the screens (P960) | Wave 1 holds the contracts. P1007 reviews them before wave 2 |
| Worked: rolling review in packets of about 6,000 lines, 3 seeded breaks each | A review row after each wave, same packet size |
| Worked: one shared build folder, writers only `check`, one runner builds | Same rules, per machine |
| Review found a data loss bug (stale text saved over a newer file) that every test passed | Reviews are never dropped because tests are green |
| Went wrong: fixes added new defects | Fix commits are in the next review's range |
| Went wrong: shared parts came late, screens were reworked (P965 Part 2) | Shared Rust seams land in wave 1, with their rows and guards |
| Went wrong: macOS code first compiled at the very end; 5 more phases after the owner's Mac trial (P973 to P977) | macOS checks at every review row; owner Mac trial before the release, not after |
| Went wrong: rows called finished with no phase check and open findings | A row is Done only with a stamp line and a Result |
| Went wrong: one change checked by clippy about 23 times | `docs/WORKING_AGREEMENT.md` "Checks" as it is now |
| Went wrong: 2.6 GB free at one point; timed tests red under load | Disk rules below; timed tests alone |

## Tests first

One set of scenarios, two backends. The flow tests stay Go programs and talk to the backend only as the app does, so the
same test runs against either. They are not rewritten in Rust: that would be work with no gain.

- **Harness.** The test plays the app: it starts the backend program, speaks the sidecar protocol, and answers host calls
  (dialogs, clipboard, browser, windows) with today's fakes. `KIRA_TEST_BACKEND=go|rust` picks the program.
- **Inside access.** 512 of 2,607 uses reach inside Go, in at least 264 tests. Each becomes an app call, a look at files,
  or a named test-only call. 190 uses of 33 harness options become one start-up options document that both backends read.
  Test-only calls exist only in test builds; a packaging check refuses them in the app.
- **Pending list.** Tests the Rust backend cannot serve yet are listed by name. A listed test that passes fails the run,
  and the list may only shrink. No skips.
- **Same values.** The recorded contract files (`apps/kira-space/tests/contract`) are compared by both backends and
  never rewritten from the Rust side.
- **Data upgrade.** Real files written by released versions: v0.3.40 and every v0.4 release. Each is upgraded, compared
  row by row, interrupted at each step, and upgraded again.
- **Tests bound to Go internals of code that moves** (about 225 in part 1, about 1,075 in part 2) are ported, or replaced
  by a flow test, before the Go code goes. Each plan lists them. None is dropped silently.

## Boundary and its guard

Go block: `studio`, `api`, `agentapi`, `mcpexec` in the analysis, 42 packages. Measured: 46 functions out, 19 in.

1. **One door each way.** One Go package holds every call out, one every call in. In part 1 both are plain in-process
   interfaces, so no wire code is written that part 2 would replace. Part 2 puts the wire behind the same two packages.
2. **Import check.** Extends `internal/layeringtest` (used by `apps/kira-space/internal/layering_test.go`) and the
   `depguard` rules in `.golangci.yml`. Block packages may import the block, a named helper list and the door; no other
   package may import the block. Wiring is exempt until part 2.
3. **Call list.** A test holds the names in both doors. The list may shrink; growth needs a spec change.
4. **Data.** One owner per file. A test over the generated table names fails when the block names a `kira.db` table or
   the core names a data file table.
5. **Rust side.** Backend crates may not depend on GPUI or on any screen crate. Extends the crate rules (`lint:crates`).
6. Each new seam gets its `primitives.md` row, and a `families.ts` entry where a pattern can show a hand-made copy.

## Two sessions

Each session has its own machine, one checkout for joins and worktrees `wt-1` to `wt-3`. At most 3 agents run at once per
session, planners and reviewers included. This raises the 3-writer cap to 6 for both together.

| Area | Owner |
|---|---|
| Test harness, `appwire`, `appboot`, `cmd/kira-backend`, Rust workspace files, backend base crates, storage, Docker, OS services, terminals, windows | Session 1 |
| Go block, `internal/storage` (Go) and migrations, layering and `depguard` rules, `internal/runner`, `agentrunner`, `hosts` and their Rust crates, packaging, workflows | Session 2 |

Shared files:

| File | Rule |
|---|---|
| `apps/kira-space-gpui/Cargo.toml`, `Cargo.lock` | Session 1. Backend crates and libraries known by then are added at the wave 1 join. Later needs go by request. Lock conflicts: take the remote file, run `cargo.sh check`, never merge by hand |
| `appwire`, `appboot` | Session 2 in wave 3, session 1 otherwise |
| Generated wire types, recorded values, table names, contract files | Never merged by hand: take the remote file, generate again |
| `primitives.md`, `families.ts`, i18n catalogs, pending list | Both, one added or removed line per edit |
| `SPEC.md` | Each session edits only its own rows. The runner of a review row edits the checkpoint table |
| `plans/requests-W<n>.md` | One section per session, append only. This is the durable channel; a message is only a nudge |

**Sync and push.** The only shared state is `origin/chapter/v0.4.10`. Stream branches stay local (the push hook refuses
them).

1. Join: `git fetch`, fast-forward the join checkout, rebase own streams onto it, combination check.
2. Push. If refused: `git fetch`, `git rebase origin/chapter/v0.4.10` (moves only own unpushed commits), run the checks
   whose inputs changed (stamps decide), push again.
3. Never force, never `--force-with-lease`, never amend or rebase a pushed commit, no merge commits.
4. A conflict outside the shared files means the ownership table is wrong: stop, write it in the requests file, fix the
   table first.
5. Each session joins and pushes once per wave. The second one to push runs the wave gate on the result, writes the tip
   into the checkpoint table and names it to the other session.
6. A session with no work left in its wave writes plans for the next wave.

## Reviews

A review row follows every wave, and one more covers the whole part. Rule for its range:

- Base is the tip in the checkpoint table of the previous review row, for the first one the chapter start commit. All
  commits since are in range, fixes included.
- Limit about 15,000 changed lines per review. A wave heading past that gets its review split in two parts, by session
  area, as soon as the first half has landed. Moved test code counts by what changed, checked by the compare script.
- Two reviewers, each reading the other session's work. One of them also owns duplication across both.
- Findings in `plans/review-W<n>-<session>.md`, committed before fixes start. Each session fixes its own files.
- The next wave starts from the tip with all important findings fixed. A phase that touches no file with an open finding
  may start from the pinned tip.
- Each review row also runs `pr.yml` by hand on the chapter branch (`workflow_dispatch`), so CI and macOS are seen at every
  checkpoint, not once at the end.

| Checkpoint | Base | Tip after fixes | Wave gate | CI run |
|---|---|---|---|---|
| P1007 | chapter start | | | |
| P1014 | | | | |
| P1021 | | | | |
| P1028 | | | | |
| P1031 | | | | |

## Phases

S1 and S2 are the sessions. Every row is sized for one writer. Every plan has the reuse search of `CLAUDE.md` "Shared
primitives": `primitives.md`, then `codegraph_explore` on each need and owner, then `families.ts`, with the hits named.
Rust libraries must be fully open source; the plan names the licence. Existing Rust seams come first: `kira-backend`
(`Backend` trait, relay, frames) and `kira-wire`.

**Wave 1: contracts**

| Phase | S | Scope | Needs | Status |
|---|---|---|---|---|
| P1001: Measure again, wire harness | S1 | First, alone: commit the measuring scripts, run them after v0.4.9, correct the numbers and test lists here. Then the flow harness starts the backend program and speaks the protocol; typed calls, events and streams for tests; kill and restart of the real process (closes the open item on a missing crash harness); compare script; empty backend run | v0.4.9 merged | Open |
| P1002: Test options and test-only calls | S1 | One options document for the 33 options (clocks, limits, fakes), read by the Go program; named test-only calls; packaging check that the app has neither | Options format fixed in P1001's plan | Open |
| P1003: Rust backend base | S1 | Backend library with no window code: runtime, service router behind the `Backend` trait (Rust services in process, the rest to Go; this stays for good), events, errors, logging, cancel, clean stop. A panic in a service fails that call and leaves the app running. Headless program for the tests. Pending list. Crate rules | | Open |
| P1004: The two doors | S2 | Both door packages with their full lists from the new measurement; import check, call list and data check in report-only mode | P1001's numbers | Open |
| P1005: Old data files | S2 | Files written by the released v0.3.40 and v0.4.x programs (v0.4.8 was never released), with rows in every table; upgrade, interruption and compare harness; a check the owner can run on a copy of their own data that prints only counts and errors | | Open |
| P1006: Runner tests and trials | S2 | The runner suite (`internal/runner/runnertest`, 3,600 lines) runs against any runner program, not Go code. Trials, each with go or no-go: the runner's stream multiplexing (`smux` version 2) in Rust, or one both languages have; static Linux builds for both processors; SQLite library; Docker library; starting shells on macOS | | Open |
| P1007: Review 1 | both | Contracts and their guards, before anything is built on them. Fixes. Then harness, options, router and door lists are frozen: a change needs a request | P1001 to P1006 | Open |

**Wave 2: every flow test over the wire** (1,014 tests; Go stays the backend, no product change)

| Phase | S | Scope | Needs | Status |
|---|---|---|---|---|
| P1008: Task board tests, first half | S1 | `adeflow`, 133 tests | P1007 | Open |
| P1009: Task board tests, second half | S1 | `adeflow`, 133 tests; file split fixed in both plans | P1007 | Open |
| P1010: Agent, terminal, phone and window tests | S1 | `termflow`, `mobileflow`, `agentflow`, `claudeflow`, `harnessflow`, `usageflow`, `journeyflow`, `notifyflow`, `promptflow`, `llmpromptsflow`, `appflow`, `captureflow`, `windowflow`: 228 tests | P1007 | Open |
| P1011: Agent database server tests | S2 | `dbmcpflow`, 164 tests | P1007 | Open |
| P1012: Studio and API tests | S2 | `dbflow`, `apiflow`, `httpflow`, `grpcflow`, `envflow`: 146 tests | P1007 | Open |
| P1013: Git, review, Docker and proof tests | S2 | `gitflow`, `repoflow`, `githostflow`, `reviewflow`, `proofflow`, `configflow`, `configsyncflow`, `dockerflow`, `coverage`: 210 tests | P1007 | Open |
| P1014: Review 2 | both | All flow tests green over the wire, the complete suite included. Compare script shows no lost test or assertion. The old inside access is deleted. Reviewers read samples and all weakened or replaced checks, and seed breaks in Go code to see the tests fail | P1008 to P1013 | Open |

**Wave 3: boundary and first ports**

| Phase | S | Scope | Needs | Status |
|---|---|---|---|---|
| P1015: Draw the boundary | S2 | Every call across goes through the doors; guard turns strict; report mode deleted | P1014 | Open |
| P1016: Separate data file | S2 | The block's 15 tables and `ade_db_audit` move to their own file. The three links across become "removed" messages plus a clean-up at start. Shared tables split by row (`secret_values`, `config_last_valid`, `runner_grants`). Backup first; old tables stay until v0.5.0. All P1005 tests green | P1014, door lists. Shares only `appwire` with P1015, own hunks | Open |
| P1017: Runner protocol and journal in Rust | S2 | `proto`, `journal`, `transport`, packing: about 3,000 lines. Journal files readable by either side in tests | P1014 | Open |
| P1018: Storage base in Rust | S1 | Open, locks, schema check, settings, operation log, window, tab, host and runner rows. Same `kira.db` layout, no upgrade steps of its own. Not linked into the app | P1014 | Open |
| P1019: Docker in Rust | S1 | `internal/docker`, 4,800 lines, 30 app methods, streams. `dockerflow` green in Rust | P1014 | Open |
| P1020: System services in Rust | S1 | Updater and release rules, keep-awake, CPU and memory figures, Touch ID, start failures, logs: about 4,800 lines | P1014 | Open |
| P1021: Review 3 | both | Data split and boundary first and deepest: they touch user data. Then the ports | P1015 to P1020 | Open |

**Wave 4: rest of the system layer, first switch**

| Phase | S | Scope | Needs | Status |
|---|---|---|---|---|
| P1022: Runner program in Rust | S2 | `daemon`, stop command, `cmd/kira-runner`: about 4,400 lines. Whole runner suite green, chaos and long-run tests included | P1021 | Open |
| P1023: Runner client and agent placement | S2 | `client`, `agentrunner`: about 3,600 lines. Tested against the Go and the Rust runner program | P1021 | Open |
| P1024: Hosts in Rust | S2 | `hosts` with container, git and file access: 3,800 lines | P1021 | Open |
| P1025: Terminals in Rust | S1 | `terminal`, PTY, output drain, moving a terminal between windows: about 2,100 lines. Plain terminal tests of `termflow` green in Rust; agent and script ones pending | P1021 | Open |
| P1026: Windows, quit and shortcuts in Rust | S1 | `internal/shell` and window service: about 1,800 lines. `windowflow` green in Rust, the rest pending | P1021 | Open |
| P1027: Switch the bridge-free pieces on | S1 | The app serves Docker, updater and what else P1020 found free from Rust. Go copies deleted. The about 5 temporary calls are listed here with the part 2 phase that removes them | P1021 | Open |
| P1028: Review 4 | both | Process handling, kill and restart paths first. Then the switch | P1022 to P1027 | Open |

**Wave 5: ship**

| Phase | S | Scope | Needs | Status |
|---|---|---|---|---|
| P1029: Ship the Rust runner | S2 | Three runner builds in the app bundle and host images, CI and release workflow, size and licence checks. Old runner sessions end cleanly with a notice. Go daemon deleted; the Go client stays until part 2 | P1028 | Open |
| P1030: Prove part 1 | S1 | Full parity run both ways, real old files, kill at any point, disk full, low memory, speed against the start commit (`docs/PERF.md` figures), real `claude` rows of `DEV_ENVIRONMENT.md`, macOS. Writes the owner's Mac list | P1028 | Open |
| P1031: Review 5, whole part | both | Changes since P1028, plus one reading of the whole part for duplication and for the seams between sessions. Fixes | P1029, P1030 | Open |
| P1032: Chapter close | S1 | `CLAUDE.md` "Closing a chapter", after the owner's Mac trial | P1031, owner | Open |

## Part 1 is finished when

- Every flow test runs over the wire. The count is not below P1001's. No test reaches inside.
- The guard is strict and green, and both call lists equal the measured set.
- Every old file upgrades with equal rows, also after an interruption. The owner's own copy passed the count check.
- Docker, updater and runner program run in Rust and their Go copies are gone.
- Every built piece passes its flow tests in Rust, or the test is on the pending list with the area it waits for.
- At most the 5 named temporary calls exist.
- A panic in a Rust service leaves the windows open. A killed Go process still restarts.
- `check:phase` and one `pr.yml` run on the final tip are green, macOS included. No important finding open.

## Part 2 outline (v0.5.0, own SPEC, numbers assigned when it opens)

Same method: tests before each area, waves of 6, a review row after each wave, one switch at the end. Lines are Go lines
to port.

| Wave | Areas | Lines |
|---|---|---|
| A. Ground | Measure again. Remaining storage; file watching, config files, YAML, encryption (Rust twins of the shared helpers); files area; git command client and parsers; code hosts; agent providers | about 45,000 |
| Review | | |
| B. Engines | Git sessions, locks and queues (one writer, moved whole); git review, search and streams; agent hooks, settings and servers; scripts and schedules; approvals and prompts | about 35,000 |
| Review | | |
| C. Task board | About 6 phases: tasks and branches; task files and `state.yaml`; worktrees and git follow-up; sessions, start and restart; messages, timeline and orchestrator; reviews, pull requests and proofs | about 48,000 |
| Review, split in two | | |
| D. Edges | Phone server; config sync; the wire behind the two doors; the Go program cut down to the block | about 9,000 |
| Review | | |
| E. Switch | All pieces on at once, terminals, hosts, windows and runner client from part 1 included. Go core, runner client and the 5 temporary calls deleted. Old Studio tables dropped. Proof runs, owner Mac trial, whole-part review, close | |

Part 2 is finished when: the pending list is empty; the Go program holds only the block, and its build fails on task,
git, agent, runner, terminal, Docker or phone code; an upgrade from the last v0.4 release passes; `kira.db` has the same
layout, so the last v0.4 release still opens it (tested); speed is not worse than the start commit; the owner has tried
it on a Mac; no important finding open.

## Disk and builds

Measured on one machine, 2026-12-31: 12 GB free, Rust build folder 12 GB, Go build cache 12 GB, each prepared worktree
1.3 GB, 4 processors, 15 GB memory. Plan for about 14 GB free per machine.

- One Rust build folder per machine, through `scripts/cargo.sh`. No second one for a worktree, a trial or a test.
- Writers run `check` on their own crate and their own tests only. One runner builds and runs the batch after the join.
- A wave starts with at least 12 GB free, a build with at least 6 GB. Below that, clean in this order: temp folders and
  test results, the Rust build folder, the Go build cache. Only between builds, never tracked files or unlanded work.
- Trim the Go build cache at each wave end.
- Release and other-processor runner builds happen in CI. Locally only in P1006 and P1029, in the shared folder, removed
  after.
- Never compile while tests run. Timed tests run alone. One heavy batch per machine, through `scripts/build-gate.sh`.
- Backend crates keep today's dev settings (no debug info, no incremental files). No remote cache.

## Risks

| Risk | Answer |
|---|---|
| Part 2 is one switch of about 126,000 lines | Area by area on the same tests, five reviews, unchanged database layout, owner trial first |
| Subtle task board differences | 266 `adeflow` tests, recorded values from Go, task board split in small phases |
| Data split damages user data | Real old files, interruption at each step, backup, deepest review, old tables kept |
| Test conversion weakens a check | Compare script, seeded breaks, own review before any port |
| One process: a memory fault, stack overflow or full memory closes the windows too | Panics caught per call; unsafe code only in named crates; the runner stays its own program |
| Go twin and built Rust code drift apart | Fix comes with a flow test; freeze (decision 3) |
| The two sessions block each other | Ownership table, one push per wave, requests file; contracts frozen after P1007 |
| No good Rust match for the runner's multiplexing | Trial in P1006. Fallback: runner program ships in part 2 with its client; part 1 shrinks, nothing is wasted |
| v0.4.9 changes the core numbers | P1001 measures first; the plan of wave 2 onward uses only its numbers |

## Owner decisions

| # | Question | Recommendation |
|---|---|---|
| 1 | Two releases, with only the bridge-free pieces live in the first? | Yes. A third adds a release round and delivers nothing. Making the whole system layer live now adds about 95 throwaway functions |
| 2 | Release part 2 as v0.5.0 instead of v0.4.11? | Yes. Installs always pass through the last v0.4 release first, so Rust needs none of the 0.4 upgrade steps. As v0.4.11 all of them must be ported and then deleted |
| 3 | Fixes only in the Go code that is being ported: runner, hosts, terminals and Docker during part 1, the whole core during part 2? | Yes, as with the desktop UI in v0.4.6. Each new feature there would be built twice. Studio and API stay open for features |

Owner actions, not decisions: run the count check of P1005 on a copy of your own data, and try the release build on your
Mac before each close.
