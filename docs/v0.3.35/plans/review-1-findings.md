# Review 1 findings (v0.3.35)

Base `449876c1f` (v0.3.34, chapter start). Head `8c2a562fb`. Diff `git diff 449876c1f..HEAD`, 90 files,
P877 to P881 plus test count fix. Four dimensions: architecture/security, correctness, performance,
duplication. 7 findings: 3 important, 4 nit.

## R1-01 (important): exec rebase reaches the refused `reset --hard` with no approval

- Where: `apps/kira-space/internal/execcmd/git.go:671-684` (`gitRebase` start form),
  `apps/kira-space/internal/ade/gitintercept.go:436-476` (`gateRebase`).
- Defect: UPSTREAM and `--onto NEW` only pass `gitRev` (`reGitRev`, git.go:14), which accepts any
  revision expression (`HEAD`, `HEAD~1`, `@{1}`, a SHA). The verb is `Write`, default `Allow`.
- Scenario: agent runs `git rebase --onto HEAD~1 HEAD` in its worktree. Gate passes (own unshared
  branch, checked out). Git drops the last commit, the same effect as `git reset --hard HEAD~1`, which
  exec refuses as "never rewritten" (the real-claude test prompt asserts that refusal). No card asks
  the user. `--onto HEAD~3 HEAD~1` drops commits mid-branch. Reflog is refused to the agent, so it
  cannot undo it either. `afterRebase` only notes "base unchanged".
- Fix direction: require UPSTREAM and NEW to name a branch (`baseChoiceOf`-style check, or refuse
  `~ ^ @{` and bare `HEAD`/SHA targets), or classify a non-branch target as `Destructive` so it asks.

## R1-02 (important): repo or user config re-enables refused rebase flags

- Where: `apps/kira-space/internal/ade/gitintercept.go:138-155` (`runPlanned`),
  `apps/kira-space/internal/gitclient/runner.go:83-92` (`configOverrides`).
- Defect: `--update-refs` and `--rebase-merges` are refused on argv only. Git turns both on from
  config (`rebase.updateRefs`, `rebase.rebaseMerges`); exec rebase spawns pass no override.
  `runner.go:80-81` already notes an agent controls worktree config; stacked-branch users often set
  `rebase.updateRefs=true` globally.
- Scenario: user has `rebase.updateRefs=true`. Task B's branch `b` sits on task A's `a`, and `a` is not
  checked out in a worktree (worktree removed, row detached). Agent B runs exec `git rebase main`. Git
  rewrites `a` as well: another task's branch moves, its pushed copy diverges, the gate's "moves other
  branches" refusal is bypassed.
- Fix direction: on `GitRebase` spawns prepend `-c rebase.updateRefs=false -c rebase.rebaseMerges=false`
  (or pass `--no-update-refs --no-rebase-merges`); add a gate test with the config set.

## R1-03 (important): P879 band threshold lowered against the SPEC row

- Where: `apps/kira-space/tests/unit/colour-palette.spec.ts:225-229`, `packages/theme/src/tokens.css:146-154`,
  `docs/v0.3.35/SPEC.md` P879 row and Result.
- Defect: row says "keeping the P873 distinctness thresholds (CIEDE2000 minima: ink 20, bands 11)". The
  guard now asserts bands >= 10 ("Orchestrator decision"). Working agreement: never re-scope the ask
  down to match delivery; only the owner narrows it.
- Scenario: two neighbouring task bands at 10.3 (measured minimum) now pass the guard though the owner
  asked for at least 11; a later palette edit can drift to 10.0 unnoticed.
- Fix direction: get the owner's call (record it in SPEC), or rebalance so bands meet 11 (for example
  allow a small chroma spread) and restore the threshold.

## R1-04 (nit): rebase mode forms skip the shared-branch rule

- Where: `apps/kira-space/internal/ade/gitintercept.go:445-466` (start-form-only checks).
- Defect: `--continue` and `--skip` need only `p.row` and busy checks; `Adopted`, `countNamed`,
  reserved name and checked-out branch apply to start forms only.
- Scenario: a user starts `git rebase main` in a terminal on an adopted branch shared with another
  task and stops on a conflict. The agent of this task runs exec `git rebase --skip`: a commit of the
  shared branch is dropped and the rewrite completes, though the gate says a shared branch "is never
  rebased here". `--abort` is harmless.
- Fix direction: apply the `Adopted`/`countNamed`/reserved checks to `continue` and `skip` too; keep
  `abort` open.

## R1-05 (nit): stale remembered target recorded on an unrelated rebase

- Where: `apps/kira-space/internal/ade/agentbase.go:157-174` (`afterRebase`), `board.go:215-217`.
- Defect: the `agentRebase` entry is dropped only by exec `--abort`, a completed `--continue/--skip`,
  archive or detach. A rebase aborted or finished outside exec leaves it. A later exec `--continue`
  takes it without checking it belongs to the running rebase.
- Scenario: exec `git rebase develop` stops; the user aborts in a terminal. Later the user rebases onto
  `develop2` in a terminal, hits a conflict, asks the agent to finish: exec `git rebase --continue`
  records base `develop` (contained in `develop2`, so the ancestor check passes). The board computes
  ahead/behind against the wrong base and the note says "base of X is now develop".
- Fix direction: on a mode form, compare the remembered target's tip with git's own onto
  (`rebase-merge/onto` or `rebase-apply/onto`) and drop it on mismatch; or drop the entry when a gate
  pass sees no rebase in progress.

## R1-06 (nit): `recordAgentBase` repeats `SetBranchBase`'s write core

- Where: `apps/kira-space/internal/ade/agentbase.go:53-123`, `apps/kira-space/internal/ade/base.go:144-185`.
- Defect: both take the task mutex, load task context, check row live and `mine`, open the repo,
  build `baseCtxFor`, `resolveChoice`, then `writeLinks` + `SetBranchBase(..., "")` and `notifyBoard`.
  Only the created/not-created check and the ancestor check differ.
- Scenario: a later rule on base writes (new refusal, link kind, pending handling) lands in one path;
  the agent path silently diverges from the UI path.
- Fix direction: split a shared core (resolve and store a choice for a row) in `base.go` with a
  verify hook; both callers keep only their own precondition.

## R1-07 (nit): agents status item recounts sessions apart from All sessions, and disagrees on unseen

- Where: `apps/kira-space/frontend/src/ade/v2/status/agentsSummary.ts:14-28`,
  `apps/kira-space/frontend/src/ade/v2/status/AdeAgentsStatusItem.vue:21-38`,
  `apps/kira-space/frontend/src/ade/v2/needs/AdeAllSessions.vue:91-102`.
- Defect: `agentsSummary` re-implements the per-kind count of running sessions that `AdeAllSessions`
  already does (through `useSessionViews().view(s).kind`), and folds `unseen` into `idle`, where the
  page keeps `unseen`. The component also re-sorts by `ACTIVITY_RANK`, which `agentsSummary` already
  does for `top`.
- Scenario: one running session, idle, flagged unseen. Status bar tooltip shows "Idle 1". Click opens
  the Needs page, whose Running summary shows "1 unseen" for the same session.
- Fix direction: one shared count helper in `activity.ts` (or reuse `sessionView` kinds) used by both,
  with the same unseen rule; have `agentsSummary` return sorted rows.

## Checked, no finding

- Refused-flag pre-scan: exact, `--flag=`, attached short forms (`-xtrue`, `-Xours`) caught; long
  abbreviations and bundles fall to "not supported"; `--onto` value scanned too.
- Sites: main checkout, other task's worktree, merge folder refuse `GitRebase`.
- G5: no credential reads; `config`/`credential*` stay refused; sandboxed tasks still get
  `core.hooksPath=/dev/null`.
- Timeout: cap wraps the repo-lock wait; 20 min plus 10 min approval stays under the 35 min call limit.
- Lock order: `afterRebase` runs after the repo mutex drops, then takes the task mutex.
- Reconcile during a stopped rebase: detached HEAD gives `headIn` "", so rows are not moved.
- N21 and U46: no phase ids or delay literals in added code. New en.json strings unique.
