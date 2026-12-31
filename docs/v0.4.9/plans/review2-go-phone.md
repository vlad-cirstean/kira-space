# v0.4.9 review 2, part A: Go backend and phone app

- Base: `ed13bccc29` (same as round 1). Tip: `8f9d1a8810`.
- Scope: `apps/kira-space/internal`, `internal/`, phone app and its specs. First the code round 1 did
  not see: P997 Part 2 and every commit after `1eaececeef`. Desktop and cross-part duplication: part B.
- Method: diff and source read, call-graph search. Nothing built, linted or run.
- Paths below are relative to `apps/kira-space/`.

Count: 0 critical, 2 medium, 3 low. All 7 round 1 findings are closed.

## Medium

### B1. Fast check reads do not start when a push is read before its checks exist

`internal/ade/crwatch.go:226` (`followChecks`), `internal/crsnap/snapshot.go:38` (`ChecksRunning`),
`internal/gitsession/crsync.go:663` (`refreshChecks`).

- Both the watch and the re-read need `PENDING` or `EXPECTED`. A push triggers a delta read at once.
- GitHub has no rollup for the new head yet, so `ChecksState` is stored as "" (`internal/githost/github/sync.go:93`).
  Checks do not move `updatedAt`, so no later delta re-reads the request. `refreshChecks` skips it.
- Failure: only the 15 min sweep sees the checks. CI fails and the agent wakes up to about 15 min
  late, not within the planned 2 min 30 s. The usual fix push of an agent hits this.
- Azure: `Probe` compares only the newest request id, so a push to an existing request is also seen
  only at the sweep.
- Fix: for a bounded time after the head SHA of a live request changed, treat "" as pending in both
  places. Bound it, so a repo with no CI is not polled for good.

### B2. A notice for a named agent is lost when that agent ends first

`internal/ade/repowake.go:60-66`, `:71` (`wakeRecipient`); `internal/ade/launches.go:548`
(`OnTUIStopped`); `internal/ade/receipt.go:338` (`withWaitingMail`).

- The recipient is chosen once, by name. A busy agent gets its mail at turn end.
- If its session closes or crashes before that, the row stays queued under its name. `OnTUIStopped`
  does nothing with mail. `withWaitingMail` folds in orchestrator mail only. The same head failing
  causes no second notice.
- Failure: CI fails while agent `fix-login` works, the agent ends, no agent hears of it. Plan names
  the orchestrator as fallback.
- Fix: readdress undelivered Kira notices to the orchestrator when their recipient no longer runs, at
  session end or in each pass (covers a restart), under the task mutex. Then deliver if idle.

## Low

### B3. Notices of a removed or no longer eligible row are never dropped

`internal/ade/repowake.go:95` (`noticeHolds`), `:144` (`dropEndedNotices`).

- A missing snapshot counts as "still stands". A removed branch row has no snapshot after the next
  pass. A row or task turned review, parked or done is not checked either.
- Failure: the next orchestrator launch opens with "CI failed on api feat/x. See repos[]" for a branch
  that is not in `repos[]`.
- Fix: give `dropEndedNotices` the live rows and drop a notice whose row is gone or fails the
  `wakeAgent` conditions. Keep "unreadable keeps the notice" for rows that still qualify.

### B4. Read grant follows a child folder that is itself a link

`internal/ade/taskfolder.go:80` (`OnReadRequest`), `internal/ade/gitintercept.go:279` (`within`).

- `within` resolves the base too. With `<tasks>/<child>` replaced by a link to `$HOME`, both sides
  resolve to `$HOME` and every `Read` and `Grep` below it is allowed with no prompt. The doc comment
  says a path that leaves the folder through a link is not allowed.
- Hardening: it needs a process that can already write the tasks root. A link inside the child folder
  is refused, and `TestParentReadsLaterChild` covers that.
- Same call: the answer allows the path as asked, not the resolved one, so a link swapped between
  check and read is followed.
- Fix: compare with the resolved tasks root plus the child's own segment, so a linked child folder is
  refused. The swap gap cannot be closed from a hook answer: state it in the comment.

### B5. Phone review read runs `git remote` once per branch row

`internal/ade/reviewthreads.go:63` (`sessionKey`), `internal/gitsession/queuefacts.go:398` (`Remotes`).

- Any row without comments under its exact name spawns git as soon as one branch of the repo has
  comments. Nothing caches it, and the loop is serial.
- The A6 fix refetches this read on each matching board push while a task screen is open. A task with
  10 rows costs up to 9 spawns per push.
- Fix: take the names from the cached `remoteURLList`, or read remotes once per repo beside `commented`.

## Round 1 fixes

- A1: `MarkSent` also compares the owner reply count. Closed.
- A2: anchor and `Touch` failures after the write are logged, not returned. Closed.
- A3: `stop` scans watched tasks, with the writer taken before release. Closed.
- A4: weak ids are kept per task and dropped on delivery or unsend. Closed.
- A5: exact name first, then a known remote prefix. Closed; its cost is B5.
- A6: board pushes invalidate the review read. Closed.
- A7: comment and spec data corrected. Closed.

## Checked, no finding

- Read hook, who: only the task's own orchestrator session. Spawned agents and host tasks are refused.
- Read hook, what: only `Read` and `Grep` with an absolute path. `..`, missing paths and links out are
  refused. The answer is allow for one call or nothing, with no added directories. The event reaches no
  listener, store or log.
- Notice text holds repo nick and branch name only, no title, check output or review text.
- Notice dedupe and drop run under the task mutex. A restart repeats no notice.
- `follow` starts no run and keeps the rate-limit and backoff waits.
- Stale board facts fix (`287aa074fa`): the repo is marked moved before the board push.
  `RepoConfigChanged` marks all repos moved after its prune.
- Rest of the diff (review threads and restore, `state` actions, grants, hook decoding, approvals'
  task id): nothing beyond round 1.

## Open question

- GitHub may leave `reviewDecision` empty where a branch requires no review. Then the approve and
  changes-requested notices never fire there. Not confirmed from source; check against a real repo.
