# v0.4.9 review 1, part A: Go backend and phone app

- Base: `ed13bccc29` (v0.4.7 merge, last reviewed content). Tip: `1eaececeef`.
- Scope: `apps/kira-space/internal`, `internal/`, `apps/kira-space/frontend`, the TypeScript packages
  it loads, phone specs in `apps/kira-space/tests/mobile`. GPUI crates and desktop specs: part B.
- Method: diff and source read, call-graph search. Nothing built, linted or run.
- Paths below are relative to `apps/kira-space/`.

Count: 0 critical, 3 medium, 4 low.

## Medium

### A1. Owner reply during a send is marked sent and never goes out

`internal/gitreview/comments.go:483` (`MarkSent`), `internal/ade/reviewforward.go:182-190`.

- `ForwardReviewComments` reads the unsent comments, anchors them with git calls, posts the message,
  then stamps `sent_at`. The stamp condition is comment id plus body.
- Desktop `review.comment.reply` takes no task mutex. `UserReply` clears `sent_at` and leaves the
  body as it was.
- Failure: a reply landing between the read and the stamp is not in the message, but the comment is
  stamped sent. Thread shows Sent, the reply is not counted unsent, the agent never sees it.
- Fix: carry the thread version in `SentComment` (last reply id or reply count) and add it to the
  `UPDATE` condition.

### A2. `ReplyComment` reports failure after the reply is stored, a retry stores it twice

`internal/gitsession/comments.go:184-201`.

- `UserReply` commits first. `branchTip`, `anchorOne` and `Touch` run after it and return their error.
- Failure: branch ref gone (`ErrBranchNotFound`), a failed git read or a cancelled request answers
  with an error. The sheet stays open with its text and Send adds a second identical reply, which
  the agent then gets twice.
- The phone's idempotency key does not help: `internal/mobileweb/idempotency.go:85` drops the key on
  a 5xx, so the same key runs again.
- Fix: resolve the tip before the write, or answer with a stale `ToCommentEntry` when anchoring
  fails after it. Log a `Touch` failure.

### A3. Last release of a watched task can lose a save without naming it

`internal/ade/taskwatch.go`, `taskWatch.stop` and `queue`; `unwatchTask`.

- `stop` sets `stopped` before it closes the source. `queue` then discards every event still
  buffered. The listing compare runs only `if !watched`.
- `clearFileErrors` runs right after, so nothing in `state.yaml` names the file either.
- Failure: an agent writes `notes/x.md` and its session ends before the file event is handled. The
  edit is neither applied nor reported until some later grant's start check.
- P994 row says a save lands or `fileErrors` names it, and that last release is covered by a listing
  compare. The code does that for unwatched tasks only, as its plan wrote it.
- Fix: scan in `stop` for watched tasks too, with the writer taken before `unwatchTask` removes the
  last caller (it is unknown or outside by the time `stop` runs).

## Low

### A4. `weakTasks` never empties

`internal/ade/receipt.go:39`, `:163`, `:209`.

- `markSent` sets `weakTasks[taskID]` for a paste without a ref. Nothing deletes it. `OnReceipt`
  tests `len(weakTasks) > 0` over all tasks.
- Failure: after one message to an OpenCode session (never echoes its prompt), or one with an edited
  template that drops the ref, every main-session tool start of every task reads the session row and
  its undelivered messages until restart. The guard's own comment says this read is only for a
  waiting ref-less paste.
- `mail.tries` also keeps an entry per delivered message.
- Fix: test the event's own task (or session) and delete the entry when no ref-less sent row is left;
  drop `tries` on delivery.

### A5. Branch key match by suffix can pick another branch's threads

`internal/ade/reviewthreads.go:48`.

- `HasSuffix(br, "/"+sb.Name)` is meant for `origin/login`, but row `login` also matches
  `feature/login`. `IndexFunc` takes the first hit, not the exact one.
- `branchThreads` corrects the key from `reviewTarget`. When that fails, the wrong key stays.
- Failure: with the target unreadable, the phone lists `feature/login` comments under `login`.
- Fix: prefer an exact match, then strip only a known remote name.

### A6. Phone review threads go stale on a board push

`frontend/mobile/main.ts:30`, `frontend/src/ade/v2/readSignals.ts` (`onBoard`).

- Reads have infinite stale time. `taskReviewPrefix` is invalidated only by `kira:adetask:review`;
  `onBoard` refreshes the timeline and panel families but not this one.
- The answer also depends on the board: branch rows, names, `sendBlocked`, and line ranges projected
  on the worktree tip.
- Failure: the agent commits, or a branch row is added, renamed or removed. An open task screen keeps
  old line numbers, a missing branch or a disabled Send until a comment changes or the app refocuses.
- Fix: `invalidateTaskFamily(queryClient, taskReviewPrefix, change)` in `onBoard`.

### A7. Two stale texts from the waiting line

- `internal/bridge/mobilewrite.go:29`: "the phone sets a waiting line only". It sets the status.
- `tests/mobile/review-threads.spec.ts`: the blocked case uses "This task has no orchestrator.".
  `reviewableBranch` never returns that; without an orchestrator the send queues. The spec documents
  a rule that does not exist. Use a real reason, such as an uncreated branch.

## Checked, no finding

- Restore of Kira files: `Render` runs outside the index transaction for Kira-owned kinds.
- Child finish with its parent task deleted: `parent_id` is set null, no message is built.
- Brief answers: `Answerable` leaves out `resume`.
- Status migration 0154: old words stay in `$.status` and Activity reads them; step agents' lines
  are filtered out of the task status.
- Duplication: text cuts go through `harness.TruncateTo`, timers through the shared debouncer, phone
  sections and rows through the new `PhoneSection` and `PhoneListRow` seams, which have their rows in
  `primitives.md`. No parallel implementation found.
