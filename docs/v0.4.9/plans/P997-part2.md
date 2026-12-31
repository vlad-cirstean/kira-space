# P997 Part 2: Wake the agent on CI, review and conflict changes

Owner 2026-12-31: failed CI, requested changes, approvals and new rebase conflicts message the agent. The file holds
the details, the message says to look. No opt-in. Passing CI never wakes. A repo counts as focused for watching while an
agent's PR has pending checks. Owner preference is allow by default: a parent reads its own children's task folders
without a prompt.

One writer. All paths below are under `apps/kira-space/internal/` unless they start with another root folder.

## Today

- `ade/crwatch.go` `pass` diffs stored snapshots (`crsnap.Transitions`). `recordCRTransitions` writes `ci.change` and
  `pr.change` events. No message follows.
- P996 left the delivery path ready: `postMessage` with `kiraActor` appends, pastes to an idle session, or waits for the
  turn end or the next launch. Receipts, unsent owner text and retries are handled there.
- P997 Part 1 writes PR, CI and `conflicts` facts to `state.yaml` `repos[]`. Conflict results live in memory only
  (`rebaseCache`), so nothing knows across a restart that a conflict is new.
- `gitsession/crsync.go` re-reads pending checks only while `focused`. Its timer runs every 5 min focused, 15 min
  blurred. Drafts are skipped until the 15 min sweep. An agent often opens a draft.
- `ade/taskfolder.go` `childFolders` is read at launch. A child created later is outside the session's directories.

## Part A: the messages

New file `ade/repowake.go`, one function: `repoWake(br, kind, d)`. `recordCRTransitions` calls it after its event.

| Kind (`request` on the event) | Source | Text |
|---|---|---|
| `ciFailed` | `checksFailed` | `CI failed on api feat/login. See repos[] in state.yaml.` |
| `changesRequested` | `changesRequested` | `Changes requested on api feat/login. See repos[] in state.yaml.` |
| `approved` | `approved` | `Pull request approved on api feat/login. See repos[] in state.yaml.` |
| `conflicts` | Part B | `api feat/login now conflicts with its base. See repos[] in state.yaml.` |

- One registry entry `ade.repo.change` (`internal/llmprompts/registry.go`), vars `Kind`, `Repo`, `Branch`. The owner can
  edit it. No PR title, check output or review text: those come from outside and would be instructions in a prompt.
- Order: write `state.yaml`, then post. `writeState(taskID, w, true)` waits for the board build. Split it out of
  `writeStateNow` as a `build` argument. It runs before the task mutex is taken. A task without a writer gets one
  through `markStateDirty(taskID, true)`, as `writeStateNow` does today. A failed write logs and still posts.
- Recipient: the running TUI session whose `Cwd` is the row's worktree, by `sessionName`. Several: the newest. None: the
  orchestrator. No running orchestrator: the message queues for the next launch. Kira starts no session.
- No message for a done, archived, `review` or `parked` task, a `review` or `parked` row, or a PR that is merged or
  closed (`Transitions` can return `closed` with `checksFailed`).
- A new failure after a fix push must wake again even if no pass saw `PENDING`. `CRSnap` gains `Head` (`omitempty`, from
  `HeadSha`). `Transitions` also returns `checksFailed` when both snapshots failed and both heads are set and differ.
  `Version` stays 2: an old row has no head, so it stays silent. The `ci.change` repeat test compares head too, so
  `eventData` carries it.
- First observation stays a baseline. A PR first seen already failed, or replacing another PR, gives `opened` only and
  no wake.

Duplicate and stale messages, under the task mutex:

- Same recipient, branch and kind still unsent: post nothing. Generalise `openRequest` (`ade/ask.go`) with recipient and
  an unsent-only flag. A sent but unconfirmed message does not block a new one.
- A fact that ended takes its unsent message away: checks no longer failed, decision changed, conflict gone, PR merged
  or closed. The pass names these per branch; `dropUnsent(taskID, branchID, kinds)` deletes the rows. New repo method
  `DropUnsent(ids)` beside `MarkUnsent`, with `delivered_at` and `sent_at` empty in its `WHERE`. Only Kira's own never
  sent notices go. The `ci.change` and `pr.change` events keep the history.
- Every pass runs this check against current snapshots, not only on a transition. So a restart cannot strand one.

## Part B: conflicts that are new

- Second item per branch in `ade_tracked_items`, key `rebase:<branch id>`, value `{"v":2,"conflict":true}`. No migration:
  the table takes any key. `pass` adds the key to `wanted`, else it would delete the row.
- Value read through `stateBoardFacts` (Part 1's reader), so message and file agree. Observe only `conflictDone`.
  `conflictChecking`, `conflictFailed`, an updating repo or a missing branch leave the stored row alone.
- None to some is a wake. Some to none drops the unsent one. Some to other files is silent. First observation is a
  baseline. A restart re-reads the stored row, so it repeats nothing.
- The compare lives in `crsnap` beside `Transitions`. `recordCRTransitions` looks up `cr:` keys only and stays as is;
  `pass` hands `rebase:` transitions to `repoWake`.
- A finished check already calls `scheduleBoard`, which reaches `boardChanged`. No new trigger. Delay: at most 30 s
  (`MinGap`). The watcher covers every live task, so a task without a state writer needs nothing extra.
- No timeline event kind for conflicts: the message is the record.

## Part C: speed

- `crSyncer` gains `watched bool` beside `focused`. Never write `focused`: the window owns it and would undo ours.
- `interval()`: watched returns `ChecksInterval` (2 min). `refreshChecks`: pending is due when focused or watched. While
  watched, drafts with `PENDING` are read too.
- `RepoEntry.WatchChecks(on bool)` sets it and rearms the timer on a change only. Setting it starts no run.
- Setter: end of `crWatcher.pass`, per repo. On when a live row has an open or draft PR with `PENDING` or `EXPECTED`
  checks and its task has a running session (`agentLive`). Off otherwise. One map of the last value per repo; a repo
  that left the board is switched off.
- Host budget: `notBefore`, `rateUntil`, `LowBudget` 200 and `MinGap` stay in force. A run is one probe (a 304 is free)
  plus one batch read of pending ids: about 30 small reads an hour per watched repo, only while checks run.
- Result: failed CI reaches the agent in about 2 min 30 s at worst, window focused or not.
- A repo without a change request index keeps the 5 min watcher pass. Known open item stays.

## Part D: parent reads a later child's folder

Possible for Claude, through its `PermissionRequest` hook. Claude calls it only when it is about to ask, and a hook may
answer allow for that one call.

- `internal/harness/claude/hooks`: add `PermissionRequest` to `hookEvents` and `eventKinds`. New
  `harness.EventReadRequest`, produced only for tool `Read` (`file_path`) and `Grep` (`path`). Any other tool, or an empty
  or relative path, decodes as not tracked. Decode the one path through a narrow type, as `promptRefs` does. `AgentEvent`
  field is `json:"-"`, never stored, logged or sent to a window. `tool_input` stays undecoded otherwise.
- `harness.Answerable` gains the event. `EncodeAnswer` gives
  `{"hookSpecificOutput":{"hookEventName":"PermissionRequest","decision":{"behavior":"allow"}}}` and nothing else. No
  `updatedPermissions`: an added directory would also open edits.
- The event ends at `Answer`. `hookhttp.Handler` and `agentrunner/host.go` `hook` do not pass it to `OnEvent` or `Deliver`.
- `Tracker.Answer` calls new dep `OnReadRequest(recordID, path) bool`. `TaskBoard` allows when the session is the task's
  own orchestrator (`orchestratorSession`) and the path is inside a folder of a live `childFolders(taskID)` read.
  Symlinks are resolved first with `evalDir` and `within` (`ade/gitintercept.go`); a path that does not resolve is not
  allowed. A link inside a child's folder that points out gets the normal prompt.
- No match, an error or Kira offline: empty answer, the normal prompt shows. Kira never answers deny (N25).
- `internal/runner/daemon/hooks.go`: add `PermissionRequest` to `decisionEvents`, fix its comment. Offline, the hook waits
  out the 2 s timeout and answers `{}`, so every prompt in a detached session shows up to 2 s later. An older running
  daemon does not wait and shows the prompt, as today.
- Glob is left out: its pattern can climb out of `path`.

What still asks: `cat` or `ls` in Bash, writes, a grandchild's folder, OpenCode sessions, children on another host. A
macOS sandbox the owner turned on fixes its read list at launch, so a later child stays unreadable there. Not widened.
One effect to know: an owner `ask` rule matching such a read is answered too, since the hook does not name the rule. An
owner `deny` rule still wins, as no prompt comes up.

Declined: a grant on the whole tasks folder (opens other tasks), typing `/add-dir` into the session (opens edits, and
fights the owner's input line), `PreToolUse` allow (runs on every call and skips owner `ask` rules everywhere).

## Reuse search

`primitives.md` read; `codegraph_explore` run on watcher, mailbox, state writer, syncer, hook path and path checks.

| Need | Hit | Use |
|---|---|---|
| Detect CI and review changes | `recordCRTransitions`, `crsnap.Transitions` (row "Task timeline") | Extend. No second detector |
| Store last conflict state | `AdeTrackedItemsRepo.Observe` | Second key in same pass |
| Deliver, queue, retry | `postMessage`, `pasteMail`, `withWaitingMail` (row "Agent mailbox") | Call, unchanged |
| Skip a duplicate | `openRequest` in `ade/ask.go` | Generalise |
| Write file first | `writeStateNow`, `writeState` | Add `build` argument |
| Read board facts | `stateBoardFacts` | Call |
| Message text | `internal/llmprompts` registry | New entry |
| Fast checks refresh | `crSyncer.interval`, `refreshChecks` | Extend. No new poller (family `polling`) |
| Answer a hook | `hookhttp.Handler`, `Answerable`, `EncodeAnswer`, `DecisionFallback` (family `hook-endpoint`) | Extend |
| Children's folders | `childFolders` | Call live |
| Path inside folder | `evalDir`, `within` in `ade/gitintercept.go` (family `path-glob`) | Call. `fileservice.Service.Resolve` needs a rooted name, the hook gives an absolute path |

No family covers message dedupe or a remembered bool; both are one call site, so no new guard. No new library: nothing
here is generic infrastructure. `lint:dup` baselines must not rise.

## Files

| Area | Files |
|---|---|
| A, B | `ade/{repowake,crwatch,ask,statefile,timeline}.go`, `crsnap/`, `storage/repos/adetaskevent.go`, `bridge/adewire/wire.go` (four `Request*` values), `internal/llmprompts/`, its settings strings and listed count |
| A, UI | `apps/kira-space-gpui/crates/kira-ade/src/activity/line.rs`, `apps/kira-space/frontend/src/ade/v2/details/timelineLine.ts`, `packages/theme/src/i18n/en.json` |
| C | `gitsession/crsync.go`, `ade/crwatch.go` |
| D | `internal/harness/{hooks.go,claude/hooks/,hookhttp/}`, `internal/runner/daemon/hooks.go`, `agentrunner/host.go`, `ade/{tracker,taskfolder}.go`, `appwire/wire.go` |

UI: the four `request` values get one timeline line each on desktop and phone, for example `Kira told the agent: CI
failed on {branch}`. The phone map is indexed by `request`, so a missing key there shows a broken line.

## Steps, one commit each

1. Probe with real `claude` first: a `Read` outside the directories, hook answers allow. Check no dialog, the read runs
   and a following `Edit` there still asks. If the CLI ignores the answer, drop Part D, keep its open item and say so.
2. `feat:` Part D.
3. `feat:` Part C.
4. `feat:` Part A with UI lines and contract (`KIRA_CONTRACT=write`).
5. `feat:` Part B.
6. `docs:` below.

## Tests

- Flow `flows/adeflow/repowake_test.go`, fake host and fake agent. One scenario: pending to failed gives an idle agent
  one message, and `state.yaml` already says failed when it arrives. New head failed again: a second. Passed: none.
  Approved and changes requested: one each. Conflict none to some: one, and none after an app restart. No session: the
  message is in the next launch. Failed then passed before a launch: the launch has none. Row with its own agent: that
  agent gets it.
- Flow `mailbox_test.go` keeps passing unchanged. `kiratimeline_test.go`: event with new head.
- UI, same result: `ade-v2-timeline.spec.ts` and phone `timeline.spec.ts` show the four lines from the `ade-timeline`
  contract the flow records.
- `crsnap/diff_test.go`: head rows and conflict rows.
- `flows/githostflow/sync_test.go`: blurred plus watched reads pending checks on `ChecksInterval`, a pending draft
  included; low budget still stops it; a focus change does not clear it.
- `hookhttp/handler_test.go` and `runner/daemon/server_test.go`: `TestHookRelayPermissionRequest` and
  `flows/adeflow/runner_mcp_test.go` now expect `{}` after the wait. Allowed read answers allow and reaches no listener.
- Flow for Part D: child made after launch. Allowed: its handover. No answer: `Edit` there, another task's folder, `..`,
  a symlink out, a spawned agent of the parent.
- Real `claude` (rows of `docs/DEV_ENVIRONMENT.md`), `-count=1`: hook row, ADE sessions row, prompt registry row.
  `TestAdeOrchestrator` drops `approvePrompts` on the woken parent and fails on any permission prompt there. Also run
  `TestAdeMailboxDelivery`.

## Docs

- `known-open-items.md`: replace "A woken parent may ask before reading a new child's files" with what still asks
  (list in Part D).
- `ade.md`: mailbox bullet (Kira notices, unsent ones dropped), tracked items. `ade-board.md`: `rebase:` item, watched
  flag. `git.md` line on pending checks. `runner.md` and `agents.md`: `PermissionRequest` is answered allow for a child
  folder read, else not answered.
- `primitives.md`: rows "Hook endpoint", "Task timeline", "Agent mailbox" name the additions. No new row.
- `docs/DEV_ENVIRONMENT.md`: test names if a real `claude` test is added.

## Verify

- `bun run check:phase <start commit>` green, `lint:dup` baselines unchanged.
- `grep` shows one caller path to `postMessage` for notices, `focused` written only in `sync`, and no `deny` in the
  `PermissionRequest` answer.
- A crash between `Observe` and the event still loses that one event and its message, as events do today. Not fixed here.
- A second "changes requested" review while the first still stands is not seen: the host's decision does not move.

## Owner sees

CI fails, a reviewer decides or the base moves into a conflict: the agent hears within minutes and looks at the file. A
parent woken by a finished child reads its handover without asking.
