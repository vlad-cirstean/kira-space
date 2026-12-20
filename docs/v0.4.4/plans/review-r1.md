# v0.4.4 code review, round 1

Base: b62576ac6
Tip: e84e8fc1f

Scope: full diff base..tip (358 files, 67 commits), plus one-hop callers of changed Go and TS symbols.
Discovery through `codegraph_explore`, `docs/architecture/primitives.md`, `scripts/dedup/families.ts`.

Counts: 1 medium, 6 low.

## Review window agent handoff

### 1. Orchestrator started inside a review window dies with the window (medium, dims 1 and 2)

File: `apps/kira-space/internal/bridge/reviewagent.go:152` (`ReviewAgents.Closing`).

What is wrong: `Closing` treats a window as a review window only when `homes[key] != ""`. Only `Out`
(reviewagent.go:104) sets `homes`, i.e. only when the orchestrator moved in from the main window.
`AdeReviewAgentPane.vue` offers a Start button when no orchestrator runs (`AdeOrchestratorStart`);
an agent started there is owned by the review window from birth and has no `homes` entry. On close,
`review` is false and `pending` is empty, so nothing is unowned. `Registry.CloseWindow`
(`internal/terminal/session.go`) then kills every session the window owns with `CauseWindow`.

Failure scenario: user opens a review window on a task with no orchestrator, clicks Start, works,
closes the window before the frontend flush (`useAgentReturn` via `beforeWindowFlushed`) completes,
or the flush times out / `prepareTerminalMove` errors. The orchestrator PTY is killed instead of
going back to the main window or waiting unowned. The same holds for any agent terminal the review
window owns without a `homes` entry.

Fix direction: make `Closing` recognise a review window independent of `homes` (a set of review
window keys registered when `OpenReviewWindow` opens one, or a `ReviewWindowTarget` lookup), and
Unown its agent sessions; reown to the main window when live. Alternative: record the main window
as home when an agent starts in a review window.

## Worktree prepare approval

### 2. Concurrent `worktree.prepare` call reports `failed` instead of `waiting` (low, dim 2)

File: `apps/kira-space/internal/ade/worktreeprepare.go:276-287` (`askPrepare`), mapped at :122
(`gateScripts`).

What is wrong: `planPrepare` checks for an open request under the task lock, but `askPrepare` opens
the request after the lock is released. Two concurrent calls on the same task both pass the check.
The second hits `maxOpenPrepareRequests = 1` in `openAgentRequest` and returns `requestAbandoned`
with "A worktree.prepare request is already waiting...". `gateScripts` maps every non-denied,
non-approved verdict to `StatusFailed`.

Failure scenario: orchestrator and a step agent (or a retried MCP call) ask at once. One gets
`waiting`, the other `failed` with a message saying it is waiting. The agent reads `failed`, may
give up or report an error while the approval is still open. The sequential path (:67) correctly
answers `StatusWaiting`.

Fix direction: return a distinct verdict for "cap hit" from `askPrepare` and map it to
`StatusWaiting` with the same message as :67.

## Branch temp flag

### 3. Migration 0150 backfill marks adopted draft rows temp, live rule does not (low, dim 2)

Files: `apps/kira-space/internal/storage/migrations/0150_p943_branch_temp.sql`;
`apps/kira-space/internal/ade/reconcile.go:418-432` (`adoptDraftRow`), :448 (`addAdoptedRow`).

What is wrong: backfill sets `temp = 1` for every live `origin='agent'` row with an earlier live row
in the same task and repo. Live code sets `Temp` only in `addAdoptedRow`. `adoptDraftRow` turns a
draft into `origin=agent` without setting `Temp`. So a draft adopted before the upgrade, sitting
after another row in its repo, comes out folded; the same adoption after the upgrade does not.

Failure scenario: user upgrades; a task with main row plus adopted draft row now folds the draft row
into the temp fold, unlike the same task created after upgrade. Cosmetic, user can unflag it
(`SetBranchTemp`), but the two rules disagree.

Fix direction: align: either backfill excludes rows that were drafts (no distinguishing column, so
probably accept and document), or `adoptDraftRow` applies the same rule as `addAdoptedRow`. Pick
one rule and use it in both places.

## Rebase removal leftovers

### 4. Rebase-in-progress refusal tells user to abort with no Abort in UI (low, dim 1)

File: `apps/kira-space/internal/ade/rebase.go:329`; tag `rebaseInProgress`
(`frontend/src/ade/v2/board/actions.ts:329`).

What is wrong: Abort rebase was removed end to end, but the blocker still reads
"a %s is in progress in %s: abort it first". The `rebaseInProgress` tag has no action and its
tooltip says only "A rebase was left unfinished in this worktree".

Failure scenario: user hits Rebase or Change base, gets "abort it first", finds no abort control
anywhere in the app.

Fix direction: name the exit in both texts: ask the orchestrator, or run `git rebase --abort` (or
`--abort` of the named op) in the worktree.

### 5. Stale mask keys in flow test (low, dim 1)

File: `apps/kira-space/internal/flows/adeflow/detailslinks_test.go:227`.

What is wrong: Mask list keeps `"statusStep"` and `"statusBy"`. Neither key exists anywhere in the
tree after the status removal (grep: 0 hits outside this line). Dead config hides nothing and
misleads the next reader about the payload shape.

Fix direction: drop both keys.

## Duplication

### 6. Review agent pane rebuilds `SessionLookup` and repo label by hand (low, dim 4)

File: `apps/kira-space/frontend/src/ade/v2/review/AdeReviewAgentPane.vue:23-30`.

What is wrong: new code builds a `SessionLookup` with its own `repoLabel`
(`r.nickname || r.name`). `useSessionViews.ts:10` already builds the lookup, and the same repo
label rule exists in `usePlanModel.repoLabel` (:356, which also falls back to the code repo record
name), `useReviewContext.ts:14` (same review folder), `useTaskFileTargets.ts:22` and
`usePhoneBoard.ts:108`. The pane's copy lacks the `codeRepoRecord` fallback, so the tab name can
show a raw code repo id where the Plan shows a name.

Failure scenario: repo without a repo config row but with a code repo record: Plan shows the name,
review agent tab shows the id.

Fix direction: one shared repo-label helper (e.g. exported from a repo-state module, used by
`usePlanModel`, review context, files, phone) and reuse `useReviewContext().repoLabel` style lookup
in the pane rather than a fifth copy.

### 7. Legacy `status.set` read path bounded only by prose (low, dim 1)

Files: `apps/kira-space/internal/storage/repos/adetaskevent.go` (`latestWaitsQuery`),
`apps/kira-space/internal/ade/stepline.go`.

What is wrong: legacy `status.set` events stay readable "until the v0.5 minor bump" (code comment,
`docs/architecture/ade.md:19`). Per CLAUDE.md that is correct policy, but nothing enforces the drop:
no guard, no Known open item. Easy to miss at the v0.5 bump.

Failure scenario: v0.5 ships with the legacy branch still in the query, violating "never keep legacy
code across a minor bump".

Fix direction: add a line to the v0.5 chapter checklist or a `known-open-items.md` entry naming the
query and the comment to remove; alternatively a lint that greps for "until the v0.5" markers on a
v0.5 tag.

## Dimension statements

- Dim 3, performance: nothing real found. `usePlanModel` setup ticker pauses when no setup runs;
  `buildIndex` and needs-you are single passes; agentRequests maps are per task; no new N+1 in
  Go board reads (`latestWaitsQuery` is one grouped query).
- Dim 4, duplication: `agentRequests` generalises the earlier task request queue rather than adding
  a parallel one (correct reuse). Only finding 6 is real.

## Checks run

- `go vet` and golangci-lint on ade, bridge, terminal, agentmcp, llmprompts, gitsession, gitops,
  mobileweb, storage: pass, 0 issues.
- `bun run lint`: all sub-checks pass except `lint:deps`.
- `lint:dead:go` 0, `lint:dup` and `lint:cycles` within baseline.
- Environment-only failures (wails3 absent, bindings not generated): `typecheck` (TS2307 missing
  bindings and follow-on TS7006), `knip` (unlisted deps from bindings), `lint:deps`. No ade-specific
  type errors.
- All 67 commit subjects are Conventional Commits; breaking ones use `!`.
- No phase, plan or finding ids in added code comments.

## Checked and fine

- `agentRequests` open/resolve/wait/abandon: no lost wake, archive and Close abandon all.
- `planPrepare` sequential repeat answers `waiting`; denied maps to `StatusDenied`.
- Prepare script shown in approval: comes from the user's own repo settings and saved Run scripts,
  not from the foreign branch; naming the Run script is enough.
- `makeWorktree`, `rerunSetup`/`RetrySetup` and launch gates refuse an unprepared review row.
- `addExistingBranch` and hostlink skip prepare for review rows; `placeWorktrees` cannot attach a
  review row (detached and named rows skipped), so no approval bypass.
- `UpdateTask` kind change review to task converts branches to mine and prepares: user-initiated.
- `ReviewAgents.Out` ownership checks; `Back` falls back to unowned when home is gone; `Unown` hold
  semantics; `Closing` pending-inbox path.
- `foreignRow` coverage in `setTaskBranch` and `UpdateTaskRepo`; `resolveAttachment` for review rows.
- llmprompts: removed `space.rule.status`, added `ade.kindNote`; override render failure falls back
  to default, unknown ids skipped by store.
- `waiting.set` empty clears; `status.set` listed in `removedStateActions`; mobile
  `/api/ade/tasks/waiting` route.
- Frontend: branch fold rule, needs-you chip (provide in `AdeShell`, plain on phone), ask opener,
  `taskCell`, all `<script setup lang="ts">`, Tailwind, shadcn primitives.
- Migrations 0149 (setting delete) and 0150 registered in `embed.go`, `schema.sql` regenerated.
- i18n `check-catalog --unused` passes; stale-name grep (AbortRebase, AdeAttention, AdeStatusEdit,
  needsActionLabel, AdeStatusMax) clean outside docs, absence assertions and mockup fixtures.
