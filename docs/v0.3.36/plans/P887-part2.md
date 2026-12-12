# P887 Part 2: stop gate, finish forwarding, orchestrator decisions, divergence

Base: `chapter/v0.3.36` at `97f95180a` (P886 timeline/state tools, P887 Part 1 playbooks landed).
Folds: (a) one prompt source in `llmprompts`; (b) common Claude/opencode hook interface.

## Scope

1. Stop hook gate: a step session stopping with its step still open gets one synchronous reminder
   listing what is open, then passes. Claude and opencode share the seam.
2. Handover write-back named in the gate (draft path); `step.finish` reaches the orchestrator as a
   mailbox message carrying outcome, reason, draft.
3. Orchestrator decisions `accept | sendBack | skip | divergence`, each with reason, as timeline
   events.
4. New event kind `divergence`; derived off-playbook flag per step; rail and timeline show both on
   desktop and phone.
5. Fold (a): every agent-facing rule stated once, as an `llmprompts` fragment, composites include it.
6. Fold (b): one hook endpoint seam for Claude and opencode; compact reminder moves onto it.

Out of scope: orchestrator drift reminder at turn end (P890), spawning step sessions from a playbook
(P888), old-engine removal (P889).

## Reuse search

Order per feature and helper: `docs/architecture/primitives.md`, `codegraph_explore` (projectPath
worktree; index belongs to main checkout, worktree files read directly where it missed), then
`scripts/dedup/families.ts`.

`codegraph_explore` calls made:
- `harness hooks handleHook Stop hook buildSettings Reminder SessionStart compact opencode plugin hooks`
- `DecisionDeny decisionEvents hookRelay ServeHTTP HookReply backend.hook DecodeHook HookDecoder`
- `llmprompts RequiredFragments parseSet includes validate override template fragment SpaceCompactReminder HeadlessSpaceSuffix`

### Hook delivery and synchronous answer

- `internal/harness/hooks.go` `Hooks`, `HookOptions`, `HookListener`, `ConfigMerger`, `HookDecoder`,
  eventQueue: owner of per-provider listeners and one-way delivery. Fits; extend with an answer
  callback (`HookOptions.Answer`) rather than a second channel. Rename `HookDecoder` to `HookCodec`
  (decode plus encode answer) since the runner path now also encodes.
- `internal/harness/claude/hooks/http.go` `handleHook`, `claude/hooks/statusline.go` handler,
  `internal/harness/opencode/hooks/server.go` `handleHook`: three hand-rolled copies of method check,
  `X-Kira-Terminal`, token check (`localsock` `ValidFor`), bounded read, decode, deliver. Partial
  hit with no owner: fold into new package `internal/harness/hookhttp` (one handler, provider
  supplies decode and encode). New primitives row plus `families.ts` family `hook-endpoint`.
- `internal/harness/claude/hooks/shim.go`: curl to `/hook`, `--output /dev/null`, prints nothing,
  exit 0. Extend: print response body to stdout (bodies empty except answers), short bound.
- `internal/runner/daemon/hooks.go` `decisionEvents`, reply slots `(session, seq)`,
  `HeaderHookTimeout`, `DecisionDeny`; `agentrunner/host.go` `backend.hook` answers decisions then
  decodes and `Deliver`s. Exact seam for runner-hosted agents: add Stop and SessionStart to
  `decisionEvents` with fail-open fallback `{}` (not deny). Desktop answers through the same
  `Answer` plus codec. No parallel reply path.
- `harness.AgentSettings.Reminder`, `agentcfg.Launch.Reminder`, Claude `buildSettings` SessionStart
  `compact` printf hook, opencode `ReminderEnv` / `KIRA_COMPACT_REMINDER`: today's static compact
  carrier. Replaced by the answer seam (live text, both providers). Deleted.
- `ade/tracker.go` `HandleEvent`, `live`, `trackStatusLocked`, `SetTurnEndHandler`, `OnTurnEnd`:
  owner of terminal to record mapping and turn state. Fits for the cap and answer routing: add
  `Tracker.Answer` and board callbacks set like `SetTurnEndHandler`.
- `ade/mailbox.go` `SendMessage`, `deliverIfIdle`, `OnTurnEnd`, `pasteMail`, `orchestratorSession`,
  `sessionName`: owner of message delivery. Finish forwarding appends a `message` event through it;
  no second delivery path.

### Gate content

- `ade/timeline.go` `deriveTimeline`, `railSteps`, `FormatSteps`, `stepsBlock`, `routeState`:
  owner of step state and the steps text. Gate renders one step through `FormatSteps` (factor a
  one-step variant out of the same loop, not a copy).
- `ade/timelineactions.go` `ownStep`, `recordStepEvent`, `FinishStep`, `finishName`: owner of step
  events. Decisions record through `recordStepEvent`.
- `ade/details.go` `draftRel`, `taskfiles/decide.go` `draftPaths`, `ade/handover.go` `handoverFor`,
  `draftsText`: draft location and body. Reused for gate draft path and forwarded body.
- `adeflow/playbook.go` `decodePlaybook` keeps phase titles only; `Reader.Playbooks()`. Partial
  hit: extend decode to keep each phase's body (first paragraph, `Done when:` lines) and add
  `Playbook.Phase(title)`. No second parser.

### Prompts

- `internal/llmprompts` `define`, `KindFragment`, `RequiredFragments`, `parseSet`/`includes`,
  `validateText` (missing fragment problem), `validateChanges` (edited fragment breaks includer),
  goldens, `testdata/budget.tsv`. Fits fold (a) fully: fragments plus `{{template}}` already exist;
  fold uses them, adds no mechanism.
- `agentmcp/state.go` `defineStateAction`, action table gates `spaceOnly`, `orchestratorOnly`:
  owner of state tool actions. `step.decide` added there.

### UI

- `details/AdeStepRail.vue`, `details/timelineLine.ts` `eventLine`, mobile `PhoneTimeline.vue`
  (imports rail and `eventLine`): phone shares desktop components, so one change covers both.
  shadcn-vue `Badge`, `Tooltip` already used by the rail. No new store; timeline data already flows
  through the existing TanStack Query timeline query.

### families.ts

- `sandbox-denies`, `mcp-http` checked: none covers the hook endpoint. New `hook-endpoint`:
  `go: { body: 'Header.Get("X-Kira-Terminal")', notIn: ['internal/harness/hookhttp/', 'internal/runner/daemon/'] }`,
  `lib: { go: 'hookhttp\\.' }`. Runner daemon excluded: its relay is a durable journal plus reply
  slots, a named requirement the in-process handler does not meet (it must answer from a desktop
  that may be offline).
- No family for prompt rules: a rule phrase is prose, not a code pattern; guarded instead by
  `TestOneRuleSource` in `llmprompts` (phrase list, allowed entry).

## Design

### Fold (b): one hook interface

```
HookOptions{OnEvent, OnStatusLine, StatusLine, Dir, Answer func(AgentEvent) string}
HookCodec{Decode(terminal, body) (AgentEvent, bool, error); EncodeAnswer(ev AgentEvent, text string) []byte}
```

- `internal/harness/hookhttp`: `Handler(cfg)` does method, terminal header, token, bounded read,
  `Decode`, then: if event is answerable (main-session `EventTurnEnd` with `AgentID == ""`, or
  `EventSessionStart` with `Source == "compact"`), call `Answer` synchronously; non-empty text:
  write `EncodeAnswer`, and for Stop do NOT deliver to `OnEvent` (not a turn end: no mailbox paste,
  no notifier, stays busy). Empty: deliver as today, `200` empty body.
- Claude codec: Stop `{"decision":"block","reason":text}`; SessionStart
  `{"hookSpecificOutput":{"hookEventName":"SessionStart","additionalContext":text}}`.
- opencode codec: `{"text":text}`. Plugin awaits POST for `session.idle` and, on text, calls
  `client.session.prompt` with it; `experimental.session.compacting` awaits POST of new event
  `session.compacting` (server maps to `EventSessionStart` Source `compact`) and pushes text into
  `output.context`. Env carrier removed. opencode events stay UNVERIFIED (U12 open item extended).
- Shim: prints response body to stdout, sends `X-Kira-Hook-Timeout: 2`, curl `--max-time 3`. Claude
  hook command timeout stays 5 s. Exit 0 always (fail open).
- Runner path: `decisionEvents` gains `Stop` and `SessionStart` with fallback `{}`; journal record
  unchanged. Desktop `backend.hook`: decode, if answerable call `Answer`, reply `EncodeAnswer` or
  `{}`, skip `Deliver` when blocked. Replay: record already applied is never re-applied (`apply`
  dedupes by seq), so `Answer` runs once per record; daemon drops a late reply.
- Wiring: `appwire/wire.go wireTracker` and `appwire/agentrunner.go` set `Answer: tracker.Answer`.

### Cap: once per stop

- `Tracker.gated map[recordID]bool` under `t.mu`. Stop with `gated[rec]`: clear, pass. Stop where
  board returns text: set, answer. Not cleared on `EventPrompt` (opencode injected prompt would
  loop). Dropped in `forgetLocked`. Restart loses the map: worst case one extra reminder.
- `Tracker.Answer(ev)`: resolve record via `live`; Stop: `onStop(recordID)`; compact:
  `onCompact(recordID)`. Board sets both via `SetAnswerHandlers` next to `SetTurnEndHandler`.

### Gate content (board `OnStop`)

Gate fires only when all hold: session is a step session (`!orchestratorSession`, `rec.StepID != ""`),
task timeline in use, step owned (`ownStep`), step open (no finish or orchestrator decision since its
last enter). Text: new entry `ade.stop.gate` (Kind message, Applies NextCall), vars:
- `Step` name and goal;
- `Phase`: resolved playbook phase body (first paragraph) and `DoneWhen` lines. Playbook resolution:
  latest `workflow.pick` value, match file stem exactly, else name equal-fold unique; phase title
  equal-fold step name;
- `Steps`: one-step `FormatSteps` block with unchecked substeps and `(closed/total)`;
- `Draft`: `draftRel(stepID, slug)` path, with "write handover, then `step.finish`" from fragment
  `space.rule.finish`.

Nothing to name (no goal, no phase, no open substeps): still names draft plus finish. Gate fires at
every stop while step open, once each (owner decision 1). No timeline event for a gate (owner
decision 2).

Compact answer (`OnCompact`): renders `space.compact.reminder` with live `Steps` (`stepsBlock`), any
session kind, Applies NextCall; "Steps at launch" wording dropped.

### Finish forwarding

- `eventData` gains `FinishOf` (finish event id) and `Decision`.
- On the stop that passes after a step session's `step.finish` (gated clear or no gate needed),
  board appends a `message` to the orchestrator rendered from new `ade.step.finished` (step, outcome,
  reason, draft body via `draftsText`, decide hint naming `step.decide`), `FinishOf` set; dedupe on
  `FinishOf`. Finish by a non-TUI or headless session forwards in `FinishStep` at once. Delivery via
  existing `deliverIfIdle` / `OnTurnEnd` paste.

### Decisions

- New orchestrator-only action `step.decide {name, decision, reason}`, reason required. Mapping:
  - `accept`: `step.finish` outcome done, `Decision: accept`;
  - `skip`: `step.finish` outcome skipped, `Decision: skip`;
  - `sendBack`: `step.goto` into step, `Decision: sendBack`, plus mailbox `message` to the finishing
    session with reason (`ade.sendBack.line` reused);
  - `divergence`: new kind `divergence {step, reason}`; derive treats as outcome done, marks step
    `divergence` accepted.
- `SpaceTools.DecideStep`; fakes in `agentmcp/mcp_test.go` and `tests/claude` bench stubs grow.
- `TimelineEvent` wire gains `decision`, `finishOf`.

### Off-playbook

- Derive: picked playbook resolves and step name matches no phase: `offPlaybook = true`.
- `TimelineStep.offPlaybook`, `TimelineStep.divergence` (reason); `TaskTimeline.playbook`,
  `playbookFound`. Kept out of `FormatSteps` text (like `offRoute`).
- UI: rail warn `Badge` "off playbook", muted `Badge` "divergence accepted" (Tooltip with reason on
  desktop, muted line under step on phone), `data-off-playbook`, `data-divergence`. `eventLine`
  cases for `divergence` and decision labels. Keys `space.ade.timeline.offPlaybook`,
  `divergenceAccepted`, `decision.{accept,sendBack,skip,divergence}` in `en.json`.

### Fold (a): one prompt source

Inventory (all in `internal/llmprompts/registry.go` unless noted): `headless.finishStep.suffix`,
`headless.space.suffix`, `headless.space.files`, `headless.sandbox.note`,
`headless.space.instructions`, `headless.tool.state` and `defineStateAction` lines,
`headless.tool.create_task`, `ade.step.prompt`, `ade.start.message`, `ade.manual.message`,
`ade.handoverLine`, `ade.mailbox.delivery`, `space.compact.reminder`, `dbmcp.tool.exec`; opencode
env copy of compact text (deleted here). Consumers: `agentmcp/mcp.go` instructions, `state.go`,
`suffix.go SpaceNote`, scriptruns preview/sandbox, `ade/vars.go`, `smartstep.go`, `sandbox.go`,
`runs.go`.

Duplicated rules found: git local/bookkeeping, fetch/push via state (sandbox note Tools variant says
"state remote.fetch, branch.push; not exec" vs suffix "exec tool": drift), branch.base "never
detected" (suffix and action line), finish after draft (files, instructions, reminder, action line),
folder/state.yaml and links.yaml (files, reminder).

Fragments (KindFragment, Apps Space): `space.rule.gitLocal`, `space.rule.gitBookkeeping`,
`space.rule.gitNetwork` (var `Sandboxed`, one wording fixes the drift), `space.rule.rebaseBase`,
`space.rule.finish` (var `Draft`), `space.rule.folder` (var `Folder`), `space.rule.links`.
Composites include via `{{template}}` and list them in `RequiredFragments`; overrides missing a
required fragment already fail validation and fall back to default. `TestOneRuleSource`: each rule
phrase appears only in its fragment's default. Goldens regenerated (`go test ./internal/llmprompts
-run TestGolden -update`); `budget.tsv` updated with new entries (`ade.stop.gate`,
`ade.step.finished`, fragments) and rechecked caps; tool budget +~35 runes for `step.decide`.

## Migration and legacy

- No DB migration: `ade_task_events.kind` has no CHECK; new fields live in JSON data.
- No legacy path kept: Reminder settings, printf hook, env carrier deleted outright (minor-bump rule
  does not apply inside a patch chapter, and nothing older reads them).
- Session spanning the update keeps its old settings file: may get the old printf reminder plus the
  new answer once. Accepted.
- Headless old-engine runs lose the compact reminder until P889 removes them (owner decision 3).

## File changes

Harness and runner:
- `internal/harness/hooks.go`: `HookOptions.Answer`, `HookCodec`, `Answerable(ev)`; drop `Reminder`
  from `settings.go` `AgentSettings`.
- `internal/harness/hookhttp/handler.go` (new): shared endpoint.
- `internal/harness/claude/hooks/{http.go,statusline.go,agenthooks.go,shim.go,config.go}`: use
  `hookhttp`; encode answers; shim prints body.
- `internal/harness/claude/{hookhost.go,settings.go}`: codec; drop compact printf hook.
- `internal/harness/opencode/hooks/{server.go,plugin.js}`, `opencode/settings.go`: `hookhttp`, codec,
  `session.compacting`, idle prompt; drop `ReminderEnv`.
- `internal/runner/daemon/hooks.go`: Stop and SessionStart in `decisionEvents`, fail-open `{}`.
- `apps/kira-space/internal/agentrunner/host.go`: answer through codec, skip deliver when blocked.
- `apps/kira-space/internal/agentcfg/prepare.go`: drop `Launch.Reminder`.
- `apps/kira-space/internal/appwire/{wire.go,agentrunner.go}`: wire `Answer`.

ADE:
- `ade/tracker.go`: `gated`, `Answer`, `SetAnswerHandlers`.
- `ade/stopgate.go` (new): `OnStop`, `OnCompact`, playbook phase resolution, forwarding.
- `ade/timeline.go`: `FinishOf`, `Decision`, `divergence` derive, `offPlaybook`, one-step format.
- `ade/timelineactions.go`: `DecideStep`, forward on non-TUI finish.
- `ade/runs.go`, `ade/launches.go`: drop `withSpaceSettings` reminder.
- `adeflow/playbook.go`: phase body, `Phase(title)`.
- `adewire/wire.go`: `EventDivergence`, `TimelineEvent.decision/finishOf`,
  `TimelineStep.offPlaybook/divergence`, `TaskTimeline.playbook/playbookFound`; regenerated TS.
- `agentmcp/{state.go,space.go,mcp_test.go}`: `step.decide`.
- `internal/llmprompts/registry.go`, `testdata/budget.tsv`, goldens, new `rules_test.go`.
- i18n: drop `backend.core.agentSettings.opencode.reminderCarried.body`; add timeline keys.

Frontend:
- `details/AdeStepRail.vue`, `details/timelineLine.ts`; phone covered via `PhoneTimeline.vue`
  (verify only).

Guards:
- `scripts/dedup/families.ts`: `hook-endpoint`.

## Tests

- Contract `apps/kira-space/tests/contract/ade-stop-gate.json` (mirrors `ade-timeline.json`):
  playbook with two phases, steps one on-playbook, one off; events: finish, decisions, divergence;
  expected timeline (marks, `offPlaybook`, `divergence`, decision labels) and gate text facts.
- Flow tests (`ade` flow): drive `Tracker.Answer` with Stop: first stop blocks with step goal,
  phase `Done when:`, open substeps, draft path; second passes; orchestrator session never gated;
  finish then stop forwards one message (dedupe); each decision event; divergence derive;
  off-playbook flag from contract.
- Package tests: `hookhttp` (blocked Stop not delivered, empty answer delivered); runner daemon
  fail-open `{}` on timeout for Stop. Unit test only for playbook resolution if it grows beyond
  stem/name match (default: none).
- UI spec plus phone spec on contract: rail badges, tooltip, event lines.
- Real `claude` (opt-in, Sonnet via local `ANTHROPIC_MODEL=sonnet`, never Haiku): harness-level
  `TestStopGate` (Answer returns text once; agent continues then stops), `TestCompactReminder`
  rewritten through hook listener, ADE `TestAdeStopGate` (TUI step session stops with open step,
  gets gate, finishes, orchestrator receives forward). Extend DEV_ENVIRONMENT.md rows: hooks row
  (`TestStopGate`), config/settings row (`TestCompactReminder` new path), ADE row
  (`TestAdeStopGate`).

## Docs

- `docs/architecture/agents.md`: compact reminder via answer seam; App prompts rule gains Stop gate
  tail; fragments rule.
- `docs/architecture/process-model.md`: "Hooks never answer with content" paragraph rewritten (Stop
  and compact answer, bounded, fail open).
- `docs/architecture/runner.md`: decision hooks list Stop, SessionStart fail-open.
- `docs/architecture/ade.md`: gate, forwarding, decisions, divergence, off-playbook.
- `docs/architecture/studio-mcp.md`: `step.decide`.
- `docs/architecture/primitives.md`: row "Hook endpoint" (owner `internal/harness/hookhttp`, family
  `hook-endpoint`).
- `docs/architecture/known-open-items.md`: opencode answer path unverified (extend U12); headless
  compact reminder gap until P889.
- `docs/DEV_ENVIRONMENT.md`: real `claude` rows above.

## Risks

- Answer on the hook path is synchronous: slow DB read blocks the agent up to 2 s, then fails open.
  Gate reads stay one timeline query plus playbook read.
- Runner replay: guarded by seq dedupe; a desktop restart mid-wait loses the reply, daemon answers
  `{}`.
- opencode SDK shape (`client.session.prompt`) unverified in sandbox.
- P888 spawned sessions must launch through the Hooks seam and set `StepID`, or gate stays silent.
- Noise: gate on every stop while step open.

## Commits

1. `refactor: shared hook endpoint for claude and opencode` (hookhttp, codecs, families.ts,
   primitives row).
2. `feat: synchronous hook answers on stop and compact` (Answer, shim, runner, host, wiring, compact
   reminder move, Reminder carrier deletion, docs process-model/runner/agents).
3. `refactor: one prompt source for agent rules` (fragments, composites, rules test, goldens,
   budget).
4. `feat: stop gate and finish forwarding` (tracker cap, stopgate.go, playbook phase body, new
   entries, flow tests, contract).
5. `feat: orchestrator step decisions and divergence` (step.decide, divergence kind, off-playbook
   derive, wire, flow tests).
6. `feat: off-playbook and divergence in timeline rail` (UI, i18n, UI and phone specs).
7. `docs: stop gate architecture and real claude rows` (ade.md, studio-mcp.md, known-open-items,
   DEV_ENVIRONMENT).

## Owner decisions (defaults applied, continue without approval)

1. Gate frequency: every stop while step open (once per stop). Alternative: once per step.
2. Gate as timeline event: no. Alternative: `gate` event for audit.
3. Headless old-engine compact reminder: dropped until P889. Alternative: keep static carrier for
   headless only.
4. `sendBack` target: finishing session via mailbox. Alternative: spawn fresh session (P888 scope).
5. Divergence derive: counts as done. Alternative: separate mark.
