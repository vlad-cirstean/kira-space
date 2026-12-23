# Check strategy: each check once per content, as late as safe

Base `934eac1df`. Read against `stream/hook-speed` at `ff1bb28f6` (its tip `7ec62f073` is a demo violation, not for landing).
Nothing was run or timed for this plan. Numbers are recorded timings, commit timestamps, or marked as assumption.

Owner ask: keep every check, run each the fewest times, as late as safe. Approved already: commit is the fast gate, push and join
the heavy gate.

## Verdict

1. One change is checked by clippy about 23 times and by `lint:rules` about 12 times before a phase freezes (table below). Two to
   four are needed.
2. Largest cost is the hook, paid per commit. `stream/hook-speed` removes most of it. Land it first, with the fixes in section 2.4.
3. Next cost is the same tree checked again by join, landing, push and freeze. Cause: stamps live per worktree and do not cover
   Rust, typecheck or Go. One shared stamp store fixes all four.
4. Then agent flow: one full gate per wave, after the fixer, not one after each of join, landing and fix.

## Reuse search

`codegraph_explore`, 9 queries: hook and script callers; `lint-all.ts` members; hash stamps and caches; `crates.ts` dependents;
`dedup/config.ts` helpers; build gate and cargo wrapper; conventions and baselines against `HEAD`; `families.ts` cache guard; spec
lock and pending-list call path. The index holds no `.sh` file, so hooks and shell scripts were read directly.

| Need | Found | Decision |
|---|---|---|
| Stamp a green check | `scripts/lintStamp.ts` `runSet`, `inputsDigest`, `writeStamp` (hook-speed) | Extend: shared store, more members. No second stamp code |
| Which crates a file touches | `hook-scope.sh` `rust_targets`, `crates.ts` `dependents` | Use as is |
| Run git, spawn | `scripts/dedup/config.ts` `git`, `gitOk`, `runCmd` | Use |
| Keep gates apart | `scripts/build-gate.sh`, `primitives.md` "Compile gate" | Use. `flock` is installed on this box now |
| Guard family | `families.ts` `cache` matches in-memory caches only | None fits a file stamp. New `primitives.md` row, family `-` |

## 1. Inventory: what runs today

"Today" is the base commit, before hook-speed. Costs: C = recorded, ? = never recorded.

| Check | Commit | Join and landing | After fixes | Push | Heavy batch | CI | Cost |
|---|---|---|---|---|---|---|---|
| rustfmt | touched crates and dependents | yes | yes | yes | yes | no | ? small |
| `lint:crates`, cargo-shear | whole workspace | yes | yes | yes | yes | no | in the 53 s |
| clippy, all targets and features | touched crates and dependents; writer also runs `lint -p` | whole | whole | scoped or whole | whole | no | C 53 s with the row above |
| Rust tests | writer's own | whole | whole | scoped or whole | whole | no | C `rust-check` 110 s, all steps |
| Generated wire code | - | yes | yes | yes, also for `.go`, `.fbs` | yes | no | in the 110 s |
| biome | staged, or all on config change | `lint:all` | `lint:all` | - | yes | yes | C 3 s |
| `lint:rules`, 13 checks | all of them, for any code file | `lint:all` | `lint:all` | - | yes | yes | C 60 s alone, 70 to 127 s beside others |
| typecheck, 11 projects | touched projects | landing | - | - | yes | yes | ? |
| `lint:go`, `lint:dead`, `lint:cycles` | - | `lint:all` | `lint:all` | scoped | yes | yes | C 3, 2, 6 s |
| `lint:dead:go`, `lint:licenses` | - | `lint:all` | `lint:all` | by file type | yes | yes | C 44, 10 s |
| `lint:dup` | - | - | - | yes | **not in `lint:all`** | yes | C 5 s warm |
| `go build ./...`, Go tests | - | - | - | changed packages | H1, H4 to H6 | yes | ? |
| `test:unit` | - | touched script specs | - | - | **named in no batch plan** | yes | ? |
| Tier A specs on GPUI | writer's own | end of 2b, 20 repeats | same set | - | H2 to H6 | no | about 2 min, estimate |
| Web and phone suites | - | - | - | - | H1, H4; phone also H5, H6 | yes | about 80 min for web, estimate |
| Look compare, tier B | - | end of 2b | same set | - | H2 to H6 | no | ? |
| Seeded breaks | - | review, 3 per packet | - | - | - | no | 5 to 10 min per packet |
| Spec lock, pending list | against `HEAD`, staged list | through rules | through rules | - | yes | yes | in rules |

- Who triggers: hooks for commit and push; join runner; fixer by its commits, then runner; batch runner. The brief per stream is
  P960 "Tests and checks".
- `lint:all:full`: C 100 s, 135 to 175 s under load.
- Gaps: `lint:dup` and `test:unit` are in no local full run. Both join the wave gate or batch (section 2).
- CI runs no Rust check, and this chapter opens no PR. So local gates are the only net until H6.

### How often one change is checked

Model from P960: change in a stream of 6 code commits, all in one crate, then 1 join commit, landing, 5 fixer commits (wave 1 fixer
had 5), rerun, push, batch. A change is rechecked by each later commit of its crate, on average (6 + 1) / 2 = 3.5 commits.

| Layer | clippy | `lint:rules` | Rust tests | cargo-shear |
|---|---|---|---|---|
| Writer's own command | 3.5 | 0 | 3.5 | 0 |
| Stream hook | 3.5 | 3.5 | 0 | 3.5 |
| Join gate, join commit's hook | 2 | 1 | 1 | 2 |
| Landing on the chapter | 1 | 1 | 1 | 1 |
| Fixer: own command and hook | 10 | 5 | 5 | 5 |
| Rerun after fixes | 1 | 1 | 1 | 1 |
| Push | 1 | 0 | 1 | 1 |
| Heavy batch | 1 | 1 | 1 | 1 |
| **Total today** | **23** | **12.5** | **13.5** | **14.5** |
| **Target** | **4** | **3** | **3 plus own** | **2** |

Target for clippy: stream end, wave gate, gate rerun for crates the fixes changed, batch in full mode. For a wave with one stream it is 3.

## 2. Design

### 2.1 Where each check runs

Rule: a check runs at the first point where its input is final, or where a late catch would cost more than the check.

| Point | Runs | Why here | Not here any more |
|---|---|---|---|
| Edit loop | `cargo.sh check -p <crate>`, touched typecheck project | Writer needs types to go on. 2 to 4 s recorded | clippy |
| **Commit** | rustfmt of touched crates, `biome --staged`, `conventions`, `docs` | Cheap. Spec lock's "commit harness changes alone" reads the staged list, so it works **only** here | clippy, shear, other rules, typecheck |
| **Stream end**, once | `cargo.sh lint` for own crates, own tests and specs, touched typecheck project, `lint:rules` when it changed TS, Vue or CSS | Writer still has the context; fix costs one turn | dependents, whole workspace, `lint:all`, `rust-check` |
| **Join**, once per wave | Combination check: `cargo.sh check --workspace --all-targets --all-features --locked`, stamped `lint:rules`, typecheck if two streams touched TS | Finds what only the combination breaks. Rebase runs no hook | clippy, tests, `lint:all`, batch-style repeat |
| **Wave gate**, once, after the fixer | `rust-check`, `lint:all` with `lint:dup` and typecheck added, Go lint and tests of changed packages, wave's tier A specs, boot | Last content of the wave | separate gate at join and landing |
| **Push** | Branch-name check, then the same members, all from stamps | Safety net for a push without a gate | second real run on the same content |
| **Heavy batch, phase freeze** | Everything, stamps ignored, plus `test:unit` and the suites of the batch table | Catches a wrong stamp key | - |
| CI only, when a PR exists | macOS compile, shards, container matrix, audits | Needs those machines | - |

If a wave has no review, the wave gate follows the join at once and the combination check is dropped: the gate contains it.

### 2.2 Stamp rule

A check with a green stamp for the same digest is skipped, wherever the stamp was written.

- **Place:** `$(git rev-parse --path-format=absolute --git-common-dir)/kira-stamps/<member>/<digest>`. Shared by all worktrees of the clone,
  outside every checkout, never committed. `KIRA_STAMP_DIR` overrides it for tests.
- **One file per digest**, not one per member. With one file per member, two worktrees would overwrite each other's stamp.
- **Content:** time, seconds, worktree, commit. It is the receipt an orchestrator reads. Written to a temporary name, then renamed.
- **Digest:** command, runner scripts, blob ids of the files the member reads, tool versions (Go, bun, `rust-toolchain.toml`), OS and
  architecture (sidecar tests are Linux only).
- **Ignored inputs count.** `frontend/bindings` feeds typecheck; `frontend/dist-mobile` feeds a sidecar test. Both are git-ignored, so
  no `git ls-files` lists them. Hash them by content for those members, or never stamp those members.
- **Installed packages:** hash `bun.lock` and the sorted entry names of `node_modules/.bun`. Today's mtime differs per worktree, so no
  stamp would ever be shared.
- **Written only after green, and only if the digest is unchanged after the run.** A writer may edit a file while the check runs; today
  the stamp would then vouch for content that was never checked.
- **Red writes no stamp.** Its output goes to `<digest>.log`. The fixer reads the log and does not run the check again to see it.
- **Ignored** with `--full`, `KIRA_LINT_FULL=1`, `CI`. Files older than 14 days go on write.

**Digest per member, not one key for the whole tree.** A handover or findings commit follows nearly every gate and changes the tree id. A
whole-tree key would miss each time; Rust members skip `docs/` and `site/`, so theirs still hits.

**Rust members** start coarse: inputs are all files except `^(docs|site)/`. Crates read outside their folder: `en.json`, `tokens.css`,
`internal/sidecar/testdata`, `apps/kira-space/tests/contract`, `cmd/genwire/testdata`, `internal/adapterhost/testdata`, and the sidecar test builds
the Go backend. A per-crate key would need this list kept right by hand. Coarse keys already remove the identical repeats, which is
the cost here.

**Go tests:** stamp on the same coarse input, scoped package list in the command. Never stamp a run with a skipped container test as
the full one: the command is part of the digest, so the two stay apart.

### 2.3 Push checks the wrong tree today

`pre-push` diffs the pushed commits but lints and tests the working tree. Push from a dirty tree, or of another branch, vouches for the
wrong content. With stamps this matters more. Rule: hook requires that `HEAD` is the pushed commit and the tree is clean, else it
stops with a message. This makes the gate stronger, at no cost.

### 2.4 Fixes hook-speed needs before it lands

Its split is right. These are gaps, not a second design:

| # | Gap in `ff1bb28f6` | Fix |
|---|---|---|
| S1 | `conventions` and `rules` hash the id of `HEAD`. Each commit changes it, docs commits included, so these stamps never survive a commit | Hash the blob ids of `spec-lock.json` and `gpui-pending.json` at `HEAD`: the only history they read. When the staged lock differs from `HEAD`, add the staged names |
| S2 | Stamps in `node_modules/.cache`, one per member | Store of 2.2 |
| S3 | Push calls `lint:go`, `lint:dead`, `lint:cycles`, `lint:dead:go`, `lint:licenses`, `lint:dup`, typecheck and `rust-check` directly, past every stamp | Call them as members |
| S4 | `prompts` reads `.go`, `go.mod`, `internal/llmprompts/`, `scripts/`. Its binary also embeds `packages/theme/src/i18n/en.json` (`go list -deps`), so a catalog edit can be skipped wrongly | Add that path to `reads` |
| S5 | Stamp digest is taken before the run and never compared after | Compare again before writing |
| S6 | Text says a chapter's push uses full mode; hook does not | Push uses stamps; freeze and batches use full mode. Change header of `lint-all.ts` and `DEV_ENVIRONMENT.md` |
| S7 | Lock rows "append-only" and "pending list may not grow" compare with `HEAD`. After a commit made with `--no-verify` or a replay, `HEAD` is the change itself and the check passes | Join and push pass a base (`KIRA_CHECK_BASE`: chapter tip, remote id); `gpuiPending.ts` has this form for CI. Both files are spec-locked: harness owner, own commit with a lock row |

## 3. Agent flow

### 3.1 Briefs

| Agent | Stops doing | Does |
|---|---|---|
| Opus planner | Listing gates per step in each plan; asking for `rust-check` per stream | Names own crates, own tests and the wave gate's extra items. Links this file for the rest |
| Sonnet writer | `cargo.sh lint` per commit, dependents, `lint:all`, `rust-check`, a second run to "confirm" | `check` while writing. Commit per group. Stream-end set once, then handover with the stamp lines |
| Join runner | `rust-check` plus "crate tests" (the script runs them already), `lint:all`, landing gate | Replay, combination check, wiring, pin the tip for the reviewer. Runs the wave gate later |
| Reviewer | Building, linting, tests to confirm green | Reads diff and web source. Cargo only for seeded breaks |
| Fixer | Any whole-workspace check per finding | `check -p` per fix, stream-end set once for touched crates, commit per group |
| Orchestrator | Asking an agent to run checks again to verify | Reads stamps of the tip, `git log`, greps for real callers |

- Commits per logical group stay. With the fast hook they cost seconds.
- Use the gate's flags for clippy (`--locked --all-targets --all-features`). Other feature flags make cargo build a second variant.
- Shared target dir keeps member artefacts apart per worktree. So the runner keeps **one lasting join worktree** per chapter; a new one
  rebuilds all member crates (C 23 s for `check` of 10 crates, more for clippy and tests).
- One gate runs at a time, through `build-gate.sh batch`. Two at once slow each other: `rules` 60 s alone, 70 to 127 s together.

### 3.2 Joins

- **One stream in the wave** (step 0, U0, fixer, tools): `git merge --ff-only`. Same content, so all stamps hit. No join step, no agent.
- **Several streams:** first one fast-forwards, others are rebased. Landing on the chapter is always a fast-forward of the join branch.
- **Rebase, not cherry-pick.** Tried in a scratch repo with git 2.54: `rebase` and `merge --ff-only` run no pre-commit hook, `cherry-pick` runs
  it for each commit. Reflog shows 8 cherry-picks in a row on this chapter at 10:24.
- Replays run no hook, so the join must run `lint:rules` on the tip. Review of wave 1 found its tip
  red with 11 spec-lock hits (cause not recorded); the join did not stop on them.
- Chapter moved meanwhile by docs only: rebase, stamps still hit. By code: members with changed input rerun, nothing else.

### 3.3 Merged and overlapping steps

- **Join and review overlap.** Tip is pinned after the replay and combination check. Reviewer reads it while the runner does the wiring;
  the wiring commits go into the reviewer's second read.
- **Join and review merge** for a small wave: one or two streams, under about 1,500 changed lines (assumption), no secret, delete or push
  path. Runner replays; the Opus reviewer reads the joined diff; the fixer takes both lists. Reviewer still never fixes.
- **One fixer list.** Red combination check, lint and review findings go to one fixer, then one wave gate.
- **Next wave starts from the pinned tip** when its streams do not touch files with an open important finding. It rebases onto the gated
  tip before its own join.
- **Push once per wave**, after the gate.

## 4. Safety

| Deferral | What can slip, until when | Caught by | Cost of a late catch |
|---|---|---|---|
| clippy from commit to stream end | Lint in an early commit; later commits build on it | Stream-end lint | One turn, same agent. No runtime effect |
| Dependents not linted by the writer | Changed signature breaks a dependent crate | Combination check at join | Compile error with file and line; minutes |
| Rust tests from join to wave gate | Two streams each green, together wrong | Wave gate | Fixer may be gone: fresh context, 10 to 20 min (assumption). Next wave may stand on it, so it rebases |
| `lint:rules` from commit to stream end or join | Raw colour, copied primitive, unused key | Join | Mechanical fix. A copied helper used by later commits costs more |
| cargo-shear, `lint:crates` to the gate | Unused dependency, wrong layer | Combination check does not see it; wave gate does | Wrong layer can mean moving code. Writer who edits a manifest runs `bun run lint:crates` at once |
| Typecheck to stream end | Type error in an early commit | Writer's edit loop, stream end | One turn. Intermediate commits may not build, so `git bisect` is weaker there |
| Go lint, dead code, licences to the gate | As today: they already run at push | Wave gate | Unchanged |
| Push from stamps | Wrong stamp key hides a red | Full mode at each freeze and batch | Search is limited to one phase. Highest risk here, so S1, S4, S5 are conditions |
| Flaky green stamped | Timing test passed once | Batch repeats, tier A 20 times | Same as CI today |

Stays per commit because a later gate cannot see it: spec lock's staged rule. A commit made past the hook still meets every other check
at the gate, once S7 gives the history rules a base.

### Text to change

Owner approved commit as fast gate and push or join as heavy gate. These sentences need a new wording; this plan does not edit them.

| File | Sentence now | Change |
|---|---|---|
| `WORKING_AGREEMENT.md`, Testing | "Per phase: fast checks (typecheck, lint, build) per commit are fine. Implementer runs only own new or changed specs, and any expensive check (end-to-end/UI, real hardware) once near phase end." | "Per commit: hook only. Typecheck, lint and own tests once at stream end. Full gate once per wave, after its fixer." |
| same, Verify | "Hook must pass clean in a normal, non-bypassed commit before a phase or any task counts as done." | Add: "Wave gate is green for the final content; a stamp for that content counts." |
| same, Verify | "Verify with a real check (grep for actual usage, build, count against plan's own numbers), never by trusting subagent's result prose." | Add: "A green stamp for the same content is a real check. Do not run it again." |
| same, Verify | "Failing test, lint finding, typecheck error or any other code-quality/hook check gets fixed on the spot, pre-existing or not." | Add: "The spot is the gate that finds it; findings of one gate go to one fixer." |
| same, Streams | "Landing: once every stream is implemented and independently verified, rebase each onto chapter branch in any order." | Say that verified means the stream-end set; first stream fast-forwards |
| same, Streams | "Pre-commit hook checks whole tree, so a shared checkout fails implementers' commits on each other's half-done edits." | Still true for `conventions`; keep, name that check |
| same, Phase loop | "Phase is done only when planned, implemented and committed. Don't start next phase's plan before then." | No change: overlap in 3.3 is between waves of one phase. Overlap of phases follows the exception in `SPEC.md` |
| same, Code review | "Code review (once a phase or batch is otherwise complete, on request) is one Opus subagent" | Conflicts with review of a pinned tip during wiring. `SPEC.md` allows rolling review for this chapter; a general rule needs the owner |
| `CLAUDE.md`, Phases | "No full run before a push; implementers run targeted checks only." | Say that the wave gate is no full test run: suites stay in CI or batches |

First, second and third row follow from what the owner approved. Merging join and review and starting a wave from an ungated tip are
new: owner decides.

## 5. Changes, ranked by time saved times frequency

s = hook time saved per code commit, 45 to 103 s: old hook 55 s (shortest gaps between real commits: 57 and 69 s) to 113 s (53 plus
60 s recorded), new hook 10 s (assumption). P960 so far: 64 commits with code, so 48 to 110 agent minutes.

| # | Change | Saves | How often | Files | Agent |
|---|---|---|---|---|---|
| 1 | Land hook-speed with S1, S4, S5 | 45 to 103 s | Each code commit, 13 per wave | `lintStamp.ts`, `lint-rules.ts` | hook-speed's Sonnet |
| 2 | Shared stamp store; Rust, Go, typecheck, `lint:dup` as members; push reads them | About 4 min per push, more on repeated gates | Each push, landing, rerun | below | Sonnet, one stream, after 1 |
| 3 | One wave gate after the fixer; combination check at join | 1.4 min net per join; a whole gate of about 4.5 min where landing had its own | Each wave | plans, briefs | Orchestrator; planner for P961 on |
| 4 | Reviewer starts at the pinned tip | 0 to 5 min wall | Each reviewed wave | briefs | Orchestrator |
| 5 | Writer and fixer briefs: no lint per commit | Not recorded: writer's `lint -p` before each commit | Each code commit | briefs | Orchestrator |
| 6 | Fast-forward joins; rebase instead of cherry-pick | Whole join for one-stream waves; one hook per replayed commit | 2 to 3 per phase | briefs | Join runner |
| 7 | Lasting join worktree | At least 23 s per new worktree | Each join | briefs | Join runner |

**Sketch of 2.**

1. `scripts/lintStamp.ts`: `stampDir` returns the shared path; `isFresh` tests for the digest file; `writeStamp` writes JSON by rename; digest
   compared after the run; `installed` by names; new `ignored?: string[]` hashes git-ignored inputs; `log` on red.
2. `scripts/lint-all.ts`: add members `dup`, `typecheck` (with `ignored: ['apps/kira-space/frontend/bindings']`), `go-build`. `rules` stays one
   entry that starts `lint-rules.ts`, which stamps its own members.
3. `scripts/rust-check.sh`: steps stay in the script, callable one by one (`--fmt`, `--crates`, `--lint`, `--tests`, `--generated`). New
   `scripts/rust-gate.ts` lists them as members, one at a time, since cargo locks its target dir. `bun run rust-check` calls it.
   Named crates become part of the command, so a scoped run never vouches for the whole workspace.
4. `scripts/gate.ts`: runs both sets in order; `--status` prints the stamps for the current content and exits 1 when one is missing. Wave
   gate is `build-gate.sh batch bun scripts/gate.ts`. A green whole-workspace stamp also satisfies a scoped request.
5. `.githooks/pre-push`: name check, clean tree and `HEAD` check, then `gate.ts` with the scope from `hook-scope.sh`. The two branches of the
   hook (full, scoped) become one call.
6. `docs/architecture/primitives.md` row "Green-check stamps"; `DEV_ENVIRONMENT.md` hook and `lint:all` sections.
7. Test: one spec with a temporary `KIRA_STAMP_DIR`, since false skips are hard to see. Cases: docs edit keeps Rust stamps; `en.json` edit
   drops `prompts` and Rust; edit during the run writes no stamp; red writes none; second worktree hits; scoped stamp does not satisfy the
   whole; full mode ignores stamps.

**Not to do**

- No warm or background check on a timer, on save or on idle. It loads the box the writers use. Owner refused it.
- No profiling round before this. Recorded numbers decide the order already.
- No per-crate Rust keys, no remote cache, no sccache in this step. Identical repeats go first; revisit if the gate itself stays long.
- No check dropped, no baseline raised, no `--no-verify` as a normal path.
- No stamp from CI, from `--full`, from a red or an interrupted run. No stamps in git.
- No clippy at commit "only for small crates": a second rule nobody can predict.
- No larger commits to save hooks. The hook is cheap now; small commits are what a restart resumes from.
- No whole-tree gate key (2.2).

## 6. Time per wave and phase

Wave model: three parallel streams of 6 code commits, join with 2 code commits, review, fixer with 5, gate, push. Recorded: stream 15 to
25 min, join 12 to 27, review about 10, fixer about 25, `rust-check` 110 s, `lint:all:full` 135 to 175 s. Middle values are used. Waits at the
compile gate and model time vary more than these numbers.

| Step | Before | After | How |
|---|---|---|---|
| Stream, longest | 20 | 10.8 to 16.5 | 6 hooks less, 1 min stream-end set added (assumption) |
| Join | 20 | 15.2 to 17.1 | 2 hooks, `rust-check` and rules out; `check` 23 s and rules once in |
| Review, added wall time | 10 | 5 to 10 | Overlap with wiring |
| Fixer | 25 | 16.5 to 21.3 | 5 hooks less |
| Gate after fixes | 4.5 | 4.5 | Same work, now the only one |
| Push | 4 | 0.3 | Stamps. Recorded parts of the full path add up to 3 min; `go build` is assumed. Full path runs when `scripts/` is in the range |
| **Wave** | **83.5 min** | **52 to 70 min** | **14 to 31 min, 17 to 37% less** |

- Hook-speed alone gives 10 to 22 of the 14 to 31 min. This plan adds about 4 to 9.
- Phase of four waves like P960: 5.6 h becomes 3.5 to 4.6 h. Planning and heavy batches are outside this.
- Full-mode run at the freeze costs about 4 to 5 min once per phase. It is what makes stamps acceptable.
- Rest of a wave is agents writing, wiring and reading. No check change shortens that. After this, more overlap between streams is
  the next lever, not fewer checks.

## Order of work

1. hook-speed: S1, S4, S5, then land by fast-forward without its demo commit.
2. Briefs of section 3 for the next wave: needs no code. Working-agreement wording in the same commit, once the owner agrees.
3. One Sonnet stream: sketch of 2, with S2, S3, S6 and 2.3. S7 by the harness owner in its own commit.
4. First freeze after it runs the gate in full mode. A red there that a stamp had called green is a key bug: fix the key, not the code only.
