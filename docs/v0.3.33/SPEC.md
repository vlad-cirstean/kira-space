# v0.3.33

Chapter v0.3.33, branch `chapter/v0.3.33`, tag `v0.3.33`. First phase `P850` (highest phase: `P849`,
chapter v0.3.32 close). Starts from `main` at v0.3.32 (`061c41790`).

Owner request 2026-12-09 (second): after P850, an in-depth code review of the ADE module, chunked by e2e
functionality (each slice traced frontend to bridge to backend to git, runner and MCP), never by file. Eight
slices, never more than 3 streams (review or fix) at once, in waves: P851-P853, then P854-P856, then
P857-P858. Per slice: one Opus reviewer (architecture/security, correctness and business logic, performance)
reports only; findings go to `plans/P<n>-findings.md`, committed before one Sonnet fixer works them. A
finding outside the slice is noted in the findings file for its owner slice, never fixed across slices.

Chapter end (owner 2026-12-09): after the last phase, the standard non-UI full run with fixes, then 2 code
review rounds (one Opus reviewer each over the whole chapter diff, Sonnet fixer after each), then the close
phase by hand, then the PR.

Owner request 2026-12-09: run the real `claude` tests after v0.3.32 and open a PR for what they find.
Run on v0.3.32 and v0.3.31: `TestAdeReviewLost` fails on both, so it predates the chapter. `TestAdeManualSession`,
`TestAdeRestoreSessionContinue` and `TestAdeReviewStep` failed once at 90 to 180 s and passed on rerun
(model latency, not a regression).

| # | Phase | Status |
|---|-------|--------|
| P850: `TestAdeReviewLost` fails on real claude | Root-cause and fix: `review_test.go:195` "condition not met within 3m0s" on v0.3.31 and v0.3.32. Fix the product bug, or the test if the test is wrong. Rerun `TestAdeReviewStep|TestAdeReviewLost` with `-count=1` after the fix. | Done |
| P851: ADE review: task creation and workflow engine | Slice: Create task, branch, worktree and folder; workflows, steps, run engine, runs, task workflow. Frontend: `ade/v2/{request,run,stage}` entry points. Review then fix, findings in `plans/P851-findings.md`. | Done |
| P852: ADE review: board and task state | Slice: Board state, refresh, remote, writes, status, archive, details (edit, submit, migrate, drafts), plan, queue cycle, state file and writer, task files and watch. Frontend: `ade/v2/{board,plan,details,state,status,notes,later,needs,settings,shell,panel}`, `ade/state.ts`. Review then fix, findings in `plans/P852-findings.md`. | Done |
| P853: ADE review: agent launch and sessions | Slice: Launches, sessions and stage sessions, tracker, holders, hooks, restore, recover, resume, idle watch, sandbox. Frontend: `ade/v2/{sessions,context,port}`. Review then fix, findings in `plans/P853-findings.md`. | Done |
| P854: ADE review: runner, hosts and live work | Slice: Runner runs and grants, host tasks and host link, agent runner, live work and Stop all, adoption. Frontend: host labels, hosts and Stop all surfaces under `ade/v2`. Review then fix, findings in `plans/P854-findings.md`. | Done |
| P855: ADE review: agent tools and automation | Slice: Agents and agent tools, ADE MCP tools (details, db, proof), smart steps, automation, orchestrator, setup. Frontend: `ade/v2/{agents,automation,services}`. Review then fix, findings in `plans/P855-findings.md`. | Done |
| P856: ADE review: review flow | Slice: Review, review step, comments, send, sync, working copy. Frontend: `ade/v2/review`. Review then fix, findings in `plans/P856-findings.md`. | Done |
| P857: ADE review: git, rebase and delivery | Slice: Rebase (check, prompt, verify), git intercept, repo, facts, push, merge and PR, handover, deploy. Frontend: `ade/v2/{pr,pushMerge,repos}`. Review then fix, findings in `plans/P857-findings.md`. | Done |
| P858: ADE review: links, artifacts and files | Slice: Links, Jira and found links, artifacts and artifact host, files window and disk changes, updates, repo config. Frontend: `ade/v2/{links,artifacts,files,updates,jira}`. Review then fix, findings in `plans/P858-findings.md`. | Done |
| P859: SlickGrid scroll smoothness, both axes | Owner 2026-12-09: the v0.3.32 P848 fix helped a lot, but scroll is still choppy, especially horizontal, on both axes. Find the remaining per-frame cost (layout, paint, row and cell rendering, scroll handlers, column virtualisation, `will-change` and layers) with a real CDP trace, then fix. Plan from measured evidence. Owner judges feel on a real Mac. Runs after the ADE review waves (stream slot), own Opus plan. | Done |

### P850 Result

Cause: test bug, no product change. Implement brief ran git inside `sh -c` via Bash, against step prompt's git-through-exec rule. Haiku split the command, its bare `printf > notes.txt` needed approval, and `Write` was not in `allowed_tools`. Implement run ended `stuck`; `startReview` waited the full 3m. `TestAdeReviewStep` shared the cause.

Fix (`apps/kira-space/tests/claude/review_test.go`, commit 3f6bb8a0a): implement step allows `Write`, `Edit`; prompt writes file via Write, runs git via exec. `startReview` fails fast with run state, note and log tail when implement run is `stuck` or `failed`.

Verification:
- `bun run lint:claude`: 0 issues.
- `bun run test:claude -count=1 -run 'TestAdeReviewStep|TestAdeReviewLost'`, run 1: PASS (73.6 s, 0.0466 USD).
- Same, run 2: PASS (67.5 s, 0.0435 USD).
| P860: Agent prepares SQL, API calls and scripts for the user to run | Owner 2026-12-09: the agent hands the user things to run and inspect themselves, instead of running them (the approval prompt flow, but the user executes and reads the results). Small addition beside the existing agent tools, not a new tool family: one prepare action per module that opens a new tab in its module. API: the agent passes a curl, the API module parses it into a request tab (existing curl parser). SQL: opens verbatim (ad litteram) in a new SQL tab on the named connection. Script: opens verbatim in a new script tab. The agent never executes and gets back only "prepared". Reuse the existing tab-opening, curl-parse and agent MCP plumbing; ships with the e2e split (backend flow test and UI spec asserting the tab opens with the same content). Own Opus plan decides names, connection and target resolution, where an agent without a window opens the tab, and refusals. | Done |
| P861: Edit files in both file viewers | Owner 2026-12-09: the viewer for external files and the viewer for a project file in a worktree become editable. Plain text edit only: no parsing, no new modules or language services, no autocomplete beyond what Monaco gives generically (generic tokenisation, if Monaco already ships it). No autosave. A banner with a Save button shows while the file is modified (design from shadcn-vue and Tailwind, find one that looks good; Discard stays out unless the plan finds it needed), plus Cmd/Ctrl+S via the existing shortcut system. Own Opus plan decides write path (go through `internal/fileservice`), conflict with disk changes while editing, binary and large-file refusals, unsaved-close prompt, and where the worktree viewer writes (task folder, host or runner tasks included or refused by name). Ships with the e2e split: backend flow test for the write and a UI spec for edit, banner, Save and Cmd+S asserting the same file content. | Done |
| P862 Part 1: Environments backend module, data move and migration | New `internal/environments` replaces `apivars` and the environment half of `apifiles`; migration `0128`, one-shot file move, `EnvironmentsService`, flow test and migration test. UI rewired, behavior unchanged. Plan: `plans/P862.md` Part 1. | Done |
| P862 Part 2: One environments store, picker and editor; API adoption | One Pinia store, one picker and editor; API collections and scratch tabs bind `off`, `active` or a pinned environment; UI spec asserts the resolved values. Plan: `plans/P862.md` Part 2. | Done |
| P862 Part 3: Scripts and ADE script references adopt environments | Run files get an `environment` binding; shell scripts get env vars, smart scripts plain values only; MCP run of an environment-bound script with secrets asks approval; flow test and UI spec. Plan: `plans/P862.md` Part 3. | Done |
| P863: Task files window and external-open polish | Owner 2026-12-09, three small fixes. (1) `.env` files do not show in the task Files window (the ADE task file viewer): find why (ignore rules, dotfile filtering, tree or search listing) and show them, while `.git` stays refused. (2) "Open in Finder" and "Open in VS Code" move into the task's More options menu, immediately after the Files button. (3) The Files button gets a different icon and a text label. Own Opus plan decides the cause of the hidden `.env` files, the exact menu order and icon, and whether the existing actions move or duplicate (move: never duplicate). Ships with the e2e split where behaviour changes (backend flow test for the `.env` listing, UI spec for the menu order, icon, label and `.env` row asserting the same result). | Done |
| P864: Close chapter v0.3.33 | Owner 2026-12-09 chapter end: non-UI full run, 2 code review rounds, close by hand, PR. Result below. | Done |

### P851 Result

Review: base `9318d33e1`, 10 findings (2 important, 5 moderate, 3 nit) plus 1 handoff to P853. All fixed
except as noted. Commits on the chapter branch (rebased from `stream/v0333-p851`).

- P851-01: script placeholders reach `sh` as env vars (`"${KIRA_VAR_X}"`), so a hostile task title stays data.
  `TestScriptCommandValuesStayData` runs real `sh`.
- P851-02 and -06: a remote-only branch seeds the host from its own tip; the reseed no longer fetches into the
  checked-out branch; the repo lock covers only the git parts, the seed has its own host and repo key.
  `TestHostTaskRemoteOnlyBranch`.
- P851-03, -07, -08: `retryRun` re-reads under the lock; `SetTaskWorkflow` refuses while archiving or a TUI
  session is bound; a failed outcome write retries 3 times.
- P851-04, -10: the Run dialog and quick action send the shown step; a missing entry step shows "Step removed"
  in both Go and TS.
- P851-05: start point checked before the detach; `undoDetach` restores the old branch row and worktree when
  the new branch fails. Not re-linked: dependents the detach freed in the non-fill case.
  `TestSetTaskBranchFailureKeepsOldBranch`.
- P851-09: `lastRunOf` reads one row. Decision: `wireTask`'s other reads scale with board size, not task
  history, so they stay.
- Checks: Go build, vet and tests for `internal/ade`, `internal/storage/repos`, `internal/hosts/...`; full
  `adeflow` passed except `TestHostOffline` once under load, which passed alone with `-count=2`; 32 Playwright
  specs (`ade-v2-run`, `ade-v2-repo-required`). Not run: full UI suite, `lint:go`, `lint:dup` (chapter-end run
  and CI cover them).

### P852 Result

Review: 18 findings, all fixed.

- Queue cycle check is a DFS under `queueMu` with a visited set; archive releases the task's queue slot.
- Task watch attributes a save to the agent only inside its tool window (`Tracker.ToolWindow`).
- Handover update carries `seenAt` (`ErrHandoverChanged`); plan write carries the order rev it started from
  (`repos.PlanRev`, `ErrPlanChanged`), with flow test and UI spec.
- Archived history is its own read (`/api/ade/history`), refetched only on a flagged push.
- Frontend: `adeTaskFailures` Pinia store, `usePlanModel` `CtxIndex`; idlewatch size/mtime check (P853 handoff).
- P852-06 only partly addressed.
- Checks: Go tests for ade, bridge, mobileweb, storage, flowharness, adeflow, journeyflow, mobileflow; typechecks;
  143 unit tests; 85 `ui` plus 61 `mobile-ios` Playwright specs; `lint:go`, `lint:dup` clean. Not run:
  `ade-mobile-approval`, visual, ui-timing, screenshots.

### P853 Result

Review: base `3d90d0c49`, 9 findings (2 important, 2 moderate, 5 nit) plus 1 handoff to P852 (idlewatch, fixed
there). All fixed.

- P853-02: `Compose` failure releases the launch (grant, MCP config, isolation dir, sandbox) through
  `OnTUIStopped`; skipped for `ErrSessionRunning`, where the winning session owns the binding. Test covers the
  tracker half only (`TestTracker_ComposeFailureReleasesLaunch`).
- P853-03: hook and statusline token is a per-terminal HMAC bound to `X-Kira-Terminal`; `TestTokenBoundToTerminal`.
  Runner relay untouched.
- P853-04: take over of a sandboxed headless step run keeps the sandbox (`TestSandboxHeadlessTakeOver`). Not
  covered: a headless rebase run stays unsandboxed (its step is not in the workflow).
- P853-01: dropped the unread `CwdMissing` stat; sessions push goes through `createRefetchGate`. `ListTask`
  stays unbounded (UI lists all sessions).
- P853-05, -06, -07, -08, -09: stage move drops pending launches; superseded resume finishes its op-log entry;
  port dialogs ignore late previews; `Recover` keeps reattached TUI MCP configs; `SessionStart` queries one id
  (no new index, no migration). No dedicated tests for 05, 07.
- Checks: Go build; tests for `internal/ade`, `flows/adeflow`, `storage/repos`, `internal/harness/...`,
  `internal/localsock`; `harnessflow`; 68 Playwright specs across sandbox, session, stage and port; real
  `claude` rows for hooks, config isolation and ADE runs and sessions, all passed with no skips. Not run: full
  UI suite, `lint:go`, `lint:dup`.

### P854 Result

Review: base `5c4d42a80`, 15 findings (2 important, 8 moderate, 5 nit). All fixed.

- P854-01 (+06, 07, 08): host agents and headless runs reattach after an app restart (`Fleet.Rejoin`,
  `hostOf` falls back to the owning session row, partial `HeldRuns` tolerated, rowless runs dropped, nil
  release no longer panics). Stop all and Keep running see host runs. A host unreachable at boot is skipped; its
  runs go stuck via Recover.
- P854-02: stopping a host from Settings ends its work first (`HostsService.StopWork`); `settleAgent` treats
  `ErrDetached` as lost unless the board is quitting (`AdeBoard.BeginQuit()` before `HostsMgr.Close()`).
- P854-03: bundle seed streams past the upload cap (`WriteStream`, `MaxUpload` 8 GiB). Finding nuance: `--depth`
  was already passed; the faults were buffering and the 64 MiB cap.
- P854-04, -05: `ServePack` allows upload-pack only; routed pushes need an owned task branch and refuse the
  default branch.
- P854-09, -10, -11: removed host drops its stores, shipped files (`Remote.Unship`) and `<Home>/hosts/<id>`.
- P854-12: deviation from the fix direction: the container is not stopped on a failed Check (the real
  `TestCompleteAlpine` execs into it); Stop is allowed in `error` instead.
- P854-13, -14, -15: task cache index saved in batches; Hosts pane errors reset per action and name the host;
  `stopcli.Home` finds `/kira/work/runner`.
- Checks: `go test` for hosts, bridge, appwire, storage/repos, adeflow `Host*` and the runner subsets;
  `go test -race` on every `internal/runner/...` package; vet; typecheck:web and :tests; `hosts.spec.ts`
  12/12; real `claude` ADE row passed. Not run: Docker tests, full non-UI suite.
- Carried to the chapter lint pass, from P851 commits: `ineffassign` at `ade/hosttask.go:170`, `lint:dup`
  `family.spawn` 58 over 57 and `family.sql-ident` 10 over 9 from `ade/vars.go:40`.

### P855 Result

Review: 7 findings, all fixed.

- P855-01: proof approval carries a content-hash token (Propose reuses revision numbers); stale token gets
  `E_CONFLICT`, UI keeps the card. Flow test `stale_test.go`, UI spec `approvals-proof-stale`.
- P855-02, -06: scheduled start and Run now share `startOnce` under `startMu`; missed fires record a skipped
  row; scripts dispatch off the loop with a per-script busy guard. Also deflaked `TestScheduleRestart`.
- P855-03: `step.finish` slot claimed before side effects, freed on refusal or failure.
- P855-04: cap of 3 open `create_task` approvals per orchestrator.
- P855-05: DB audit list returns newest 200 plus total, "Show older calls" widens by 200, refetch scoped to
  the pushed task. No retention code: `StartCall` cap of 2000 and the task FK cascade already bound the table.
  Wails bindings are gitignored; a regeneration must yield `DbAuditArgs{taskId, limit}` and `total`.
- P855-07: git-scope DB session without git exec gets no tools.
- Checks: Go tests for agentmcp (`-race`), ade, repos, dbmcp, bridge, scriptruns, adeflow, proofflow, termflow;
  Playwright `ade-v2-db-audit`, `approvals-proof-stale`; typecheck; `lint:rules`; real `claude` rows (DB and
  ADE runs) all passed. `lint:go`/`lint:dup` hits at the time were P851/P853 code, fixed in the chapter.

### P856 Result

Review: 12 findings (2 important, 7 moderate, 3 nit), all fixed.

- P856-01: comment writes (including agent replies) push `ReviewEvent` on `ChannelReview` via a `gitreview.Store`
  `OnComments` hook; the review window refetches and repaints, across windows.
- P856-02: round and forward prompts show each comment's projected line plus a stale marker.
- P856-03: `Store.AdoptSession` renames the session when the branch spelling changes; the window refetches its
  target on board and review events. `reviewMoved` does not compare `tgt.Branch` (needs git under the lock).
- P856-04: review steps on host tasks are refused up front (`checkWorkflowHost`).
- P856-05, -06: forward refused while a round is live; `MarkSent` matches the sent body, so an edited comment
  stays open.
- P856-07: archive unpins, restore re-pins. P856-08: fallback runs outside the task lock, sends open comments
  only, skipped when none remain.
- P856-09, -10, -12: working-review reads memoized (stat-gated hash, worktree-only reads), `roundCommits` uses
  the cached range count, review-step refetch key narrowed. Frontend invalidation not narrowed.
- P856-11: round bookkeeping split into `prepareRound`/`commitRound`; an `InsertRun` failure after the bump is
  narrower but still possible.
- Checks: Go tests for gitreview, ade, codeworkspace, bridge, appwire, llmprompts and `flows/...` (two load
  timeouts passed alone); 188 Playwright `ui` specs; `lint:go`, typechecks clean. Not run: visual suites.

### P857 Result

Review: 14 findings (1 important, 8 moderate, 5 nit), all fixed.

- P857-01: Merge dialog prompt moved into the registry (`ade.merge.prompt`, golden files, budget line); an
  in-memory merge grant (`BeginMerge`/`EndMerge`, cleared by `RecordMerge`, 6 h expiry) lets the agent fetch,
  add a target worktree, merge, commit and push only the target. `state.yaml` emits `repos[].nextWorktree` while
  the grant holds (found by the real-claude run). `TestGitExecMerge`, real `TestAdeMergePrompt`.
- P857-02: `writeLinks` takes `queueMu` and re-runs the cycle check for `SetBranchBase`, `storeRebaseBase` and
  `ChangeBase`; `TestBaseLinkCycles`.
- P857-03, -04: no path holds two task mutexes (`gateForeignStack` one at a time); per-repo `rebaseStartMu`
  makes the claim atomic. `RunningRebaseOn` still counts only `running` runs: an orphan `pending` row would
  block a branch forever. `TestRebaseClaimsStackOnce`.
- P857-05, -06: `ForcePush` refuses non-live, non-mine, archived, host-task and run-held branches; exec delete
  gate needs this task's branch row or its upstream.
- P857-07, -08: `RunGit` skips `repoMutex` for reads and releases it around fetch, pull and push (pull goes
  through the write gate); rebase verification runs outside the task mutex.
- P857-09, -10, -12, -13, -14: cached ancestor and range counts, archived handovers refused, `repoConfig`
  cache, base-name stack parent edge, dead PR glyph states dropped.
- P857-11: server swaps the predicted worktree path for the created folder (server-replace, not a wire field).
- Checks: Go tests for ade, bridge, llmprompts, execcmd, storage, full adeflow; 134 targeted `ui` specs, unit
  `ade-v2-dialog`; all `ade-*` ran 861 pass, 6 load failures that passed at `--workers=2`; `lint:go`,
  `lint:dup` clean (a `workingHashMemo` rename cleared a cache-family overage); real `claude` ADE rows passed.
  Not rerun after the final rebase: Go suites other than adeflow, `lint:go`, real `claude`. Not run: visual.

### P858 Result

Review: 9 findings (3 moderate, 6 nit), all fixed.

- P858-01, -04, -05: link duplicates compare in the store's normalized form (`NormalizeArtifactURL`);
  editing a slot to an already shown link is refused; re-adding a stored URL returns `known` and leaves the row
  (no title or history refresh).
- P858-02, -08: tracked update pass uses `Observe`, reading each row inside the write transaction, so a
  mid-pass mark-seen survives; mark-seen carries `observedAt` and acknowledges only what the user saw
  (`observedAt` required, 0 marks nothing).
- P858-03: Jira text for a new task parses in the backend (`jiraText`, `ParseJiraRef`); `jira.ts` deleted;
  non-ticket URLs refused with `backend.space.ade.jiraNotIssue.body`. Wails bindings are gitignored; wire types
  hand-updated.
- P858-06: found links read at most the row cap of handovers.
- P858-07: timer-driven update passes reuse the board snapshot; a pass after a board push still rebuilds.
- P858-09: failed folder import keeps the stored folder watched.
- Renamed `AdePortDialogShell.vue` to `AdePortFrame.vue`: the `lint:dup` dialog family counts by file name.
- Checks: Go tests for ade, bridge, storage, agentmcp, adeflow, configsyncflow; 108 Playwright `ui` specs
  (3 load flakes, pass on lone rerun); `lint:go`, `lint:dup`, typechecks clean. Not run: visual suites.

### P859 Result

Plan: `docs/v0.3.33/plans/P859.md`, from a real CDP trace. Root cause: `pinGutter` wrote the inherited custom
property `--kira-gutter-x` on every `scrollLeft` change; every child restyled (about 1,800 nodes for 765 cells)
and the next `scrollTop` read forced that inside the scroll handler. Also hit mostly-vertical scrolls that drift
sideways.

- Fix: inline `translateX` on mounted gutter cells (`placeGutterCells`, through `getCellNode(row, 0)` since
  `cellNodesByColumnIdx` fills lazily); no writes in the sticky phase; cleared on entering sticky, written once
  at unstick; new rows placed after `super.render()`.
- Guard: `slick-grid-layers.spec.ts` counts restyled elements per sideways and diagonal step (1,746 on base,
  limit 204); shown failing on base. Probe `tests/perf/studio/grid-axis-scroll.spec.ts` reports only. `docs/PERF.md`
  2.19, `docs/architecture/overview.md` updated.
- WebKitGTK probe, mean ms per scroll event, loaded sandbox: horizontal 77 to 4, diagonal 100 to 17, vertical
  27 to 22 (unchanged). Plan numbers (quieter run): horizontal 62 to 1.4-2.5, diagonal 100 to 8.
- Pure vertical has no fix: overscan, flex to block and mouse-event skips measured as noise. Not invented.
- Not WKWebView and not a Mac: owner judges feel on a real Mac (sideways, drifting vertical, diagonal flings on
  the 1000x61 grid and a 10,000-row result; unstick frame at gesture end).
- Checks: `ui` grid specs 82 passed (2 load flakes passed alone); `ui-heap` 2; `ui-timing` 11; typechecks, lint
  rules clean. `lint:dup` `family.cache` 122 vs 121 predates P859 (same on its base); handled at chapter end.
  Not run: `visual`.

### P860 Result

Plan: `plans/P860.md`. One new Studio MCP tool `prepare` (`kind` sql, curl or script; `text`; `connectionId` and
`path` for sql only). Returns `prepared` and nothing else; the agent never executes.

- Delivery: new prompt kind `prepared` through the existing prompt router; content held in memory by new
  `internal/prepared` (16 items, 4 MiB pending, 256 KiB per text), taken once by the window through
  `PreparedService.Take`. No window open: the item waits. No approval; the notification shows the title only.
- Tabs: `PreparedTabsHost` waits while the user types, then switches module and opens the tab. SQL opens
  verbatim in a console tab (never connects or runs); curl parses into an API request tab, or opens the Import
  curl dialog prefilled when it fails to parse; script opens a plain shell terminal tab with `PreparedScriptBar`
  (Copy, Insert, Dismiss; Insert uses bracketed paste and never sends Enter).
- Refusals: empty, over 256 KiB, invalid UTF-8, NUL; unknown, unexposed or console-less connection; curl that is
  not one plain `curl` command; `connectionId`/`path` on curl or script; full queue.
- Tool-list token budget raised from the cap to the measured 5156 (new tool description).
- Tests: flow test `dbmcpflow/e2e_prepare_test.go` with contract `dbmcp-prepare.json`; UI spec
  `mcp-prepare.spec.ts` (4); real `claude` test `TestDbMcpPrepareThroughClaude` (`run_query` called 0 times).
- Checks: Go tests for bridge, adewire, appwire, dbmcp, prompts, llmprompts, full dbmcpflow; 64 Playwright specs;
  `lint:go`, `lint:dup`, `lint:dead`, `lint:dead:go`, typechecks clean; `test:claude:db` passed (one
  `TestStudioMcpTasksThroughClaude` model flake passed on rerun). Not run: visual, wider non-UI suite.

### P861 Result

Plan: `plans/P861.md`. Both viewers edit as plain Monaco; no autosave; banner with Save; Cmd/Ctrl+S through the
shortcut system. Opened (outside-repo) files and ADE task worktree files are new; repo files reuse the shared path.

- Write path: shared guards in `codeworkspace` (`ErrBinary` NUL in first 8 KiB, `ErrGitDir`/`InGitDir`, one
  `saveMu`, `FileContent.notUtf8`); `bridge/editwrite.go` maps errors for all three write services.
  `OpenedFilesService.Write` allows only delivered paths (cleared on `Forget`), else E_FORBIDDEN.
  `AdeTaskService.TaskFileWrite` refuses `.git` paths first and host tasks by name.
- Frontend: `FileEditIo` (`repoFileIo`, `localFileIo`, `taskFileIo`), `FileEditStrips.vue`, `always` mode in
  `useFileEdit`, shared `useEditorMount`. Task viewer asks to discard on opening another file, hit or branch;
  Cancel keeps the draft. Host tasks stay read only.
- Beyond the row: window-close hold (`kira:window:closeHeld`, `SetUnsaved`, `CloseDiscarding`), quit gate counts
  unsaved files and `QuitPrompt` gains "Discard and quit"; `.git` and NUL refusals also apply to repo-file saves.
  Close prompt copy under `space.windowClose.*` (rule U182).
- Tests: Go flows `opened-file-edit`, `ade-task-file-edit`, `unsaved-close` contracts; UI specs
  `opened-file-edit.spec.ts` (4), `ade-v2-task-file-edit.spec.ts` (5) on the same contracts. Specs type at buffer end.
- Checks: Go tests 529 in 10 packages, `go vet`, `lint:go`, `bun run lint`, `lint:dup` in baseline, 50 targeted
  specs. Load flakes passed alone: `TestStageHandover`, three `ade-v2` specs. Not run: real claude (no Claude code
  touched), visual, ui-timing, `lint:dead`, `lint:cycles`, `lint:licenses`, full Go suite.

### P862 Part 1 Result

Plan: `plans/P862.md`. Backend only; UI behaviour unchanged.

- New `internal/environments`: env files, bindings, `Resolve`, `Effective`, `EffectiveFor` (honours the collection
  binding; added beyond the plan). `shared.go` holds helpers shared with `apifiles` (InTx, SecretCatalog, RowStem,
  StartFolder). `migrate.go` one-shot `MoveFromAPI`, marked drop at v0.4.0; migration `0128_p862_environments.sql`.
- Bridge: `EnvironmentsService`, `VariablesEditService` (Edit/Unlock); `apiconfig`, `apidata`, `collections`, `http`
  updated; secrets owner-scoped (`environments` or `api`); event `kira:environments:changed` (payload as
  `kira:api:dataChanged`). Seeded collections write `environment: active`. Config sync gains an `environments` module.
- Renderer substitutes plain values from `Effective`; secrets resolve in Go only; a higher-layer secret shadows lower
  layers. Bindings in collection files: off, active or pinned stem.
- Tests: `envflow`, `configsyncflow`, storage migration test, contract `environments-resolve.json` (UI half
  `environments-resolve.spec.ts` is Part 2). Docs: `docs/architecture/environments.md` plus topic updates.
- Chapter regressions fixed on the way: `EndMerge` flow (in `TestGitExecMerge`), `llmpromptsflow` count 129
  (P857 and P860 entries), `proof/service.go` G1 via `ipcerr.Contract`.
- Checks: full Go run 154 packages ok before final fixes, then touched packages and the three fixes rerun; `lint:go`,
  `lint:dead:go`, `lint:deps`, `lint:dup` (baseline lowered, go.prod 723), `bun run lint`, typechecks clean; 130 UI
  specs (`studio/api-*`, collections, http-variables, config-sync*). Not run: other UI, visual, real claude, second
  full Go run. `UnusedSecrets` owner is a heuristic (`ownerOf`).

### P862 Part 2 Result

Plan: `plans/P862.md`. One environments UI, API adopts it.

- Frontend (`packages/workbench/src/environments/` plus app seam): `useEnvironmentsStore` (active selection and
  per-tab override), TanStack queries, `EnvironmentPicker` (modes `active` and `binding`), status item, editor tab
  `environments-editor` (legacy `environments` tab kind maps to it), `EnvironmentFileEditor` mounted in
  `ApiDialogs`, shortcut `app.environments` with Go menu accelerator.
- API adoption: HTTP and gRPC use the binding picker; `effectiveForSend`; `EnvironmentSelect.vue` and
  `mergeVariableRows` deleted (Go merges; first duplicate wins, covered by `effective_test.go`, so
  `api-variables-duplicate-names.spec.ts` was deleted). Scratch tabs default to `off`; `CreateCollection` writes no
  `environment` key; imported collections still write `active`. New backend `SetCollectionEnvironment` and
  `CollectionsService.SetEnvironment`; bad binding returns `E_CONTRACT`; pinned stem naming no environment
  resolves to none; incognito pick overrides only the `active` binding.
- Bug caught: rebinding a collection did not refresh effective values; `invalidateEffective()` after rebind.
- Tests: UI spec `environments-resolve.spec.ts` (5) on contract `environments-resolve.json`; Go flow records
  `List#none-active`, `#staging-active`; many API specs ported to bindings (`bindActiveEnvironment` helper);
  `go-ts-api-parity` and `http-substitution` pointed at `internal/environments`; `harness_test` count 60.
- Checks: `lint:dup` (two shared-builder refactors, baseline lowered), `lint:dead`, `lint:dead:go`, `lint:go`,
  `bun run lint`, build, vet, `test:unit` 2049; Go tests for touched packages; Playwright 326 specs (one
  `ade-v2-panel-forward` load flake passed 3 of 3 alone). `TestHostStopSettlesRuns` passed alone. Not run:
  visual, ui-timing, full Go suite.
- Deviations: `effectiveForSend.ts` replaces `collectionVariables.ts`; seam has no `onChanged` (pushes via
  `initApiDataSync`); `variables*Environment` control names kept; `RequestVariablesPanel` keeps per-owner rows;
  `ChannelApiEnvironments` kept; tab title keeps `common.module.variables.label`.

### P862 Part 3 Result

Plan: `plans/P862.md`. Scripts and ADE script references read environments.

- Run files carry `environment` (`off`, `active` or pinned id); the script form has the Environment picker.
  `environments.Service.RunEnv` feeds `scriptruns` and ADE script references through the `scripts.EnvSource` seam
  (types `RunEnv`, `RunEnvVar`, `EnvSource` live in `internal/scripts`). Shell scripts get exportable variables
  including secrets; smart scripts get plain values only. Environment variables come first so `KIRA_*` wins;
  secrets go through the masker. ADE script refs inherit the script's own binding.
- Preview lists environment rows and a skipped-variables line (`Preview.EnvSkipped`, `Preview.EnvSecret`, beyond
  the plan). Dangling pin blocks the run: "environment ghost no longer exists".
- MCP `run_script` of a script whose environment holds a secret always asks approval, even with `mcp.run: allow`.
- Tokenless terminal launch (script with no params, no run dialog) plans the run itself when bound.
- Known limit in `known-open-items.md`: a transformed secret (base64) is not masked.
- Tests: `envflow.TestRunsEnvironment`, `dbmcpflow.TestDbMcpScriptEnvironmentApproval`,
  `adeflow.TestRepoScriptPrepareRunEnvironment`; UI spec `automations-environment.spec.ts` (4) on the shared
  contract; 12 existing script contracts regenerated (`environment: "off"`, `envSkipped: []`, `envSecret: false`).
  `validPlace` split out of `CustomScriptFields.Validate` for the gocognit limit.
- Checks: `lint:dup`, `lint:dead`, `lint:dead:go`, `lint:go`, `bun run lint`, build, vet, `test:unit` 2049, Go tests
  for scripts, scriptruns, environments, ade, dbmcp, bridge, appwire, envflow, termflow, adeflow, dbmcpflow; 163 UI
  specs. Not run: full Playwright, visual, ui-timing, e2e-real, tests/claude.

### P863 Result

Plans: `plans/P863.md`, `P863-listing.md` (owner dropped git from the Files window), `P863-search-lib.md` (no library
adopted). Owner decisions during the phase shaped the scope below.

- Listing reads disk, not git: lazy tree (`ListDir` per expanded folder), backend name filter `TaskFilesFind`,
  separate badge query `TaskFilesStatus`. `enumerate.go`, `ListFiles` and the old listing types are gone. `.env`,
  `node_modules` and `.git` list.
- `.git`: listed, readable, searchable. A `.git` directory writes with no confirmation; a `.git` that is a file
  (linked worktree pointer) and any path under it is read-only (`ErrGitFile`, `E_BAD_REQUEST`, viewer read-only
  strip). Decided by a stat of the root `.git` entry. Linked worktrees do not reach the real hooks (known open item).
- Content search: new leaf package `internal/filesearch` (`Search`, `Find` over `fileservice`), reusable. Reads
  everything on disk (no skip list, no gitignore, no toggle); only binary content is skipped (8 KiB NUL sniff).
  `errgroup` with `NumCPU` workers, unordered (20k small files: 1.5x to 2.4x faster than sequential, kept despite the
  plan saying sequential). ASCII case-fold prefilter, equivalent to `(?i)` RE2 by test. No new dependency.
- Menu and buttons: Open in Finder and Open in VS Code in the task More menu (also kept in the Files window header
  by owner request); Files button labelled with codicon `list-tree`; toolbar buttons share one look via
  `TooltipIconButton` text variant.
- Tests: flow `TestTaskFilesEnv` and `TestTaskFiles` on contract `ade-task-files` (checked against `os.ReadDir`),
  UI specs `ade-v2-task-files`, `ade-v2-task-files-window` on the same contract; `read#gitFile` and
  `TaskFileWrite#gitFile` keys.
- Checks: Go tests for fileservice, filesearch, codeworkspace, bridge, ade, adeflow, repoflow; build, vet, `lint:go`,
  `bun run lint`, `lint:dup`, `lint:dead`, `lint:dead:go`, `lint:licenses`, `lint:deps`, `audit:go`, `test:unit`;
  75 UI specs. After the rebase over the host-label change: build, typecheck, `bun run lint` and the Go tests for
  filesearch, codeworkspace, hosts and repoflow rerun clean. Not run: visual, screenshots, real-container, e2e-real,
  tests/claude. The chapter full run predates P863.

### P864 Result

Close by hand, no planner, no plan file.

- Non-UI full run: done before P863. It predates P863, the title-bar change and the host labels.
- After P863 only these reran: `go build`, typechecks, `bun run lint`, Go tests for `filesearch`, `codeworkspace`,
  `hosts`, `repoflow`.
- Code review: 2 rounds. Round 1: 6 findings. Round 2: 6 findings. All fixed; findings docs removed. Review fixes
  ran only targeted Go tests, lint and typecheck.
- Not run at chapter end, owner decision: UI suites (`ui`, `visual`, `ui-timing`, screenshots) and Playwright. Left
  to PR CI.

### Small fixes without a phase (owner, 2026-12-09)

- Title-bar traffic-light inset 82px to 84px (`6405baf8f`); not measured on a Mac.
- Host labels shortened and remote Docker marked "{name} · remote" (`39779ed50`); `common.local.label` replaces two
  "Local" keys; switching Docker context does not push the hosts list until the next host state change.
