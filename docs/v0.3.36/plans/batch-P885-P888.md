# Batch: P885 with P886 and P887 Part 1

Owner 2026-12-12: work 3 phases in parallel. Stream A (P885) already runs in
`.claude/worktrees/v0336` on `chapter/v0.3.36`. This plan decides streams B and C, from SPEC rows as of
`d6bab8078` (nine area simplifications folded into P886 to P889).

## Decision

| Stream | Phase | Runs |
|---|---|---|
| A | P885 | now, running |
| B | P886 (whole row, folds (a) and (b) included) | now; fold (a) task files starts only after A lands (see B order) |
| C | P887 Part 1: playbooks (format, storage, YAML import, markdown editor) | now, only if the split below is accepted |
| - | P887 Part 2, P888, P889, P890 | sequential after B and C land, table order |

Without the P887 split, only B runs beside A. Whole P887 and P888 cannot batch: see Dependencies.

## Dependencies (why not P887 whole, why not P888)

- P887 stop gate: `step.finish` "delivered to the orchestrator as a message", decisions "logged in the
  timeline". Needs P886 mailbox and timeline code. A contract alone leaves C with no mailbox to call:
  stubs. Out.
- P887 fold (a), one source for agent-facing prompts: generates `headless.space.suffix`,
  `space.compact.reminder`, task prompt and tool descriptions. A rewrites those texts now (P885 commit
  7); B adds state action lines and step agent text. Same entries, semantic overlap. Must follow A and B.
- P887 fold (b), common Claude/opencode hook interface: `internal/harness/claude/settings.go`
  (`buildSettings`, `Reminder` as `SessionStart` `compact` hook), opencode hooks. Goes with the stop
  gate; it is the gate's seam. Today hook bodies are one-way (`hooks/http.go` `handleHook` answers 200,
  no decision): the gate needs a new synchronous Stop decision. Part 2.
- P888: messages to the orchestrator (P886 mailbox), Kira requests and restarts logged (P886 timeline),
  restart injects timeline summary and open mailbox items, "step agents get the powers from P886 only".
  Folds (a) thin exec git allow-list and (b) watcher shrink are gated on P885 landing. Every part
  depends on B or A. No split helps.
- P886 vs P885: no ordering dependency for timeline, mailbox, new state actions, task kind collapse. B
  adds rows to the `state` registry A already extended (`3a5f7143c`); A's remaining commits (lease,
  clone, prompt texts, tests, docs) touch none of B's new code. One semantic overlap: A's clone commit
  adds a clone folder field to `ade/statefile.go` and `clones/` cleanup in `archive.go`; B fold (a)
  restructures `state.yaml`. Handled by B's internal order, not by contract.
- P887 Part 1 vs P885 and P886: playbooks touch the workflows config folder, its store, import and
  editor. Neither A nor B touches them. Only shared: one UI spec with A (literal prompt preview
  expectations), en.json, wire, bridge with B. No ordering dependency, given the contract below.

## SPEC change proposals (orchestrator applies; this plan does not edit SPEC.md)

1. Split P887: `P887 Part 1: Playbooks` (format, storage in `<home>/config/workflows`, YAML import,
   markdown editor replaces the graph editor) and `P887 Part 2: Stop gate, hook interface, one prompt
   source` (rest of the row, folds (a) and (b)). Part 2's planner may split again under the same rule.
2. Move from P886 to P887 Part 2: "at most flags it off-playbook" and the timeline event "divergence
   accepted or skipped with reason". Both need playbook phases and the orchestrator decision flow of
   Part 2. P886 has no producer for them; shipping the event kind alone is unused scaffolding.
3. Move from P886 to P888: the timeline event "Kira requests". Its only producer is P888 (Kira actions
   as messages). P886 keeps the `message` event, which P888 reuses with `from: kira`.

If 2 or 3 are declined, B implements them with a producer inside P886 (planner names it) or the
orchestrator says which phase owns them; never an event kind with no writer.

## Shared contract

Fixed now so B and C never meet, and so P887 Part 2 and P888 plan against stable names. B's and C's
planners refine inside these lines, never rename.

### Workflow reference (B and C)

- `state workflow.pick {workflow, reason}` records `workflow` verbatim in the timeline. No lookup, no
  refusal (Kira records, orchestrator decides). B never calls `resolveWorkflowRef` or `deps.Workflows`.
- Playbook id is the file stem in `<home>/config/workflows` (same `idPattern` as YAML ids); name is
  the playbook's title. C keeps `TaskBoard.resolveWorkflowRef(ref)` and `deps.Workflows.Get/List`
  working for the old engine and `create_task` until P889. Resolution of a picked playbook is P887
  Part 2.

### Timeline (B owns; later phases append kinds)

- Append-only per task. One event: `{id, taskId, at (unix ms), kind, actor, ...fields}`.
  `actor = {role: orchestrator|step|user|kira, sessionId?, name?}`.
- P886 kinds and fields: `step.enter {step}`, `step.finish {step, outcome: done|failed|skipped,
  reason?}`, `step.goto {from, to, reason}`, `workflow.pick {workflow, reason}`, `note {text}`,
  `handover {path}`, `message {from, to, text}`.
- Status shown = derived from the latest event. No stored status, no position key added.
- Storage (DB table or task file) is B's planner's choice, decided together with fold (a). Wire type
  `TimelineEvent` in `bridge/adewire/wire.go` and `frontend/src/ade/v2/wire.ts`.
- Later kinds: P887 Part 2 `decision {step, decision: accept|sendBack|skip|divergence, reason}`;
  P888 `restart {attempt}` and `message` with `actor.role: kira` for Kira requests.

### `state` actions (B adds; existing rows unchanged)

| Action | Args | Who |
|---|---|---|
| `step.enter` | `{step}` | orchestrator |
| `step.goto` | `{to, reason}` | orchestrator |
| `workflow.pick` | `{workflow, reason}` | orchestrator |
| `step.finish` | existing fields; `status` adds `skipped`, `reason` required for it | orchestrator, step |
| `note.add` | `{text}` | orchestrator, step |
| `message.send` | `{to, text}` | orchestrator, step |

- Replies reuse `Item` (`StatusDone`, `StatusInvalid` with `Fix`). Never a refusal for a transition.
- Gating through `stateAction.enabled(toolSet)`; orchestrator rows use `ts.orchestrator`. B removes no
  existing action from step agents: making P885 bookkeeping actions orchestrator-only is P888.
- Old engine `step.finish` keeps its current semantics plus one timeline event.

### Mailbox (B owns)

- `to`: `orchestrator`, `user`, or an agent name. B defines a step agent's name from the session
  record; P888's `agent.spawn {name}` registers under the same name space.
- Delivery at the next turn boundary: queue per recipient session, paste through `Tracker.Send` on
  `harness.EventTurnEnd` (turn state already in `ade/tracker.go`; precedent `ade/panelforward.go`
  `ForwardPanelEdits`). No new hook seam: the synchronous Stop decision is P887 Part 2. A headless
  recipient takes no input (`launches.go` `Send`): B's planner decides queue or refuse, and says so.
- Every send logs one `message` event.

### Ownership rules on shared registries

- `internal/llmprompts/registry.go`: A owns every text it lists in P885 "Prompt texts" (suffix,
  compact reminder, sandbox note, merge prompt, `headless.tool.state`, `branch.base` line,
  `headless.space.instructions`). B adds new entries only (new `defineStateAction` rows, message
  delivery text, timeline-related text) and may edit `headless.space.files` for fold (a) after A lands.
  C adds none unless its planner names one. Goldens and `testdata/budget.tsv` are regenerated after
  each rebase, never hand-merged.
- Harness hooks (`internal/harness/**`): A owns `sandbox.go`. B and C touch nothing there.
- Exec git grammar (`execcmd/git.go`, `ade/gitintercept.go`): A only.
- Task files (`internal/taskfiles`, `ade/statefile.go`, `ade/detailshandlers.go`, `ade/taskwatch.go`):
  B, after A lands for `statefile.go` and `archive.go`.

## File ownership

Paths under `apps/kira-space/` unless rooted.

| File or area | Owner | Other streams' edit |
|---|---|---|
| `internal/execcmd/**`, `internal/dbmcp/exec_*`, `internal/ade/gitintercept.go`, `statebookkeeping.go`, `agentbase.go`, `agenttools.go`, `taskfolder.go` | A | - |
| `internal/flows/adeflow/gitexec*_test.go`, `worktreeremove_test.go`, `norepo_test.go`, `internal/flows/gitflow/**`, `internal/flowharness/smarthttp.go` | A | - |
| `/internal/harness/**`, `/internal/agentsandbox/**` | A (sandbox.go only) | - |
| `tests/claude/gitexec_test.go`, `mergeprompt_test.go`, `review_test.go`, `sandbox_test.go` | A | - |
| `internal/ade/statefile.go`, `internal/ade/archive.go` | A until it lands, then B | B fold (a) after rebase; A adds clone field and `clones/` cleanup |
| new timeline and mailbox files (`internal/ade/timeline*.go`, `mailbox*.go`, `/internal/agentmcp/timeline*.go`, `mailbox*.go`), migration if a table | B | - |
| `internal/ade/tracker.go` (turn-boundary queue), `launches.go` | B | - |
| `internal/taskfiles/**`, `internal/ade/detailshandlers.go`, `taskwatch.go`, `idlewatch.go`, `docs/architecture/task-files.md` | B | A: one `task-files.md` line (clones folder) |
| `internal/storage/model/adetask.go`, task kind users (`ade/taskcreate.go`, `/internal/agentmcp/orchestrator.go`, kind checks in frontend and mobile) | B (fold (b)) | - |
| `frontend/src/ade/v2/details/**` (timeline layer `taskChain.ts`, `AdeTimelineEntry.vue`), task window, mobile task screen | B | - |
| `internal/flows/adeflow/orchestrator_test.go`, new `timeline_test.go`, `mailbox_test.go`, `taskfiles*_test.go` | B | - |
| `tests/ui/ade-v2-details-list.spec.ts`, `ade-v2-orchestrator.spec.ts`, new timeline spec | B | - |
| `internal/adeflow/**` (workflow config package), `internal/ade/workflows.go`, `internal/configsync/modules.go` | C | - |
| `frontend/src/ade/v2/workflows/**`, `board/workflowGraph.ts`, `board/workflowForm.ts`, `state/adeWorkflowDraft.ts` | C | - |
| `internal/flows/adeflow/workflow_editor_test.go`, `workflowfiles_test.go`, `workflows_test.go`, `workflow_switch_test.go`; `tests/ui/ade-v2-workflow-*.spec.ts` | C | - |
| `tests/ui/ade-v2-workflows.spec.ts` | C | A: literal prompt preview expectations from regenerated `ade-run.json` |
| `/internal/agentmcp/state.go`, `space.go` (`SpaceTools`) | shared | A: done (`3a5f7143c`), texts only. B: append action rows, `runState` cases, interface methods |
| `/internal/agentmcp/mcp_test.go` (`fakeSpace`, `TestToolSchemaBudget`), `tests/claude/details_bench_test.go`, `details_spike_stubs_test.go` (SpaceTools fakes) | shared | A: budget ratchet. B: fake methods; re-measure and ratchet after rebase |
| `/internal/llmprompts/registry.go`, `testdata/budget.tsv`, `testdata/golden/*` | shared | per ownership rules above; regenerate after rebase |
| `/packages/theme/src/i18n/en.json` | shared | B and C add keys in own namespaces; A none expected |
| `internal/bridge/adewire/wire.go`, `frontend/src/ade/v2/wire.ts`, `frontend/src/bridge/index.ts`, `internal/bridge/adetask.go` | shared | B: timeline read, kind/role fields. C: playbook workflow methods. Additive |
| `internal/mobileweb/routes.go` | shared | B: timeline read route. C: workflows route only if its shape changes |
| `frontend/bindings/**` | generated, gitignored | regenerate in each worktree after adding a bound method |
| `tests/contract/` | shared dir | A: `ade-git-exec`, `ade-run`, `ade-automation`, `approvals-space`, `git-exec-hook`. B: new `ade-timeline.json`, `ade-mailbox.json`, `ade-orchestrator.json`. C: new `ade-playbooks.json`, workflow contracts. No file edited by two streams |
| `docs/architecture/ade.md`, `known-open-items.md`, `primitives.md`, `docs/DEV_ENVIRONMENT.md` | shared | each stream adds or edits only its own sections; resolve on rebase |
| ratchet baselines (`lint:dead`, `ts.test`, budgets) | shared | re-measure after each rebase; only down unless the plan names growth |

A conflict outside this table means the boundary was wrong: stop and report.

## B internal order

1. Timeline storage and wire, `state` rows, mailbox and turn-boundary delivery, read-only timeline UI
   desktop and mobile.
2. Fold (b): one task kind with a role.
3. Gate: A landed on `chapter/v0.3.36`; B rebases onto it (see Landing, B lands later).
4. Fold (a): task files consolidation, planned against A's landed `statefile.go` and `archive.go`.
   B's planner writes this part's file list from the post-A tree as an addendum section in `P886.md`,
   committed before step 4.

If A is still running when B reaches step 3, B waits; it does not plan fold (a) against pre-A files.

## Base and landing

- Base: the commit adding this file on `chapter/v0.3.36` (`git log -1 --format=%H --
  docs/v0.3.36/plans/batch-P885-P888.md`). It holds `d6bab8078` and A's committed work to date.
- Landing order: A, then B, then C. A lands by finishing on `chapter/v0.3.36` itself. B and C each:
  `git rebase chapter/v0.3.36` in their worktree, resolve only listed shared files, regenerate goldens
  (`go test ./internal/llmprompts -run TestGolden -update`), contracts (`KIRA_CONTRACT=write`),
  budgets and bindings, rerun own targeted flow and UI specs, then `git merge --ff-only` from the
  chapter worktree. C may land before B if B is blocked at step 3; then B rebases onto C too.
- Conflict-prone: `/internal/agentmcp/state.go` action table, `space.go`, `mcp_test.go` budget,
  `/internal/llmprompts/registry.go` and goldens, `budget.tsv`, en.json, `adewire/wire.go`, `wire.ts`,
  `bridge/index.ts`, `ade-v2-workflows.spec.ts`, `ade.md`.
- Push only from the chapter worktree after all streams land; remove stream worktrees.

## Worktree setup (B and C)

```
git -C /home/user/kira-space/.claude/worktrees/v0336 worktree add -b stream/v0.3.36-p886 \
  /home/user/kira-space/.claude/worktrees/v0336-b <base>
git -C /home/user/kira-space/.claude/worktrees/v0336 worktree add -b stream/v0.3.36-p887a \
  /home/user/kira-space/.claude/worktrees/v0336-c <base>
```

- Check the tip equals `<base>` (provisioning race: `docs/DEV_ENVIRONMENT.md`).
- In each: `bun install --frozen-lockfile` (own `node_modules`, never a symlink), copy
  `apps/kira-space/frontend/bindings/` from the chapter worktree, then `sh scripts/prepare-worktree.sh`
  (regenerates bindings, builds the frontend for `go:embed`) and `scripts/codegraph-setup.sh`.
- Stream branches never push (`.githooks/pre-push` refuses them).
- Heavy runs share one lock across all three worktrees: `flock /tmp/kira-v0336-heavy.lock <cmd>` for
  `go test ./apps/kira-space/internal/flows/...`, Playwright specs, real `claude` rows. Fast checks
  (build, vet, typecheck, package tests) run unlocked.
- Commit by path; pre-commit checks staged files only.

## Per-stream Opus plan scope

Every planner restates: reuse search per feature and helper (`docs/architecture/primitives.md`,
`codegraph_explore` with `projectPath` of its worktree, `scripts/dedup/families.ts`), the simplicity
rule (name what was deleted or avoided), ownership table above, and this contract.

### B: `plans/P886.md`

- Row P886 minus proposals 2 and 3 (if accepted).
- Inventory per row; extend `AdeTaskKindOrchestrator` and `Grant.Orchestrator`, not a parallel
  concept. Reuse: details timeline layer (`taskChain.ts`, `AdeTimelineEntry.vue`, `taskTimeline`),
  `Tracker.Send` and turn state, `panelforward.go` pattern, task watcher for handover edits.
- Fold (b): kinds `orchestrator`, parent/child, script runs into one kind with a role; migration from
  v0.3.35 shapes only.
- Fold (a): fewest task files, one `state` write path; planned in step 4 against post-A tree.
- Tests: flow plus UI spec on new contracts; real `claude` row `TestAdeOrchestrator` and the ADE row
  in `docs/DEV_ENVIRONMENT.md`.

### C: `plans/P887-part1.md`

- Playbook format (name, purpose, ordered phases with goal and done criterion, optional hints),
  storage as `configfs.Folder` in `<home>/config/workflows`, YAML import (each step prompt becomes a
  phase), markdown editor replacing the graph editor (Monaco: `monaco-edit-keys` primitive).
- Keep YAML loading and `resolveWorkflowRef` for the old engine and `create_task` until P889; library
  steps, inspector and step editors stay for P889.
- Check `configsync` module `workflows`, mobile `/api/ade/workflows`, board progress use of
  `workflowGraph.ts` before deleting graph code.
- No llmprompts, harness, `state` or task file changes.
- Tests: flow (import, save, list) plus UI spec on `ade-playbooks.json`.

## Avoided

- Contract-only parallel runs of P887 Part 2 or P888: need stubs of B's mailbox and timeline.
- Splitting P886 into timeline and mailbox streams: messages are timeline events; one continuous
  piece.
- A playbook lookup interface shared by B and C: `workflow.pick` records verbatim, so no seam needed.
- Off-playbook flag in P886: needs playbooks; moved, not stubbed.
- New hook seam in B: delivery rides the existing `EventTurnEnd`.
