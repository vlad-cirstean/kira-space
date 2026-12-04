# v0.3.30

Chapter v0.3.30, branch `chapter/v0.3.30`, tag `v0.3.30`. First phase `P806` (highest phase: `P805`,
chapter v0.3.29 close). Starts from `main` at v0.3.29 (`28c33d055`).

Owner request 2026-12-04. Phases run in table order unless the owner batches them.

| # | Phase | Status |
|---|-------|--------|
| P806 | Fix the failing Pages workflow: `.github/workflows/pages.yml` build job has failed on every push to main since v0.3.28 (runs on `6ac7150bd` and `28c33d055`; last green `4a9850e9f`). Log cause: screenshot spec `apps/kira-space/tests/.../space-files.shot.ts` ("task files window screenshots") fails at `expect(consoleErrors).toEqual([])` (line ~214), so the site screenshots step aborts and `deploy` is skipped. Find the console error, root-cause it in app code (or the spec's fixture) rather than loosening the assertion, verify with the screenshot run locally, confirm the Pages workflow goes green after merge. Also check whether other `*.shot.ts` specs can fail the same way | Done |
| P807 | Duplication audit toolkit and ranked ledger: owner suspects the same functionality is reimplemented in many places (about 487k non-test lines: Go about 256k, TS about 130k, Vue about 101k; plus about 328k test lines). Build a reliable, repeatable, whole-repo audit, not an ad-hoc read: (a) baseline LOC report by area separating production, tests, generated, SQL, comments (reuse the P804 measurement tooling idea, keep it as a committed script); (b) deterministic clone detection over Go, TS and Vue (token/AST based, e.g. jscpd and a Go clone detector; open-source tools only by the licence rule) producing a list ranked by duplicated lines; (c) call-graph/callee-set similarity from the CodeGraph index to find functions that do the same work with different code; (d) checklist of concern families (debounce/timers, retry/backoff, pagination cursors, ID generation, error mapping, JSON/path/glob/quote/escape helpers, process spawn, caches/LRU, event bus, polling loops, file watching, tree/list virtualization, dialogs/forms/validation, clipboard, date/size formatting, truncation, SQL identifier quoting, diff/patch handling) with a targeted query per family counting implementations; (e) dead code (knip, Go `deadcode`) and hand-rolled code a dependency, stdlib or VueUse already provides; (f) exemption list for parallelism that is by design (per-database adapters and their conformance suites); (g) every candidate adjudicated in bounded shards by Opus agents with an adversarial refute step, written to a committed ledger under `plans/` (cluster, locations, merge design, net LOC saved, risk, confidence) so it resumes after interruption; (h) ratchet guard so duplication cannot regress. Output: the toolkit, the ranked ledger, proposed follow-up dedupe phases; no refactoring in this phase | Not done |

### P806 Result

Done. Root cause: fixture miss. `space-files.shot.ts` mounted `AdeFileViewer`, whose inline blame (v0.3.28) calls `IPC.adeTaskFileBlame`; no snapshot, so `mockRuntime` answered 422 `E_FIXTURE_MISS` and `consoleErrors` caught it. Fix: add the blame snapshot from the committed `TaskFileBlame#committed` contract with story values (`Ana`, task title, 2h old), wait for `.kira-blame-inline` before `shoot()`. `consoleErrors` assertion untouched. No other shot mounts task-kind blame.

Verified locally (WebKit via playwright): failure reproduced first (422 at `capture.ts:214`); fixed spec passed twice, output webp byte-identical (`cmp`); annotation on line 1, unclipped; `bun run screenshots` 56 passed; `site:shots:fill` (no fallback) and `site:build` exit 0; `typecheck:tests` and `lint` clean.

Not confirmed: Pages green. Runs on `main` after merge; check with the `gh api` calls in `plans/P806.md` "After merge".
