# Working agreement

@docs/WORKING_AGREEMENT.md

General rules live in `docs/WORKING_AGREEMENT.md`, imported above. Rules below are kira-space only.

## Locations

- Architecture docs: `docs/ARCHITECTURE.md` (index, one line per topic file) and topic files in
  `docs/architecture/` (one per subsystem; shared primitives `primitives.md`, CLI credentials
  `cli-credentials.md`, known open items `known-open-items.md`). Dev-environment doc:
  `docs/DEV_ENVIRONMENT.md`.
- Shared-primitives table: `docs/architecture/primitives.md`. Guard family list:
  `scripts/dedup/families.ts`. Call-graph search: `codegraph_explore`.
- `SPEC.md` and `plans/`: open chapter's `docs/v<ch>/SPEC.md` and `docs/v<ch>/plans/`. Between
  chapters no `docs/v*/` exists. Open next chapter with `docs/v<new>/SPEC.md` (intro: first `P` is
  highest plus one, branch `chapter/v<new>`) and `plans/`.
- Data a test or script reads at runtime never lives under `docs/v*/`; it goes in its reader's
  `testdata/`. Move any found first, own phase.

## Chapters, branches, phase numbers

- Branch `chapter/v<version>`, tag `v<version>`. User names version at chapter start; otherwise take
  latest tag and add 1 to its patch. Work and push only on chapter branch, never a `claude/*` session
  branch: `.githooks/pre-push` refuses any branch but `main` and `chapter/v<semver>`. Merged PR tags
  and releases itself (`docs/PACKAGING.md` §7).
- Phases use `P<n>`: one running sequence across whole repo, not per chapter (v1.6 topped out at
  `P70`; v1.8 starts at `P71`, v1.9 at `P96`, v2.0 at `P126`, v2.1 at `P185`, v2.2 at `P210`, v2.5 at
  `P271`, v2.6 at `P294`). Before opening a chapter, read highest `P` in newest history file (last
  entry of `docs/HISTORY.md` index) and in open chapter's `SPEC.md`, if one exists, and continue from
  there. v1.5's `C` and v1.7's `M` lettering
  predate this rule and stay as shipped, never renumbered.
- Full test runs (Go, typecheck, lint, site and package tests, flow tests, UI suites) run only in CI.
  No full run before a push; implementers run targeted checks only.
- Phase check: `bun run check:phase <phase start commit>`, at each phase end, green before the row is
  marked Done. It runs what the git hooks leave out (`docs/architecture/check-pipeline.md`).

## Minor bumps drop legacy code

Installs step one minor at a time and land on each minor's last patch (`docs/architecture/process-model.md` bullet
"Updates step one minor at a time"), so migration and backward-compat code covers only the previous minor's last patch
to this minor, and every patch of this minor keeps it. On a
minor bump, drop every path from older minors. Never keep legacy code across a minor bump.

## Closing a chapter

Chapter's last phase closes it by hand. Its Sonnet implementer writes the close itself, never with
a tool.

1. In the commit before the fold, mark the row Done and write its Result in `SPEC.md`, so its entry
   folds closed.
2. Append the `<!-- chapter <ch> -->` block to a history file, copying the previous chapter block's
   format: header `Source: docs/<ch>/ at <commit>. N phases.` with the true row count, then one
   `### <ch> <id> (Done)` heading per `SPEC.md` row in table order, distilled from each row's Result.
   Fix links to the chapter by hand. Placement rules (detail and example: `docs/HISTORY.md`), no user
   request needed:
   - Limit: 1,500 lines per file in `docs/history/`.
   - Newest file = highest number in `docs/history/` = last index entry.
   - Count its lines. If appending your block keeps it at or under 1,500, append there.
   - Otherwise create `NN-<first chapter in file>.md` (next number), put the block there, add its
     index entry with chapter range.
   - A block never splits across files. A single block over 1,500 lines sits alone in its file.
   - Never move existing blocks between files.
   - Update the chapter range of the index entry you touched.

   Commit.
3. `git rm -r docs/<ch>/`. Commit.
4. Push, then open the PR from `chapter/v<version>` to `main` (command in `docs/DEV_ENVIRONMENT.md`).
   It auto-merges once CI passes. Opening the PR is part of closing, unless changes are still pending
   (uncommitted, unpushed or unfinished work). Then report them and hold the PR.

Hand-writing the close entry is the standard close; any other edit to `docs/HISTORY.md` or
`docs/history/` stays forbidden.

PR CI:

- After opening PR, subscribe (`subscribe_pr_activity`) and watch it. UI and visual failures in CI
  are expected.
- Per CI run: wait for whole run to finish, collect every failing check, reproduce and fix all of
  them on chapter branch, rerun them, push once. New run fails: repeat until CI is green and PR
  merges. Never push after an isolated fix. Never skip, disable or quarantine a test to get green.
- Chapter started from another chapter's branch rebases onto `main` before its PR opens. If previous
  chapter's PR has not merged, even after trying to fix its CI, do not open dependent PR. Continue
  with next chapters, finish every other step (suite run, reviews, close, push), report PR as held.

## Frontend

Desktop (`apps/kira-space-gpui`):

- Views build from `kira-ui`. A missing control is added there with a gallery section, never in a
  slice.
- A slice registers through `Slice`. It never depends on another slice; slices talk through
  `Actions`.
- Reads go through `kira-query`, shared state lives in one store per concern. A view never calls the
  backend.
- User text goes through `kira-i18n`. Each control and text carries its mark.
- A new widget need goes to `gpui-component` or `gpui-base` first. Declining names the requirement.

Phone (`apps/kira-space/frontend/mobile` and the packages it loads):

- Lean on shadcn-vue, Tailwind CSS, VueUse, Pinia, TanStack Query; never hand-roll an equivalent.
  Every planning pass adapts its design to them, whether or not spec row says so. Decline one only
  against a real requirement it cannot meet, and name that requirement.
- New UI styles with Tailwind utility classes, not a scoped `<style>` block. Component primitives
  come from shadcn-vue, browser composables from VueUse, shared client state from Pinia, server
  state from TanStack Query.
- Every Vue component is `<script setup lang="ts">`. Composition API only: no Options API, no
  `defineComponent`, no second plain `<script>` block.
- One Pinia store, one concern. Store owns a single subsystem's state, never a grab-bag app-wide
  store. Split one that grows a second concern instead of widening it.

## Tests

- New feature tests behave like a full e2e, split at IPC boundary: same scenario runs once on
  backend (flow test, assert result) and once on frontend (UI spec, assert same result). Together
  they prove the feature end to end; each half stays easy to validate. Applies to every new feature.
  Desktop UI specs run on the GPUI test host, phone specs on Playwright. What cannot be split is a
  real-window spec in `apps/kira-space-gpui/specs/`.
- Adapter conformance suites (`apps/kira-space/internal/adapters/*/*_test.go`) are exempt from
  unit-test bar. They are sole successor to deleted `packages/db-fixtures/*.spec.ts`; nothing else
  exercises a Go adapter capability by capability. Keep per-capability coverage even where it reads
  like a CRUD round-trip; prune only genuine duplication.
- Real-container adapter tests split into two suites by design. *General* suite runs in normal
  dev/CI loop: basic per-adapter connectivity sanity, not full permutation matrix. *Complete* suite
  runs only on demand and in CI: full auth/config permutation matrix per adapter (root vs.
  least-privilege user, with/without password, with/without database-equivalent field) plus
  error-handling verification. Extend complete suite's own harness (`Scenario`/`Requires` seam) for
  new functional coverage (load/write/delete/filter/DDL, per adapter), never a parallel mechanism.
- Real `claude` tests are opt-in and cost tokens. After changing Claude integration code, run
  matching row of `docs/DEV_ENVIRONMENT.md` "Real `claude` tests" (`bun run test:claude*`). They live
  in nested Go modules under `apps/*/tests/claude/`. Never wire them into hooks or CI. Run on this
  machine; verify auth with the probe in DEV_ENVIRONMENT, never assume no login.

## CLI credentials

Never touch a credential a driven CLI owns (gh, az, acli, …): no token commands, no key or token
reads, no auth headers. Run the CLI, read its output. Reading non-secret config (host, docker context
`meta.json`) is fine. Key or token material may be read only by the CLI's own library, never Kira
code. Facts and guard G5 scope: `docs/architecture/cli-credentials.md`.

## CodeGraph

Code navigation goes through [CodeGraph](https://github.com/colbymchenry/codegraph) (symbol index,
call graphs, blast radius), registered as MCP server via committed `.mcp.json`. Use the MCP tools,
not the `codegraph` CLI.

- Mandatory for discovery: whenever a subagent finds or understands something it doesn't already
  know (Opus plan, reuse search, duplication/bug audit, tracing callers or blast radius before a
  structural decision). Read injected context before opening whole files; call
  `codegraph_explore` before Read/Grep for any symbol/call-graph/blast-radius question in that work.
- Not required for a subagent executing an already-named fix (exact file:line and concrete change
  from a committed plan or findings doc): nothing left to discover, and `Edit` needs its own prior
  `Read` anyway.
- CLAUDE.md on disk does not make a subagent follow this. Every discovery subagent's prompt (Opus
  planner, audit agent, reviewer) restates the requirement explicitly, including the reuse search
  order in "Shared primitives". Plan cites the hits.
- Before accepting a plan or audit's findings, orchestrating session greps that subagent's tool-call
  log for real `codegraph_explore` calls; prose claims don't count. Loading via
  `ToolSearch` without calling doesn't count. Discovery subagent that skipped it goes back to redo
  the lookup.
- Tools aren't in default tool list. Call `ToolSearch` for `"codegraph"` first; it loads
  `codegraph_explore` by name. Never fall back to CLI because it's not visible yet.
- Automatic: `UserPromptSubmit` hook (`codegraph prompt-hook`) injects matching symbols as
  `<codegraph_context>` on every message. Read it before searching files.
- Explicit: `codegraph_explore` answers most code questions in one call: relevant symbols' source
  plus call paths between them, including dynamic-dispatch hops grep can't follow.
- `scripts/codegraph-setup.sh` installs the `codegraph` binary and builds/syncs index once per
  worktree, before a Claude session is spawned into it (not a session hook; setup in
  `docs/DEV_ENVIRONMENT.md`). That is build tooling, not navigation.

## Shared primitives

`docs/architecture/primitives.md` lists shared seams to extend, never reimplement: functionality,
owning package or library, guard family in `scripts/dedup/families.ts`, when to extend.

- Reuse search, per planned feature and per planned helper, in order: read `primitives.md`; run
  `codegraph_explore` on the need and on each matching owner; check `families.ts` for a guard
  covering the pattern. Plan cites what it found.
- A hit covering part of the need: extend or modularise its owner, never build parallel
  (`docs/WORKING_AGREEMENT.md` reuse-search bullets).
- A commit that adds a shared seam adds its `primitives.md` row, and its `families.ts` entry where
  a pattern can express a hand-rolled copy, in the same commit.
- `bun site/scripts/check-docs.ts` (`lint:rules`, `check:phase`
  and CI) fails on a row whose owner path,
  package or library is gone, an unknown family id, or a `families.ts` family with a library or
  owner path and no row.

## rtk

- `PreToolUse` hook in `.claude/settings.json` rewrites Bash commands through rtk-oss (Apache-2.0);
  output arrives filtered. Setup: `docs/DEV_ENVIRONMENT.md`.
- Raw output where every line counts: code review diffs, verifying a subagent's claim, a failure the
  filtered output does not explain. Run `rtk bypass <cmd>`. Count with `grep -c` or `| wc -l`, never
  by reading a listing (rtk caps it per file).
- Reviewer and verifier prompts restate the bypass rule; CLAUDE.md on disk does not make a subagent
  follow it.
- Never `rtk init`, `rtk telemetry enable`, `rtk llm-proxy`, `rtk-proxy`, or the default (BUSL) `rtk`.
