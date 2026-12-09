# P856 findings: ADE review flow

Base commit: `b2356b21fdf4e1d5b75e9f27a2713f783409ade7` (`stream/v0333-p856`).

Scope: review window open and target, review step state machine (enter, send, round, reply, finish,
resume, lost-transcript fallback), review comments (add, edit, state, reply, anchoring, snapshot and
restore), Ask-agent forward, review sync (fetch, fast-forward), uncommitted review (working list,
diff, mark, stamp, working comments, promote), repo layer for reviews and rounds, bridge entry
points, `frontend/src/ade/v2/review`, git-ui review view as mounted by the review window.

Totals: 2 important, 7 moderate, 3 nit. No handoffs.

## P856-01 (important, correctness): agent replies never reach the open review window

- Where: `apps/kira-space/frontend/src/ade/v2/review/useReviewComments.ts:15-40`;
  `apps/kira-space/frontend/src/ade/queries.ts:73-77`; `apps/kira-space/internal/ade/reviewstep.go:942`;
  `packages/workbench/src/state/queryClient.ts:24,31` (`staleTime: Infinity`, no focus refetch locally).
- What: comments query refetches only on `onReviewRepaint`, a per-window in-memory bus fired by this
  window's own git-ipc writes. Backend comment writes (agent `review.reply` via `TaskBoard.Reply`,
  `MarkSent`, fallback, restore) emit only `ChannelReview`, which invalidates `reviewStepPrefix`, never
  `['reviewComments', …]`. Same gap across windows: a comment added in the main window's repo review
  of the same branch never repaints the review window.
- Failure: user sends round 1; agent replies and resolves 3 comments; phase turns Done, yet the panel
  still lists 3 Open comments with no reply. Finish asks "3 comments are still open"; Send count shows
  3. Only a reload or a local comment write shows the replies. Diff editor decorations stay stale too.
- Fix: on `onAdeTaskReview` (and board push for the branch) invalidate `['reviewComments']` for the
  event's branch, or emit a backend comments-changed event from the gitreview store that every window
  maps to `notifyReviewRepaint({kind:'comments'})`. Extend UI spec with a pushed reply.

## P856-02 (important, correctness): prompt line numbers are stored anchor coordinates, not current

- Where: `apps/kira-space/internal/ade/reviewstep.go:394-405` (`commentVars`), used at 562, 565, 567,
  842, 900 and `review_agent.go:131-135`.
- What: `Lines` is `c.Range`, the range in `AnchorSHA` (or worktree-at-comment) coordinates. The UI
  shows the projected range (`gitsession.anchorOne` / `anchorWorking`); the agent gets the raw one.
  Removed or stale anchors (rebase, deleted lines) go out with no marker.
- Failure: comment on `billing.go:50` at tip A. Round 1 agent adds 20 lines above and cannot address
  it, replies unresolved. Round 2 resends "billing.go:50"; the code is now at 70, so the agent edits
  the wrong lines. After a rebase the anchor is stale and the line number points anywhere.
- Fix: build `commentVars` from anchored comments at the worktree tip (`entry.ListComments` /
  `ListWorkingComments` projection) and mark removed/stale anchors in the prompt (e.g. "(line moved
  or removed; locate by text)").

## P856-03 (moderate, correctness): review session key flips with branch spelling; window target frozen

- Where: `apps/kira-space/internal/ade/review.go:26-31,70-76`; `gitfacts.go:78-92`;
  `frontend/src/main.ts:164-170`; `frontend/src/ade/v2/state/adeReviewWindow.ts:7-8`;
  `reviewstep.go:478-486` (`reviewMoved` ignores `tgt.Branch`).
- What: comments, marks and pin key on `refSpelling`: local `feature` if a local branch exists, else
  `origin/feature`. Backend recomputes it per call; the review window takes `target` (branch, base,
  worktree) once at boot and never refreshes it.
- Failure: review-kind branch is remote-only, user comments under `origin/feature`. A worktree
  creates local `feature`. Backend `SendReview` now reads `OpenComments(…,"feature")` and refuses
  "no open comments" while the window still lists them; earlier rounds' `spec.Branch` keeps the old
  key, so `Reply` writes where no view reads. Same frozen-target effect when the base changes
  (parent merged, rebase onto main): window diffs against the old base.
- Fix: key the review session on a stable identity (branch row id, or always the short name), or
  migrate the session when the spelling changes; refetch `ReviewWindowTarget` on board push for the
  branch and remount on change; compare `tgt.Branch` in `reviewMoved`.

## P856-04 (moderate, correctness): review step on a host task is a dead end

- Where: `apps/kira-space/internal/ade/runs.go:672-674`; `reviewstep.go:168-191` (`enterReview`);
  `review.go:159,243` (`refuseOnHost` for the panes).
- What: `enterReview` has no host check and resolves the branch in the local repo. The only Send and
  Finish surface is the review window, which refuses host tasks.
- Failure: host task whose workflow has a review step. Branch missing locally: run fails "could not
  start: branch X not found in its repo". Branch present: run enters `review`, Needs-you "Review"
  errors with "not on host", nothing can call `FinishReview`; the task waits forever.
- Fix: refuse review steps on host tasks up front (workflow assignment or `enterReview` with
  `notOnHost("Review steps")`), or support the panes for host tasks.

## P856-05 (moderate, correctness): Ask-agent forward deletes comments of a live workflow round

- Where: `apps/kira-space/internal/ade/review_agent.go:159-203` (delete at 198).
- What: `ForwardReviewComments` takes every open comment of the branch and removes it after pasting.
  No check for a waiting review step or a pending/running round (`liveRound`).
- Failure: round 2 is running with comments c1..c3. User opens Ask agent tab and clicks Forward. c1..c3
  are deleted; round agent's `review.reply` fails "comment no longer exists"; workflow panel shows no
  comments and Finish/Send lose them.
- Fix: refuse forward while the branch's review step run is in `review` with a live round, or
  exclude comments sent in the latest round (`sent_at` set) from forward and removal.

## P856-06 (moderate, correctness): edit during a round lets the agent resolve text it never saw

- Where: `apps/kira-space/internal/gitreview/comments.go:173-185`; `reviewstep.go:916-944` (`Reply`);
  `reviewstep.go:514-576` (read, then `MarkSent` later).
- What: `EditComment` clears `sent_at` but `Reply` resolves by id only. `applyReviewSend` reads bodies,
  composes the prompt, then `MarkSent` stamps ids; an edit in between is stamped sent unseen.
- Failure: user sends "rename to Foo", then edits it to "rename to Bar" while the round runs. Agent
  renames to Foo and resolves; the comment now reads "rename to Bar", Addressed, reply "Renamed to
  Foo". User may finish without noticing.
- Fix: in `Reply`, keep the comment open (store reply, skip resolve) when `sent_at` is NULL or after
  the round's start; `MarkSent` only rows whose body still matches the sent one (or carry the sent
  body hash).

## P856-07 (moderate, performance): review sessions are pinned forever

- Where: `apps/kira-space/internal/ade/reviewstep.go:166-177`; `review.go:181-186`, `339-340`;
  `apps/kira-space/internal/gitreview/reaper.go:21,53`.
- What: `enterReview` and `OpenReviewWindow` pin; nothing ever unpins (only `SetPinned(…, true)`
  callers exist). Comment says "pinned until the task is archived", but archive only snapshots
  comments. Pinned sessions skip the idle reaper and the PR-merge `Purge`.
- Failure: every branch ever opened for review keeps its session, file records, ranges and
  compressed working snapshots in review.db for good. A later task reusing the branch name inherits
  the old marks.
- Fix: unpin on archive (after `snapshotReviewComments`) and on branch removal; re-pin on restore.

## P856-08 (moderate, architecture): lost-round fallback does git and host calls under the task mutex

- Where: `apps/kira-space/internal/ade/reviewstep.go:740-773` calls `queueFallback` (793-847) with
  `taskMu` held; 834 `reviewTarget` (inventory, base, `ParseBranchLink`), 842 `changeRequestURL`
  (`ResolveBranchChangeRequest`, host API), on `b.ctx` with no timeout.
- What: `sendReview` gathers these outside the lock for exactly this reason; the fallback path does not.
- Failure: host slow or rate-limited when a resumed implementer transcript is lost: every task
  operation (Send, Finish, Stop, board writes on that task) blocks until the host call returns.
- Fix: gather target and change-request URL before taking the lock (as `gatherReviewSend`), or queue
  the fallback from a goroutine that gathers, then locks and re-checks.

## P856-09 (moderate, performance): uncommitted review re-reads every changed file on each refresh

- Where: `apps/kira-space/internal/ade/review.go:251-306`; `review_working.go:28-45,70-92`;
  `frontend/src/ade/v2/review/useReviewWorking.ts:13-20,99-124`; `AdeReviewFiles.vue:57-64`.
- What: `ReviewWorking` reads both HEAD and worktree sides of every changed file (`ReadDiffAt`, up to
  8 MiB each) to hash only the worktree side; resolves the worktree twice (`reviewWorktree` then
  `workingReview`, each with branch inventory); builds a `fileservice` twice per path. Every
  `PostToolUse`/`Stop` of an agent in the worktree, stamp change, focus or board dirty change
  invalidates the whole prefix, so every open diff re-reads too.
- Failure: agent working on a branch with 500 changed files (generated code): each tool call triggers
  a full read of 1,000 blobs/files plus every open diff, several times a minute; stamp poll ships up
  to 5,000 paths every 1.5 s.
- Fix: read only the worktree side for hashes (stat-gated cache keyed by path+stat), resolve once,
  invalidate only the list and the diffs whose stamp changed.

## P856-10 (moderate, performance): review step refetch on every board push spawns git

- Where: `apps/kira-space/frontend/src/ade/queries.ts:73-77`; `reviewstep.go:367-375,381-392`.
- What: any board push (any task) invalidates every review step query. Each `ReviewStep` re-plans,
  reads all task rounds and parses each spec, lists candidates, and for a done round runs
  `CountRange` (one git process) uncached, though both SHAs are immutable.
- Failure: review window open on a finished round while other tasks run: one git rev-list per
  coalesced board push for as long as the window stays open.
- Fix: cache `roundCommits` by (HeadBefore, HeadAfter) like `aheadBehind`; narrow the board-push
  invalidation to pushes naming this task.

## P856-11 (nit, correctness): send bumps round and stamps comments before the round exists

- Where: `apps/kira-space/internal/ade/reviewstep.go:570-581`.
- What: `UpsertReview`, `BumpReviewRound`, `MarkSent` commit before `queueRound`; a failure in
  `checkNotArchiving`, `ReviewRounds`, `GetRun` or `InsertRun` leaves round N counted with no round run.
- Failure: next send shows "Round N+1" with no round N; route and target already overwritten.
- Fix: insert the round run first, or wrap the writes in one transaction.

## P856-12 (nit, correctness): fallback resends addressed comments and sends with none

- Where: `apps/kira-space/internal/ade/reviewstep.go:828-833,842`.
- What: fallback filters by `spec.CommentIDs` only; `resumeReviewRound` (892-897) filters to open.
- Failure: user marks two of three addressed before the lost round settles; the fresh agent redoes
  them. All removed: a round starts with an empty comment list.
- Fix: keep only open comments; skip the fallback (note it) when none remain.

## Handoff

None.

## Coverage

- Window open, focus, target: `review.go` (`OpenReviewWindow`, `ReviewWindowTarget`, `reviewTarget`,
  `reviewSpellings`, `reviewableBranch`, `closeTaskWindows`), bridge `OpenReviewWindow`,
  `ReviewWindowTarget`, `main.ts` boot, `adeReviewWindow` store, `AdeReviewWindow.vue`,
  `useReviewContext`, `useReviewCode`.
- Review step state machine: `reviewstep.go` whole (`enterReview`, `ReviewStep`, `reviewWire`,
  `wireBatch`, candidates, `SendReview` gather/apply/`reviewMoved`, `queueRound`, `launchRound`,
  `startRound`, `completeReviewRound`, `queueFallback`, `resumeReviewRound`, `Reply`, `FinishReview`,
  `releaseHeldRounds`); `runs.go` `emitRuns`, `startRun` review branch, `ResumeRun` round branch,
  `failLaunch`; `runnerruns.go` `resumable`; bridge `ReviewStep`, `SendReview`, `FinishReview`.
- Agent side: `agentmcp` `ReviewGrant`, `reviewState`, state tool action sets (`reviewOrSpace`,
  resumed Space schema), grant build in `runs.go`; prompts `ade.review.comments`, round, follow-up,
  forward messages in `llmprompts/registry.go`.
- Comments: `gitreview/comments.go`, `store.go` (pin), `reaper.go`, `working.go` (`PromoteComment`);
  `gitsession/comments.go` (add, list, anchoring tiers), `working_review.go` (working comments);
  `reviewcomments.go` snapshot/restore; frontend `useReviewComments`, `reviewRepaint.ts`,
  `reviewSource.ts` repaint wiring.
- Ask agent: `review_agent.go` (launch, forward, forward text), `AdeReviewAgentPanel.vue`.
- Sync: `review_sync.go` (facts, fetch, fast-forward checks, idle check), bridge
  `adetask_review_sync.go`, `useReviewSync.ts`, `useReviewHead.ts`, `useChangeRequestReview.ts`,
  `useHostLineComment.ts`, `AdeReviewSync`/`AdeReviewHeader`/`AdeReviewActions`/`AdeReviewSubmitDialog`.
- Uncommitted review: `review_working.go`, `review.go` (`ReviewWorking`, `ReviewWorkingDiff`),
  `codeworkspace/diff.go`, bridge `adetask_review_working.go` (path, range, count bounds),
  `useReviewWorking.ts`, `AdeReviewFiles.vue` (git-ui mount, stamp, promote repaint),
  `useReviewRemoved.ts`, `AdeReviewRemoved.vue`.
- Repo layer: `storage/repos/adetask.go` `GetReview`, `UpsertReview`, `BumpReviewRound`,
  `SetReviewDedicated`, `Reviews`, `ReviewRounds`, `PendingOnBranch`, `SetBranchReviewComments`.
- Tests read for intent: `tests/ui/ade-v2-review-step.spec.ts`; adeflow review test file list.
- Clean: path handling (every worktree path goes through `fileservice` rooted checks; comment paths
  only reach `git cat-file`), agent input trust (reply bounded, comment ids checked against the grant
  and scoped by session, no agent-supplied ranges), comment text (user-authored only, rendered as
  text), send idempotency (`joinOp` plus `liveRound` refusal), sync fast-forward guards.
