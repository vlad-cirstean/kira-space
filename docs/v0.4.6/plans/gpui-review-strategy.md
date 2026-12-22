# Agent review for the GPUI migration

Status: adopted by owner 2026-12-22. Section 8 edits applied to plan and `SPEC.md`. P957 predates it; no change to P957.

Question: how to review a migration this big, and are the tests enough? Read-only analysis at `aa09d597b`; no plan, `SPEC.md` or
code changed. Labels: counted, measured, source (read in code or docs), estimate, not tested. M1 to M13 are P957 to P969.

**Answer: tests alone are not enough, and one review at the end comes too late.** Protect the specs first, because they judge
everything after. Then review in small packets while the waves run, deepest where a miss costs most. Add no heavy test run.

## 1. What the evidence says

**Review finds what green suites leave.** Two samples of old findings files, read from git. One category per finding, my own
sorting; the frontend one sorted by title only.

| Sample | Findings | Behaviour | Security | Duplication, layering | Performance | Weak test or guard | Other |
|---|---|---|---|---|---|---|---|
| Recent: 11 rounds, v0.3.40 to v0.4.5, mostly backend | 85 | 37 | 11 | 12 | 5 | 4 | 16 |
| Frontend: v2.0 P168 parts 10 and 21, P170 studio and shared | 62 | 47 | 3 | 1 | 4 | 4 | 3 |

- Frontend is the closer match to this work. 47 of 62 are behaviour. About 28 of 62 concern a call that fails, answers late or is sent twice:
  a dialog stuck in "saving", a double insert, a stale list closing a new workspace.
- Limits: the samples do not show whether a full CI run came before each round, and nobody counted what specs caught first.

**Fixers add defects.** v0.3.40 round 2: both important findings came from round 1 fixes. v0.4.0 rounds 2 and 3 and P170 found more.

**Checks get weakened here too**, without bad intent. v0.3.35 lowered a guard threshold to pass. v0.3.37 raised a budget line.
v0.3.38 and v0.4.5 had assertions on elements that no longer existed. v1.9 found a test that passed off a forever-loading host.

**Review is fast.** 11 recent rounds: about 6 to 17 min each, up to 442 files; fixes 6 to 58 min (measured from commit times, so rough).
Reviewers sample at that speed. P168 split 370k lines into about 20 chunks, because 37k lines was too much for one reader.

## 2. What the specs can and cannot show

**Can:** what appears, its text, state and order, and geometry, for the paths written down. Same spec on two drivers is strong
parity evidence. Budget to run it: about 2 min for tier A (estimate).

**Cannot, for reasons in this repo:**

| Hole | Evidence | Closed by |
|---|---|---|
| Wrong call arguments pass | `mockRuntime.ts`: one snapshot on a channel answers any arguments. Only 216 of 429 spec files name a call-log helper (counted, regex) | Call trace compare, section 4 |
| Nothing drawn passes | About 1,627 negative matchers among 10,838 `expect` calls (counted, regex): "count 0", "not visible" | Blank-app run, section 4 |
| Mark lies about the screen | PoC `hook.rs`: `text` and `color` come from the `Node` the view passes in. Only the box comes from the frame. The plan promises both from the element | M3 harness review; tier B |
| Late, reordered and failed answers | Driver answers all open calls until none is left. Order is tidy unless a spec holds a call | Packet review |
| Real transport | Mocks replace the sidecar. `e2e-real` has 8 specs | M2 test of 60 methods; packet review of `kira-backend` |
| Leaks, growth, idle work | No assertion. P168 found an animation loop that never stopped | Packet review, M8 benches |
| Behaviour with no spec | By definition | Packet review, Vue source read first |

**How an agent can turn a spec green without the feature:** drop or loosen an assertion; skip; edit a fixture; branch on the driver
in a spec; add a timeout or force flag in the driver; mark text by hand; match a test id or fixture value in app code; add test-only
code paths; leave a spec in `gpui-pending.json`. Pressure is highest in M5, M6 and M9. Six agents share one goal there: green.

Today `lint:skips` catches skips, but not `.rs` files. No script compares assertions (checked `scripts/`: none).

## 3. Options

Base: 178,611 web lines to port by hand (191,465 less 12,854 generated). Assumed: 10 tokens per line, a packet of 6,000 web lines,
so about 30 packets. A packet is 90k to 120k tokens to read once, 200k to 400k with tool turns. All costs are estimates.

| Option | Agent time | Tokens | Extra heavy runs | Wall time | Verdict |
|---|---|---|---|---|---|
| Tests only | 0 | 0 | 0 | 0 | No. Section 2 holes stay open; owner does not read code either |
| End only, one reviewer (plan today) | 3 to 5 h | 1 to 2M | H6 | 3 to 5 h | No. About 100k to 190k Rust lines; one reader samples a few percent. Web suite is gone |
| End only, 20 to 30 chunks | 15 to 25 h | 6 to 12M | 1 to 3 | 6 to 10 h, all on the critical path | No. Same mistake sits in 6 streams by then |
| Per phase | 10 to 20 h | 6 to 12M | 0 to 3 | 1 to 2 h wait after each phase | No. Late, and it blocks |
| Per stream, at landing | 10 to 20 h | 6 to 12M | 0 | Low | Close. Stream of 18,988 lines is over one reader's limit |
| **Rolling packets, tiered by risk** | 10 to 20 h | 6 to 12M | 0 | Near 0, section 6 | **Yes** |
| Spec lock and guards | 3 to 5 h once | under 1M | 0 | About 0.5 h | **Yes, first.** Cheapest per hole closed |
| Second model for every packet | doubles | doubles | 0 | More queue | No. v1.5 tried another model once; history has no count that it found more |
| Full mutation testing | Days of CPU | low | 0 | High | No. P151: 5,663 s for TS unit tests alone; owner dropped it, P785 removed it. `cargo-mutants` exists, not run |
| **Seeded breaks**, 3 per packet by hand | 5 to 10 min each packet | low | 0 | In packet time | **Yes.** Precedent: P955 and v1.9 P114 broke code to prove the test fails |

## 4. Mechanical guards, early

Goal: no reviewer spends time on what a script decides. "Exists" means in this repo.

| Guard | Tool | State | When |
|---|---|---|---|
| Specs locked after H1 | New `spec-lock` check. File hashes of `tests/ui`, `tests/contract`, driver and `parts.ts` against the H1 commit; each change needs a row with a reason | To build, small. Only the harness owner may add rows | End of M3 |
| Conversion lost nothing | New one-off compare before and after codemod: test titles, `expect` count, matcher names, expected literals | To build on `@babel/parser` (in tree, source: plan). Reviewer reads only the differences | M3 step 1 |
| Blank app | Run tier A against a host that draws nothing. Every test must fail; each pass is a vacuous test | Host flag to build. About 2 min | End of M3 |
| Call trace | Web run in H1 saves per test the set of channel plus arguments. GPUI run reports missing or different ones | Idea, not tested. Try on the two M1 specs. Drop it when over 5% of tests differ for harmless reasons | M3 |
| No skips in Rust | `scripts/checks/skips.ts`: add `.rs`, `#[ignore]`, `todo!`, `unimplemented!` | Script exists, `.rs` missing (source) | M2 |
| No test code in views | `scripts/check-conventions.ts` rule: hook features and test ids only inside `kira-ui::mark` and the test host; no driver name in a spec | Script exists, rule to add | M2 |
| Pending list shrinks | `scripts/checks/ratchet.ts` | Exists, reusable. Set `strictNew` | M3 |
| Copied code | `jscpd` 5.4.3 `--format rust` | Exists. Rust works (run on two copies of one file). `.jscpd.json` and pre-push skip `.rs` | M2 |
| Hand-rolled copies | `scripts/dedup/families.ts` | Exists, `.rs` missing | M2, rows as `kira-ui` lands |
| Slice to slice, sidecar private, views without `Backend` | `cargo metadata` check | To build; already planned | M2 |
| Swallowed errors, panics | `clippy`: `unwrap_used`, `expect_used`, `let_underscore_must_use` | Tool installed. Lint names from docs, not run | M2 |
| Unused dependencies, licences | `cargo-machete` or `cargo-shear`; `cargo-deny` or own metadata script | All on crates.io; not run, own licences not checked | M2 |
| Rust changes reach the hooks | `scripts/hook-scope.sh` | Exists, does not know `Cargo.*` | M2 |
| Generated types match Go | `genwire` diff | Planned | M2 |

## 5. Recommendation: lock the specs, then review in rolling packets

**Step A. Spec lock, M3.** Most important review of the chapter.

1. One Opus reviewer reads driver, test host, `parts.ts`, codemod and fixture carrier in full, while step 2 converts specs.
2. Questions: does mark text come from the drawn element? Does a click hit-test, and fail when covered or disabled? Does
   `toBeVisible` see clipping? Does a missing mock fail the test? Does a panic or logged error fail it? Can `settle` hide a wait bug?
3. After step 2: read the conversion differences, blank-app passes and the 91 web-only fates. Not all 429 files.
4. Fix, run H1, lock. From then on, one harness owner agent changes specs or driver, in its own commit with a reason. A slice agent
   that thinks a spec is wrong writes it down and goes on. It never edits the spec.

**Step B. Foundation, M2 and M4.** Full read of `kira-backend`, `kira-query`, `kira-core`, `kira-ui` before the freeze. Blocking,
because six streams build on it.

**Step C. Rolling packets, M5 to M7.**

- **Packet:** 2 to 4 finished slices, at most 6,000 web lines. Writer commits, appends one line to the stream's review file with base and
  tip commit, and goes on. It does not wait.
- **First packet of each stream is one slice.** Repeated mistakes show early.
- **Who:** fresh Opus reviewer per packet, own read-only worktree at the pinned tip, never the writer. One reviewer runs beside the
  six writers. A writer slot that frees up becomes a second one. Never more than two.
- **Tier:**

| Tier | Areas | Depth |
|---|---|---|
| High, about 96,000 web lines | Foundation; grid, editor, terminal, git state; API client; connections and masks; approvals and settings; anything that deletes, pushes, runs or reveals a secret | Whole packet, Rust and Vue |
| Normal, about 82,000 | All other screens | State, calls and events in full; view code by sample |

- **Procedure:** 1. Read the Vue source, list its behaviours. 2. Only then read the Rust and tick them off. 3. Ask the checklist.
  4. Make 3 breaks in a scratch copy and run that area's tier A specs. A break that stays green is a finding. 5. Commit findings.
- **Checklist:**
  1. Call fails: message shown, button usable again, retry works?
  2. Call answers late, twice or out of order; screen closed meanwhile?
  3. Double click and Enter twice: sent once?
  4. Event arrives before the subscription, or while hidden?
  5. Subscriptions, timers and tasks dropped with the view?
  6. Focus, Escape, keyboard path, return of focus?
  7. Empty, very long, 10,000 rows, null, non-ASCII?
  8. Secret in a log, clipboard or state after close? Confirmation before a destructive act, target named?
  9. Code that knows it is under test?
  10. Exists already in `primitives.md`, `kira-ui` or `gpui-component`? `codegraph_explore` is mandatory here.
- **Not reported:** formatting, naming taste, anything a guard decides, look (M8), old Vue bugs. Old bugs go on one list.

**Step D. Parity, M9.** One reviewer takes what packets skipped or sampled, plus all harness changes since the lock. Before M11: web
suite still runs then, so a doubt can be settled by running both.

**Step E. M13 becomes a delta round.** Scope: every fix commit since its packet, M8 to M12, duplication across crates. Not the whole
migration again. Then H6.

**Who fixes.** Writer of the slice, at its next slice boundary: it still has the context. If it is gone, a fresh Sonnet. Frozen
crates: their owner agent. Reviewer never fixes. Fixes run only their own tier A specs and ride the next planned heavy batch.

**Severity and stop rules.**

- Important: wrong or lost data, security, broken flow, stuck screen, weakened check. Must be closed before the phase's heavy batch.
- Minor: fixed in the same pass when small, otherwise one list for M13.
- Reviewer re-reads the fix diff of important findings, once. New important finding: one more fix and read, then it goes to M13.
- 4 or more important findings in a packet: next packet of that stream is read in full. Same mistake in two streams: one
  message to all writers, and a guard where a pattern can express it.
- Queue over 3 packets: normal-tier packets get checklist 1 to 5 and the breaks only, marked "sampled". M9 picks them up.
- Reviewer finds nothing: says so. No target number of findings.

**Records.** `plans/review-<phase>-<stream>.md`, one file per stream, so streams never conflict. Per packet: base, tip, tier, files read,
files sampled. Per finding: place, scenario, severity, state (open, fixed with commit, refused with reason). Committed before a fix
starts. A new session continues from these files and the git log. M13 deletes them once closed.

## 6. Why it does not slow the waves

- Reviewers read; only the breaks need cargo. Writers never wait for a packet.
- Load: about 16 high packets at 40 min and 14 at 20 min, 15 h (estimate; range 10 to 20). Writing M4 to M6 takes 12 to 23 h of wall time.
  One to two reviewers keep up.
- Streams are uneven. In M5 and M6, 6 slots times the longest stream leaves room for about 41,600 web lines, or 12 to 24 agent hours
  (calculated from the plan). Reviews fit there. The plan also wants early finishers to start M6 slices; that uses part of it.
- Wall time (estimate): plus 0.5 h for the lock, 0.5 to 1 h for the foundation, 1 to 2 h for fixes. Minus 2 to 3 h in M13. Net: minus 1 to
  plus 1.5 h on 27 to 48 h.
- Heavy runs stay at six planned, all on this box. Fewer red rounds are plausible, not proven.
- One 4-core box: writers and reviewers queue on one shared cargo target directory (plan section 7). Seeded breaks do not
  run beside a heavy batch. Writer count drops only when build queueing is measured to be the bottleneck.

## 7. What this does not catch

- Real Mac feel: frame rate, IME, dead keys, trackpad, keychain. Owner check only.
- Small look differences outside the roughly 40 compared screens.
- Behaviour that no spec holds and the reviewer also overlooks, most likely in sampled view code.
- Bugs copied from the old UI, bugs in `gpui` or `gpui-component`, defects in the unchanged Go backend.
- Errors shared by writer and reviewer: both are the same model family.

## 8. Exact edits (applied)

Plan `gpui-migration-plan.md`:

| Place | Edit |
|---|---|
| 4.6, after "Names" | Add: "Mark text, colour and state come from the drawn element; a view cannot pass them. A click hit-tests and fails on a covered or disabled target. Panic, logged error or missing mock fails the test." |
| 4.6, after "Not ported yet" | Add: "**Spec lock.** After H1 only the harness owner changes specs, fixtures, driver or `parts.ts`, with a reason in the lock file. No spec names a driver." |
| 4.8, `lint:dup` row | Replace "jscpd support to verify" with "jscpd 5.4.3 reads Rust; config and pre-push need `.rs`" |
| 4.8, guard table | Add rows from section 4: skips, test code in views, hook scope (M2); spec lock, conversion compare, blank app, call trace (M3) |
| 5, phase table | M13 goal: "Delta review and fixes"; hours 2 to 3 |
| 5.3 | Add to gate: "review of `kira-backend` and `genwire` closed" |
| 5.4 | Add step 3: "Harness review, conversion differences, blank-app run, fates of the 91. Then H1, then lock" |
| 5.5 | Add before the freeze: "Full review of `kira-query`, `kira-core`, `kira-ui` closed" |
| 5.6, slice loop | After "commit": "every 2 to 4 slices append a packet line to the review file and go on. Fix open findings at the next slice boundary" |
| 5.8, M9 | Add: "Review of sampled and skipped packets and all harness changes since the lock" |
| 5.8, M13 | Replace with: "one delta round: fix commits since their packet, M8 to M12, duplication across crates" |
| 6, "Phase done" row | Add condition: "no important finding open" |
| 7, M5 and M6 row | Note: "plus one reviewer, two when a writer slot is free; it runs cargo only for seeded breaks" |
| 9, marks risk | Add: "reviewed in M3, blank-app run, 3 seeded breaks per packet" |
| 10 | Add decision 20: "Review runs in rolling packets per `gpui-review-strategy.md`; specs are locked after H1" |

`SPEC.md` rows, text to append:

- P958: "Rust guards of the review strategy, section 4. `kira-backend` reviewed."
- P959: "Harness review, conversion compare, blank-app run, spec lock after H1."
- P960: "Full review before the freeze."
- P961, P962, P963: "Rolling packet review; no important finding open at the heavy batch" (P963: "at phase end").
- P965: "Review of sampled packets."
- P969: replace "one round" with "one delta round".

`WORKING_AGREEMENT.md` says one reviewer, whole diff, one base, after the last phase. This departs from it for this chapter only.
Owner adopted it on 2026-12-22; the file itself needs no edit.
