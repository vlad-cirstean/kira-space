# v0.4.3 code review round 1

Base: 70e1ab2cb
Tip: 4aa69bbe0e5be216b69be61737112cd76875eda1

Scope: full diff Base..Tip (P935-P939), one-hop callers of changed symbols. Discovery through
`codegraph_explore` on the worktree index (`appendKiraEvent`, `upsertChangeRequestSQL`, `crRow`,
`UpsertChangeRequests`, `nullInt`), `primitives.md`, `families.ts`, grep for leftovers. Checked:
`go build ./...` (only the `frontend/dist` embed missing), `go test ./internal/crsnap/ ./internal/storage/...`
(114 pass), adeflow `TestChangeRequestGlyphStatus|TestKiraTimeline|TestPassiveGitRemoteCommits|TestDetailsFiles|TestPanelForward|TestDetailsWatch`
(11 pass). Every commit carries both trailers.

Dimension verdicts:

- Architecture, security: clean beyond R1-02 and R1-06. Migration 0148 (nullable columns on a STRICT
  table), schema golden, `kiraschema` gen, upsert column order, scan order and the `IS NOT excluded`
  change check all line up. Every GraphQL path (page, delta, checks sweep) reads `syncPRFields`, so
  no store call overwrites counts with NULL.
- Functional correctness: R1-03, R1-04, R1-05. Hand-edit behaviour after P937 matches the owner design
  and `task-files.md` "Hand edits"; the forward gate (`AdeSessionsRepo.HasTask`, indexed
  `ade_sessions_task`) matches the owner request.
- Performance: clean. `HasTask` is one indexed COUNT per panel edit; two `totalCount` fields per PR
  node add no extra request.
- Duplication: clean. `TooltipDetails` extended instead of a new body; `ToolbarSeparator` and `Progress`
  extended with a prop; `remoteAheadText` is the one text for tag, tooltip and phone. Guard
  `tooltip-body` has its `primitives.md` row. `BAR_TONE` in `AgentUsageItem.vue` is a 2-entry local map;
  no `TONE_BG` exists to reuse.
- Leftovers from P937: no bridge, wire, i18n key, query prefix or mock of the disk banner remains.
  R1-02 lists the unreachable branches and R1-01 the stale docs.
- P938 audit sample (65 tables, C1 `accepted_by`/`accepted_at`/`sha256`/`problem` R0, C7 `dismissed`,
  C8 `cr_*`, C12 `mode`, counts row of `git_host_change_requests`): accurate except R1-07.
- Desktop and phone parity: P935 phone `remote` fact, inline PR lines with counts, timeline lines;
  P936 and P939 desktop-only with reasons in Results. Clean.

## R1-01 Docs drift after P937 (Low)

- `docs/architecture/task-files.md:65` (Panel edit forward): no mention of the new gate in
  `recordPanelEdit` (`ade/panelforward.go:105-111`, nothing recorded until the task has a session row).
  "Counted user edits: note and handover bodies" is stale: only `source` `user` rows are editable, and
  the user creates notes only.
- `docs/architecture/ade-board.md:126`: "`UpdateHandover` edits or deletes any row" is false since
  `ErrHandoverReadOnly` refuses every non-user row. Line 116 says "edits or deletes a row" without the limit.
- `docs/architecture/ade.md:75`: "a board push invalidates the task's handovers, artifacts, disk
  changes and proofs": `diskPrefix` is gone (`ade/queries.ts`).
- Failure: a later planner reads the architecture docs, assumes agent rows are editable or the forward
  bar shows before any session, and plans against behaviour that no longer exists.
- Fix: add the session gate sentence to `task-files.md:65` and narrow "note and handover bodies" to the
  user's own notes; change `ade-board.md:116,126` to "edits or deletes a user note; other rows refuse
  with `ErrHandoverReadOnly`"; drop "disk changes" from `ade.md:75`.

## R1-02 User-role branches in the details handlers are unreachable (Low)

- `apps/kira-space/internal/ade/detailshandlers.go:151` (`|| detailsSessionOf(ctx).role == taskfiles.RoleUser`),
  `:160-162` (handover `Source` user), `:335-337` (artifact `Source` user). The only code that put a
  `RoleUser` `detailsSession` into the context was `resolveDisk` (Accept/Discard), deleted in P937.
  `SubmitFiles` now gets `submitSession` (step or orchestrator) only, and `Recover` runs with no
  details session.
- Same root: `panelforward.go:320-331` (`handoverLabel`, the `panelItemKindHandover` arm of
  `recordHandover`) now runs only for a legacy `user`-source draft or handed row, which only the old
  Accept path created.
- Failure: dead branches mislead the next reader into thinking a user can still land a file as a
  user write (handover or link with source `user`); `lint:dead` cannot see branch-level dead code.
- Fix: delete the three `RoleUser` branches (the handler then always writes the agent source, or the
  orchestrator one already set by role), and reduce `recordHandover` to the note case if no user
  draft or handed row can be created; otherwise note in a comment which legacy rows keep it alive.

## R1-03 Comment and review counts never arrive for PRs not touched after the upgrade (Low)

- `apps/kira-space/internal/storage/migrations/0148_p935_cr_counts.sql`, `gitsession/crsync.go:426`
  (`GitHostSchemaVersion` check), `storage/model/githostchangerequest.go:5` (still 3).
- After 0148 every existing row has NULL counts. The delta reads only PRs updated after the watermark;
  the checks sweep re-reads open PRs only. A merged or closed PR, and an open PR on a repo whose sweep
  has not run, keeps NULL until the host updates it. The PR glyph shows counts "in every state", so a
  task whose PR merged before the upgrade never shows its comment and review lines. `ade-board.md`
  ("rows not yet re-synced") implies they arrive later.
- Fix: bump `GitHostSchemaVersion` to 4 so `prepare` drops and backfills each repo once (the existing
  mechanism for a new synced field), or state in `ade-board.md` that rows untouched since the upgrade
  keep no counts.

## R1-04 CRSnap v2 makes the upgrade pass drop real transitions (Low)

- `apps/kira-space/internal/crsnap/snapshot.go:6` (`Version = 2`), `diff.go:10-13`.
- Every stored snapshot is v1 after the upgrade, so the first pass compares nothing and stores v2. A PR
  merged, opened, closed or with checks flipped while the app was down for the upgrade gets no
  `pr.merge`, `pr.open` or `ci.change` event, unlike any other restart. The bump exists only to avoid a
  false `approved` from a v1 snapshot lacking `reviewDecision`.
- Fix: accept a v1 snapshot in `Transitions` and skip only the review-decision comparisons when
  `prev` is v1. Owner said the timeline matters little; Low.

## R1-05 Branch tooltip says the remote-commit fact three times (Low)

- `apps/kira-space/frontend/src/ade/v2/plan/AdeBranchTip.vue:22,52-56,81-88`.
- When the row's tag is `remoteAhead` the Status row shows the chip "2 on origin/x", its note "2 commits
  on origin/x not in this branch, pull first", then the Remote commits row "2 new commits on origin/x".
  P936 removed this kind of repeat for the waiting tag (`tagSaysBase`) and the status tip.
- Fix: treat `remoteAhead` like `tagSaysBase`: drop the Status note when `row.tag.kind === 'remoteAhead'`
  (the Remote commits row says it), or skip the Remote row then.

## R1-06 PR tooltip borrows labels from unrelated domains (Low)

- `apps/kira-space/frontend/src/ade/v2/pr/prGlyph.ts:229` uses `space.ade.board.branchTag.review.label`
  ("Review", the branch tag for someone else's branch, tooltip "Someone else’s branch, read-only here")
  as the review-decision row label; `:253` uses `space.ade.sandbox.rows.on.label` for auto-merge "On".
- Failure: renaming the branch tag or the sandbox row wording silently changes the PR tooltip.
- Fix: add `space.ade.pr.row.review.label` beside the other `space.ade.pr.row.*` keys, and a
  `space.ade.pr.row.on.label` (or a `common.on.status` matching `common.off.status`).

## R1-07 Audit C7 blast radius misses the frontend `pass` source (Low, docs)

- `docs/architecture/kira-db-state-audit.md:109,281,285`.
- C7 says `AdeHandoverSourcePass` has 0 uses and lists only `wire.ts` on the frontend. The `pass`
  source is still handled in `frontend/src/ade/v2/notes/noteChain.ts:4,10,32,47,84` (`NoteAuthor`,
  icon, aria, title), the `Handover.source` union in `ade/v2/wire.ts:354` and the i18n key
  `space.ade.orchestrator.chain.pass.title`; `ErrHandoverReadOnly`'s comment (`ade/handover.go:38-39`)
  names "a pass start" as a live row kind.
- Failure: the cut phase built from C7 drops the CHECK value and leaves dead TS branches and an
  orphan i18n key, or misses them in its plan.
- Fix: add those files and the key to C7's code blast radius.
