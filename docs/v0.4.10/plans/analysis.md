# What stays in Go and what moves to Rust

**Superseded in part, 2026-12-31:** the owner chose one release. The cut stands. The release plan and the current
figures (measured again at v0.4.9, `bun run core:map`) are in `../SPEC.md`.

Analysis only, 2026-12-31. Coupling is measured from the code. No app code was built, tested or ported.

## Recommendation

**Keep one whole block in Go: Studio, the API client, and the server that gives agents database and command access. Move everything else to Rust, into the app's own process. Do it in two releases.**

```
app, one process (Rust: windows + everything else) <--> Go data process
                                                        Studio, API client,
                                                        agent database/command server
```

- You were right that Studio and API are the isolated parts. The task board uses one function of theirs (reading an environment).
- What does tie them to the app is the agent database/command server. It calls 66 Studio functions. Keep it with them and the whole boundary drops from 113 functions to 65.
- This Go block does its own network and file work. Its 310 flow tests need only the change in part 1, step 1. Its 889 unit and database tests stay as they are.
- Everything else hangs together around the task board, which calls 267 functions outside itself. There is no cheap line through or next to it.

## The cuts compared

| | **1. Data block stays (recommended)** | 2. Machine to Rust, features stay in Go | 3. Studio and API to Rust first |
|---|---|---|---|
| Stays in Go | Studio, API, agent database/command server | Those, plus task board, agents, scripts, proofs, config sync | Everything except Studio and API |
| Go lines left | 77,000 | 152,000 | 180,000 |
| Go lines replaced | 163,000 | 87,000 | 59,000 |
| **Functions crossing the line** | **65** | **283** | **113** |
| Types crossing | 47 | 153 | 78 |
| Tables needing a split or shared owner | 5, all separable by row or by a message | Many: the task tables have foreign keys to hosts, repos and windows | Same data split as cut 1 |
| Next step from there | Optional. Port one database engine at a time, or stop | Must cut the task board out later: the hard part is still ahead | Port the tangled remainder, about 163,000 lines without the agent server |

Cut 2 is the earlier "machine first" plan. It is the worst line: over four times the interface. Cut 3 spends the first release rewriting ten database drivers, HTTP and gRPC, and leaves the tangle in Go.

## Every area, judged the same way

| Area | Result | Why (functions crossing if it stood alone) |
|---|---|---|
| Studio, API, agent database/command server, kept variables | Go | 65 together |
| Docker, background runner and hosts, terminals, system services | Rust, part 1 | 7, 51, 32, 38. Leaves: little depends on them |
| Config sync | Rust, part 2 | 13, but it runs git |
| Git, code hosts, files | Rust, part 2 | 164, 44, 62. Git holds locks and queues, so it needs one owner |
| Task board, agents, scripts, proofs | Rust, part 2 | 318, 94, 80, 33. The hub |
| Phone, storage, approvals | Rust, part 2 | 38, 52, 23. They follow the task board |

## Two releases

**Part 1: boundary and system layer (about 27,000 Go lines move).**
1. Change the flow tests to reach the backend the way the app does. All must pass while everything is still Go.
2. Draw the final boundary inside Go: one package for calls out, a check that enforces it, and a separate data file.
3. Add the Rust backend library to the app. Move the runner, hosts, Docker, terminals and system services.

There is still one Go process. The temporary interface is 113 functions; about 15 of those disappear because they are window and event calls Rust already owns.

**Part 2: the connected core (about 126,000 Go lines move).** Storage and files first, then git, then agents, scripts and the task board, then phone, proofs and config sync. Each is proven on the branch with its own flow tests, then the app switches once. The data process is what is left of Go.

**Why not three.** The best place to split part 2 is after git and files. That needs a temporary interface of 282 functions, with Go task code holding Rust git sessions. It would ship and then be thrown away. If part 2 proves too big, that is still the place to split it.

## Who owns the database

- One owner per file, at every point. No file is opened by both sides.
- Rust ends up owning `kira.db`. Go owns a new data file: connections, API collections, environments, their history, and the agent database log.
- Fifteen tables belong to the data block alone. Two outside tables point into it (operation log, tabs), and the agent database log points out to tasks. Replace those links with "removed" messages, plus a clean-up at each start for messages that were missed.
- Until part 2, Go still owns both files, so part 1 only separates them. Ownership of `kira.db` moves once, together with the task board.
- The upgrade backs up first and leaves the old tables in place for one release.

## What Go may do itself

- **Directly:** connect to databases, HTTP and gRPC; its data file; its own config folders; pre-connect scripts; allowed command-line tools; its local agent server.
- **Must ask Rust:** settings, approvals and prompts, Touch ID, the encryption key (handed over at start), git commands, script runs, the operation log, sandbox checks, installing its server into agents, runner permissions, events to windows.
- **Check that keeps it clean:** the build fails if the Go data program depends on task, git, agent, runner, terminal, Docker or phone code. Every call to Rust goes through one package, and a test fixes the list of calls. The repo already has import checks to extend.
- **Cost:** about 12,000 lines of shared Go helpers (file watching, config files, SQLite, encryption) stay in Go and get a Rust twin.

## Where reliability is at risk

1. **Part 2 size.** One switch for 126,000 lines. Mitigation: the flow tests, and no change to the `kira.db` layout in that release, so going back stays possible.
2. **Task board rules.** Most behaviour, most tests (261 flow tests). A subtle difference is the likeliest bug.
3. **Git locking and queues.** Must move whole.
4. **One process.** Ordinary Rust panics can be caught. A memory fault, stack overflow or out-of-memory closes the windows too. Today a Go crash only restarts the backend.
5. **Splitting the data file.** It touches user data. Needs upgrade tests on real old files.
6. **Test conversion.** One use in five of the app object in flow tests reaches inside Go, in about 264 tests or more. Skipping this step removes the safety net.

## Your decisions

1. **Does the agent database/command server stay in Go with Studio and API?** Recommended: yes. It nearly halves the interface.
2. **Two releases or three?** Recommended: two. Three gives smaller releases but ships a 282-function interface that is then deleted.
3. **Is the Go data block permanent?** Decided by the owner, 2026-12-31: no, it is ported later.

## How sure this is

- **Measured:** line counts, functions and types crossing, tables and foreign keys, app methods, test counts.
- **Judgement:** the order inside part 2, two releases over three, the risk ranking.
- **Unknown:** effort and Rust line count, speed after the move, macOS behaviour, how many of the 65 functions merge into fewer messages.

---

# Appendix: measurements

**Method.** Package graph from `go list -json ./...` (255 packages). Calls from a type-checked whole-program call graph (golang.org/x/tools SSA and VTA), so calls through interfaces count, not only imports. Each source file belongs to one area; the shared bridge, storage and model packages are split by file. Composition checked with CodeGraph. Measured on `chapter/v0.4.9` at `8809be9de0`; line and test counts were rerun later the same day at `df1d9efa10`, 13 Go files on, so totals differ by a few dozen lines. Open v0.4.9 phases will move them again.

**What counts as crossing.** Distinct functions called across the line. Excluded: stateless helpers that both sides can own a copy of, and functions passed as values. Also excluded: about 15 start, stop, event and lookup hooks set up by hand in the app's wiring; they add to every cut. "Out" means the area calls others. Test code and wiring are not in any area's lines.

**Go size.** About 257,900 lines without tests, 174,800 lines of tests. Of the first, 26,400 are test support, wiring and small generic code. That leaves about 230,300 in the areas below; "replaced" in the cut table includes the wiring and small generic code.

| Area | Lines | Out | In | Total | App methods | Unit and driver tests |
|---|---|---|---|---|---|---|
| Task board | 44,676 | 267 | 51 | 318 | 128 | 141 |
| Studio | 41,509 | 8 | 76 | 84 | 50 | 620 |
| Git | 24,911 | 56 | 108 | 164 | 58 | 643 |
| Agent database/command server | 17,754 | 128 | 11 | 139 | 8 | 111 |
| Agents (harness) | 16,053 | 20 | 74 | 94 | 18 | 83 |
| Runner and hosts | 15,230 | 13 | 38 | 51 | 10 | 89 |
| API client, environments | 14,508 | 13 | 20 | 33 | 49 | 126 |
| Files | 8,376 | 39 | 23 | 62 | 28 | 67 |
| Scripts | 7,733 | 52 | 28 | 80 | 31 | 7 |
| Storage, settings, operation log | 7,264 | 20 | 32 | 52 | 13 | 33 |
| System services | 5,517 | 21 | 17 | 38 | 17 | 84 |
| Docker | 4,911 | 3 | 4 | 7 | 30 | 25 |
| Phone | 4,905 | 33 | 5 | 38 | 15 | 56 |
| Code hosts | 4,183 | 1 | 43 | 44 | 3 | 48 |
| Config sync | 3,709 | 13 | 0 | 13 | 14 | 7 |
| Agent API, kept variables | 3,090 | 22 | 22 | 44 | 7 | 32 |
| Proofs | 3,048 | 14 | 19 | 33 | 21 | 5 |
| Terminals | 2,096 | 19 | 13 | 32 | 10 | 28 |
| Approvals, prompts | 858 | 12 | 11 | 23 | 8 | 9 |

App methods total 518. The data block serves 114.

**Cuts in full (functions out + in; types).**

| Cut | Total |
|---|---|
| Studio, API, agent API stay | 14 + 99 = 113; 78 types |
| Same plus agent database/command server (recommended) | 46 + 19 = 65; 47 types |
| Those plus task board, agents, scripts, proofs, config sync | 227 + 56 = 283; 153 types |
| Also plus git and code hosts | 211 |
| Also plus runner, terminals, approvals | 178 |
| Part 1 state, Go still owning `kira.db` | 57 + 56 = 113 |
| Same plus git, code hosts, files (the three-part option) | 95 + 187 = 282 |

A search over combinations of areas for a mid-point (40 to 60% of the core moved, storage ownership ignored) found none under 187. The lowest was task board, files, git, code hosts, phone and proofs, 90,000 lines.

**Imports.** The data block is 42 packages. It imports 34 packages outside itself, mostly helpers. Fourteen outside packages import it, mostly wiring, test support, bridge and shared storage.

**What the 65 functions are.** Go asks Rust (46): settings and operation log 12 (4 are redaction and context helpers), script runs and list 10, approvals and prompts 7, sandbox check and agent install 5, events and the result stream 4, git commands 3, runner permissions 3, Touch ID 2. The encryption key is not counted: it is treated as a helper and handed over at start. Rust asks Go (19): agent session grant and restore, database log for a task, git command parsing, approval answer, cancel, activity feed, cache settings, two command-rule checks, and nine config-folder callbacks that stay inside Go in practice because the file library is copied.

**Database.** `kira.db` has 64 tables, no triggers or views. Review data is already in its own file.
- Data block only (15): `connections`, five `connection_*`, six `api_*`, `environments`, `environment_variables`, `environment_variable_history`. No foreign key leaves this group.
- Pointing in: `op_log.connection_id` (set null), `tabs.connection_id` (cascade). One query reads `tabs` at start to clear old history.
- Pointing out: `ade_db_audit.task_id` to `ade_tasks` (cascade). Only the data block writes that table.
- Shared, separable by row: `secret_values` (by scope), `config_last_valid` (by folder), `runner_grants` (by kind). `settings` stays with Rust; Go reads it and has one write.

**Events.** About 14 of the 97 declared channels belong to the data block, plus the query result stream.

**Flow tests.** 1,014 tests in 28 packages; 2,607 uses of the in-process app object. 2,095 are methods the app also has on the wire; 512 are not. 264 test functions make such an internal use directly. Uses inside helpers are not traced, which hides some; calls split over two lines are counted as internal, which adds a few. Another 190 uses of 33 harness options inject clocks, fakes and limits. Each needs a start-up option or a test-only call.
- Data block: 310 tests (database 78, agent database server 164, API 29, HTTP 20, gRPC 16, environments 3); 75 touch internals directly.
- The rest: 704 tests; 189 touch internals directly.
- The data block also has 889 unit and real-database tests. About 1,300 unit tests cover code that moves and must be ported or replaced; about 225 of them in part 1.

**Precedent for size.** v0.4.6 replaced the whole desktop UI with Rust in one release of 28 phases, guarded by its UI specs. It is the closest comparison for part 2, not proof.

**Earlier report.** Its test counts (1,009 tests, about 2,600 uses) were rechecked: 1,014 and 2,607. Its proposal to split connections from query logic in Studio is not carried over: that line runs through the middle of a block that is already isolated.

**Scripts and raw data.** `/tmp/claude-0/s/333392028391/scratchpad/rust-split/m/`.
