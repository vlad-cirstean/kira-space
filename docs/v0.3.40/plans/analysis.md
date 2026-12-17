# Agents: enhance, never restrict — analysis for v0.3.40

Base: main cfb62de13 (tag v0.3.39). Read-only analysis. Paths relative to repo root; `ade/` =
`apps/kira-space/internal/ade/`.

Owner intent: Kira offers tools and tracks work. Kira restricts nothing unless owner configured it
(claude's own settings, `settings.yaml`, a step `sandbox` block, an owner sandbox policy). Git
branch/worktree/push work is plain pass-through: agent runs any git/gh itself, Kira observes.

P901 (docs/architecture/agents.md:210-232) already claims "Kira never blocks agent tools". Claim is
narrower than reality: it covers deny lists and hook answers, not Kira's own MCP-tool refusals, exec
defaults, git gates, automatic sandbox, prompt prohibitions or headless narrowing. Those are the bulk
below.

## 1. Inventory

Legend: Set by = Owner / Kira / Agent. Action = keep, remove, owner (make owner-configurable,
default off/permissive).

### 1.1 Git branches, worktrees, pushes (owner's first-class item)

| # | Where | Restriction | Set by | Action |
|---|---|---|---|---|
| G1 | internal/harness/sandbox.go:34-48 `SandboxDenies` | any sandboxed run gets `Bash(git branch/worktree/checkout -b/switch -c/push/fetch/tag/stash:*)` denies | Kira | remove; sandbox denies only what owner policy names |
| G2 | execcmd/git.go:148,163,433,440 | exec `git push` and `push --delete` are Destructive; default `Destructive: Ask` raises approval card on every push | Kira | owner; default Allow |
| G3 | execcmd/git.go:172 | `push --force-with-lease` adds `Prompt: g.Lease` ask | Kira | owner; default Allow |
| G4 | ade/gitintercept.go:273-317 `gitSite` | refuses undeclared repo ("repo %s is not on this task. Send: state ...") and unregistered folder | Kira | remove; auto-declare repo on first use |
| G5 | gitintercept.go:358-414 `gitGate` | other task's worktree read-only; main checkout allows only worktree add/fetch/push-delete; "main checkout stays on its branch" | Kira | remove; owner rule if wanted |
| G6 | gitintercept.go:445-494 `gateSwitch`, `openCRRefusal` | refuses branch not "mine", reserved, taken, busy row, other work, open change request | Kira | remove refusals; keep as warnings in result text |
| G7 | gitintercept.go:503-541 `gateRename` | same set plus shared branch | Kira | remove; warn |
| G8 | gitintercept.go:554-591 `gatePushDelete`, `gateRemoteDelete` | only own branch/upstream deletable | Kira | remove |
| G9 | gitintercept.go:608-647 `gateWorktreeAdd` | path forced to fresh `<WorktreesBase>/<repo>/wt_XXXXXXXXXX`; branch required; reserved/other-task branch refused | Kira | remove forcing; any path accepted, adopted passively; Kira path stays the default offer |
| G10 | gitintercept.go:650-655 `sandboxRemoteRefusal` | task with any sandboxed run cannot fetch/pull/push/clone via exec | Kira | owner: only when owner policy has network off |
| G11 | gitintercept.go:660-693 `gateRemote` | push needs task branch; never main/integration; never other tasks' branches | Kira | remove; protected-branch rule becomes owner deny in claude settings |
| G12 | gitintercept.go:702-725 `gateLease` | force push only own worktree, unshared row, not reserved, not merge target, same remote | Kira | remove |
| G13 | gitintercept.go:418 `gateCloneSite` | clone dirs: reads, fetch, pull only | Kira | remove |
| G14 | mergegrant.go:86 `gateMergeSite`; rebase.go:190,209,232 `gateOwnStack/gateForeignStack/gateOfTask` | merge/rebase site gates | Kira | remove refusals; keep the helpers as offers |
| G15 | ade/agenttools.go:283-300 `reservedBranchText` | repo main + `IntegrationBranches` "never pushed to", never switched | Kira | owner: render as deny only if owner opts protected branches into agent rules |
| G16 | gitintercept.go:138-145 `runPlanned` | git hooks disabled (`core.hooksPath`) when task sandboxed | Kira | owner (part of sandbox policy, off by default) |
| G17 | internal/agentmcp/state.go:52-90 | `worktree.add`, `branch.switch`, `branch.rename`, `branch.base`, `agent.spawn`, `status.set`, step.* orchestratorOnly; `repo.declare`, `worktree.remove` spaceOnly; `remote.fetch`, `branch.push` only where sandboxed | Kira | open bookkeeping actions to every agent as offers |
| G18 | llmprompts/registry.go:273 `space.rule.gitBookkeeping` | "Worktrees and branches only through state ... Never git worktree, switch, checkout -b or branch -m in Bash." Step agents told this yet cannot call those actions (G17) — contradiction | Kira | rewrite as offer |
| G19 | registry.go:281 `space.rule.gitNetwork` | "fetch, pull, push, push --force-with-lease (asks the user) ... Not in Bash." | Kira | rewrite as offer: Bash works, Kira follows |
| G20 | registry.go:289 `space.rule.rebaseBase` | "call state branch.base; Kira never detects it" | Kira | infer base passively (merge-base vs known branches); action stays optional |
| G21 | registry.go:403-414 headless instructions | "Call state repo.declare before your first git command" | Kira | remove (auto-declare) |
| G22 | registry.go:734-803 `RequiredFragments` | gitBookkeeping/gitNetwork/rebaseBase forced into owner overrides of stop gate and compact reminder | Kira | drop from RequiredFragments; owner override wins |
| G23 | ade/launches.go:27-57 `launchGate` | session refused while "branch of %s is not created yet"; `ensureWorktree` forces a worktree | Kira | create branch on demand; worktree stays default, owner may pick "run in repo root" |
| G24 | ade/reconcile.go:34-68 `afterGit` | tracking follows only exec/state calls; Bash moves only raise drift flags / `UnadoptedWorktree` | Kira (gap, not gate) | passive reconcile (P907) |
| G25 | gitsession/remote.go:286-308, gitpreflight/push.go:96-102 | protected-branch push confirm in UI pushes (`protectedBranches` default `main, master, release/*`, model/settings.go:170) | Owner (editable GitPane.vue) | keep; human UI only, not agent |
| G26 | docs/architecture/known-open-items.md P885 | "Bash git can push with user's credentials" listed as open item | — | delete item: intended behaviour under new model |

Pass-through result: agent runs `git` / `gh` in Bash freely. Exec git and state git actions stay as
helpers (atomic worktree+branch+row, lease safety, recorded result) with zero refusals. Only rules
are owner's `permissions.deny` in claude settings / `settings.yaml`, rendered verbatim.

### 1.2 Sandbox

| # | Where | Restriction | Set by | Action |
|---|---|---|---|---|
| S1 | internal/scriptruns/sandbox.go:32-56 `prepareSandbox`; appwire/appwire.go:531-533 | every smart-script run in dir-mode worktree sandboxed (`AccessWrite`, network on) — nobody configured it | Kira (automatic) | remove; apply only owner policy |
| S2 | scriptruns/sandbox.go:66-87 `applySandbox` | appends Disallowed + sandbox note to prompt | Kira | follows S1 |
| S3 | ade/sandbox_tui.go:105-111 `agentSandboxPlan`; spawn.go:106,145; agentmcp/state.go:77,443 | orchestrator agent chooses sandbox access for spawned agents | Agent | remove param; spawned session inherits owner policy |
| S4 | sandbox_tui.go:176-194 `applyTUISandbox` (:186) | appends Kira's `Disallowed` to TUI | Kira from owner choice | keep only owner-derived denies |
| S5 | internal/agentsandbox/launch.go:12-22 `Flags` | calls `SandboxDenies` (G1) plus Edit/Write/NotebookEdit for read, WebFetch/WebSearch when network off | mixed | keep the two owner-derived parts; drop git part |
| S6 | agentsandbox/launch.go:25-55 `Env`, `MergeEnv` | redirects caches, `gc.auto=0`, proxy; drops `SSH_AUTH_SOCK` | Kira extra | owner: "hardening" preset, shown explicitly |
| S7 | agentsandbox/profile.go:94-95,159-160,193-198; policy.go:248-272 | Seatbelt denies credential files, SSH socket, `~/.claude` writes, keychain writes | Kira extra | owner preset (recommended on when sandbox on) |
| S8 | adewire/wire.go:151-196 `DefaultSandbox` off; adeflow/parse.go:197,474-499 block without access starts from `WriteSandbox` | step block | Owner (YAML) | keep |
| S9 | sandbox_tui.go:54-92 `manualSandboxPlan` | owner manual choice; refused on Docker host (`notOnHost`) | Owner | keep; message names why |

### 1.3 Headless / settings narrowing

| # | Where | Restriction | Set by | Action |
|---|---|---|---|---|
| H1 | internal/harness/claude/settings.go:106-118 `buildSettings` | headless drops owner `Allow` and `PermissionMode` | Kira narrows owner | pass through |
| H2 | internal/harness/opencode/settings.go:42-107 | headless gets deny only | Kira | pass through |
| H3 | claude/headless.go:136-143 | Isolated adds `--strict-mcp-config`, `--permission-prompts none` | Kira | keep `--permission-prompts none` (headless cannot answer prompts; not a restriction) and `--strict-mcp-config` only when owner hermetic; else owner MCP servers pass |
| H4 | internal/scripts/smart.go:28,50,276-278; packages/shared/domain/scripts.ts:23 | smart script without tools gets Read/Grep/Glob; budget 1 USD; timeout 15m | Kira default | owner decision (D1) |
| H5 | agents.md: OpenCode scripts need NoCostCap | provider cannot run scripts without opt | Kira | keep (no cost reporting); doc only |

### 1.4 Stop gate, reminders, hook answers

| # | Where | Restriction | Set by | Action |
|---|---|---|---|---|
| R1 | ade/stopgate.go:36-57 `OnStop`; tracker.go:1004-1036 `Answer`; claude/hooks/http.go:144 `"decision":"block"` | step session's stop blocked once while step open (`gateText`); orchestrator gets `syncText` | Kira | owner setting, default off; non-blocking board/timeline reminder instead |
| R2 | opencode/hooks/plugin.js:42-52 | session.idle pushes prompt text back into session | Kira | follows R1 |
| R3 | registry.go:789-803 compact reminder (SessionStart additionalContext) | non-blocking context | Kira | keep; text rewritten as offers |
| R4 | registry.go:265-351 `space.rule.*` other fragments: links (321), status 20 chars (337), "read repo root, change nothing there" (340-351) | prompt prohibitions | Kira | rewrite as offers; drop "change nothing there" |

### 1.5 Other approval / ask gates on Kira's own tools

| # | Where | Gate | Set by | Action |
|---|---|---|---|---|
| A1 | execcmd/git.go:163 | git Read/Write Allow, Destructive Ask | Kira default | Allow default (G2) |
| A2 | execcmd/curl.go:45 | all Ask | Kira default | owner (D2) |
| A3 | execcmd/kubectl.go:93 | all Ask | Kira default | owner (D2) |
| A4 | execcmd/docker.go:109, gh.go:130 | Read Allow, Write/Destructive Ask | Kira default | owner (D2); gh pr create = Allow |
| A5 | storage/model/settings.go:217 `ExecUnknown` Ask, `ExecReview` | unknown exec command asks | Kira default | owner (D2) |
| A6 | ade/taskcreate.go:144-170, board.go:262 | `create_task` approval card; cap 3 open requests | Kira | owner; default auto-create subtask, show in timeline with undo |
| A7 | taskfiles/decide.go:108-150 `Decide` | wrong-stage draft rejected ("task moved on"); other agents' notes/handovers/links/proof go Pending (approval) | Kira | accept wrong-stage (mark stale); Pending owner setting default accept |
| A8 | approvals `details.edit` | edits to task details ask | Kira | owner; default accept, undo in timeline |
| A9 | dbmcp/script_tools.go:229 `approveScript` | run_script approval | Owner (script exposure policy) | keep (owner-configured per script) |
| A10 | proof/service.go:61 `proof.review` | proof review | Owner workflow | keep |
| A11 | db.query / db.response / db.exemption; connection MCP modes deny/allow/prompt | per connection | Owner | keep |
| A12 | ade/agenttools.go:43 `spaceWritable` | refuses writes on review tasks | Kira | owner (review workflow may set read sandbox) |
| A13 | taskfiles RestoreText; taskfolder.go:17,63-75 | Kira-owned README/task.yaml/state.yaml restored; deny writes on them | Kira | keep: derived files, agent edit would be lost anyway; restore message explains |
| A14 | launches.go:377 `Spawn: pa.Name=="" && ParentID==""` | only orchestrator can spawn | Kira | owner decision (D6) |
| A15 | supervise.go, callwait.go | crash restart; state calls wait on approval/setup | Kira | keep (help) |

### 1.6 Hosts

Docker hosts (appwire/hosts.go): owner picks host; no automatic restriction found. Sandbox refused on
hosts (S9) — keep, explain in UI.

## 2. Optional owner sandboxing

Today:
- Owner-set: `settings.yaml` permissions.deny; step `sandbox` block; manual TUI sandbox (desktop
  launch menu); smart-script ticked tools; connection modes.
- Automatic (remove): S1 smart-script worktree sandbox; G1 git denies; S3 agent-chosen spawn
  sandbox; G10 remote refusal; G16 hooks off; S6/S7 extras applied silently.
- Enforcement: Seatbelt real only on darwin (unverified on real Mac, known-open-items); Linux/Windows
  only `--add-dir` + `--disallowedTools`.

Minimal model:
- `settings.yaml`:
  ```yaml
  sandbox:
    access: off | read | write      # default off
    network: true | false           # default true
    read: [paths]                   # extra readable dirs
    allow: [paths]                  # extra writable dirs
    hardening: true | false         # credential files, SSH agent, keychain, ~/.claude; default true when access != off
    repos: { <repo>: {...same fields} }
  ```
- Per-task override in kira.db (UI only). Step block unchanged.
- Precedence: task > step > repo > global. Agent never sets any of it (state.go spawn param gone).
- One resolver `agentsandbox.OwnerPolicy(task, step, repo) (Policy, Source)`; every launcher (TUI,
  headless, smart run, spawn, steps) calls it. `Source` records which layer set it, shown in UI.
- Translation per provider: Claude `permissions.deny` (Edit/Write when read; WebFetch/WebSearch when
  network off; owner extras) + `--add-dir`; OpenCode permission doc via `translateRules`; Seatbelt on
  macOS. Claude Code native sandbox settings: probe in P910 (real `claude` test), adopt if it covers
  Linux.
- Denial watch surfaces each sandbox denial as a task wait + timeline event (no silent fail).

UI:
- Desktop: Settings > Agent pane (`workbench/settings/AgentPane.vue`) new Sandbox section (shadcn
  Select/Switch, Pinia settings store, TanStack Query save); per-repo rows in repo settings; task
  panel chip "Sandbox: write, no network (repo)" opening override popover; step editor unchanged.
- Phone (`frontend/mobile`, no settings screens): read-only chip in PhoneTaskChips; denial appears
  in PhoneNeedsPrompts. Editing on phone = owner decision (D4), default no.

## 3. Enhancement and tracking

Offers today: state actions (worktree/branch/push/fetch/rebase/base), exec runners with recorded
results, mailbox, task files (links.yaml, notes, handovers, proof), task.create, scripts, DB tools,
supervision restarts, compact reminder, task-folder pre-allows (launches.go:359-442).

Gaps:
- Bash git invisible until drift flag (G24). Pushes, new branches, new worktrees, PRs opened by `gh`
  in Bash not recorded.
- Tracker.HandleEvent (tracker.go:1039+) keeps only activity/lastActive/unseen. No persisted
  tool/activity log; AgentEvent has ToolName, no input.
- Timeline (ade/timeline.go appendEvent) has agent/user events, few Kira-observed ones.
- needsYou.ts WaitKinds lack: agent finished/unseen, sandbox blocked, uncommitted work after
  session end, agent idle long.
- AdeTaskStatus.vue shows one chip only.
- No per-branch "what changed" diffstat on task.
- Phone shows timeline/chips but not the new events.

Human needs at a glance (per task): state (working / needs you / finished / blocked), why, branch +
ahead/behind/pushed, PR + CI, what changed (files, +/-), last agent action, links.

Passive tracking sources:
- Hooks: SessionStart/End, Stop, PostToolUse(Bash) — trigger reconcile, record "finished",
  "needs input", compaction.
- Git: repo watcher on refs/worktrees (reuse `followRow` reconcile.go:124-193, `adoptWorktree`
  197-228): adopt branches/worktrees, record push (upstream ref moved), infer base.
- Host: existing link detection finds PR for pushed branch; CI status poll exists (WaitKinds CI).
- Found-links from assistant text conflicts with P824 "Kira derives nothing from agent content":
  owner decision (D5), default off.

## 4. Phases (v0.3.40, from P905)

Tests follow CLAUDE.md split: flow test (Go, backend half) + UI spec (Playwright, frontend half).

P905 — Remove Kira-originated sandbox and narrowing
- Goal: S1, S2, S3, G1 git part, G10, G16, H1, H2, H3 strict-mcp tie to hermetic.
- Files: internal/harness/sandbox.go, internal/agentsandbox/launch.go, internal/scriptruns/sandbox.go,
  appwire/appwire.go, ade/sandbox_tui.go, ade/spawn.go, internal/agentmcp/state.go,
  ade/gitintercept.go (sandboxRemoteRefusal, runPlanned), harness/claude/settings.go,
  harness/claude/headless.go, harness/opencode/settings.go, docs agents.md/ade-agents.md,
  scripts/check-conventions.ts (N25 part 1).
- Tests: flow — smart run in worktree launches with no deny; headless gets owner allow/mode;
  spawn has no sandbox param. UI — smart run shows no sandbox badge; spawn dialog has no sandbox.
- Risk: medium (behaviour loosens; Seatbelt users lose silent hardening until P910). Size: M.

P906 — Git pass-through
- Goal: G2-G15, G17, G23: exec git push/lease default Allow; drop every gitintercept refusal (keep
  advisory notes in result text); any worktree path; auto repo.declare; open bookkeeping state
  actions to all agents; launchGate creates branch on demand; delete P885 known-open item.
- Files: execcmd/git.go, ade/gitintercept.go, mergegrant.go, rebase.go, agenttools.go, launches.go,
  agentmcp/state.go, docs/architecture/known-open-items.md, agents.md.
- Tests: flow — step agent pushes via exec without card; switch/rename to any branch passes; worktree
  at custom path adopted; undeclared repo auto-declared. UI — no approval card for exec push; task
  shows pushed branch.
- Risk: high (removes safety rails; mitigated by owner deny pass-through + G25 UI confirm unchanged).
  Size: L.

P907 — Passive git reconcile
- Goal: G20, G24: reconcile on hook PostToolUse(Bash)/Stop and repo ref watcher; adopt
  branches/worktrees, record pushes, infer base, attach PR via host detection.
- Files: ade/reconcile.go (generalise afterGit to source-agnostic), ade/tracker.go, watcher seam
  (reuse existing fs watcher owner from primitives.md), ade/timeline.go.
- Tests: flow — Bash `git switch -c` + `git push` + `gh pr create` produce branch row, push event, PR
  link. UI — same scenario shows branch, pushed state, PR chip.
- Risk: medium (watcher load, race with exec path). Size: L.

P908 — Prompts as offers
- Goal: G18-G22, R3, R4: rewrite `space.rule.*`, headless suffix/instructions, compact reminder;
  drop git fragments from RequiredFragments; update goldens and prompt budget.
- Files: internal/llmprompts/registry.go, prompt goldens, agents.md.
- Tests: flow — rendered prompts contain no "Never"/"only through"/"Not in Bash"; owner override
  without git fragments accepted. UI — prompt editor accepts override.
- Risk: low. Size: S.

P909 — Stop gate and approvals owner-configurable
- Goal: R1, R2, A6, A7, A8, A12, A14: stop block setting (default off, non-blocking reminder);
  task.create auto (default) with undo; Decide accepts wrong-stage as stale, Pending default accept;
  details.edit default accept.
- Files: ade/stopgate.go, tracker.go, claude/hooks/http.go, opencode/hooks/plugin.js,
  ade/taskcreate.go, board.go, taskfiles/decide.go, approvals queue, model/settings.go, AgentPane.vue.
- Tests: flow — stop passes with setting off; with on blocks once; subtask created without card.
  UI — toggles in AgentPane; timeline shows undo.
- Risk: medium. Size: M.

P910 — Owner sandbox policy model
- Goal: section 2 model, `OwnerPolicy` resolver, translation per provider, hardening preset,
  exec defaults owner settings (A2-A5), Claude native sandbox probe; primitives.md row; N25 part 2.
- Files: internal/agentsandbox (policy.go, launch.go, profile.go), internal/agentcfg (settings.yaml
  schema), harness/claude/settings.go, harness/opencode/settings.go, model/settings.go, all launchers,
  docs ade-agents.md, primitives.md, scripts/dedup/families.ts, check-conventions.ts.
- Tests: flow — precedence task > step > repo > global; off by default launches nothing extra; read
  policy denies Edit. Real `claude` row for sandbox (opt-in, DEV_ENVIRONMENT). UI in P911.
- Risk: medium-high (cross-provider translation). Size: L.

P911 — Sandbox UI
- Goal: AgentPane Sandbox section, per-repo, task override chip/popover, denial wait; phone
  read-only chip + denial prompt.
- Files: workbench/settings/AgentPane.vue, new Pinia sandbox store, task panel components,
  needsYou.ts, mobile PhoneTaskChips/PhoneNeedsPrompts.
- Tests: flow — settings save round-trips policy and next launch uses it. UI — set repo write/no
  network, task chip shows "(repo)"; denial shows as wait; phone chip.
- Risk: low. Size: M.

P912 — Kira-observed timeline events
- Goal: events actor kira: session start/end, finished, needs input, compaction, push, PR open/merge,
  CI change, sandbox denial, reminder sent; persisted last-tool per session.
- Files: ade/timeline.go, tracker.go, reconcile.go, AdeTimelineEntry.vue, AdeActivityTab.vue,
  PhoneTimeline.
- Tests: flow — scenario emits ordered events. UI — desktop + phone render them.
- Risk: low. Size: M.

P913 — Status at a glance
- Goal: WaitKinds finished-unseen, sandbox blocked, uncommitted after session end, idle long;
  multi-chip AdeTaskStatus; per-branch diffstat; phone parity.
- Files: needsYou.ts, AdeTaskStatus.vue, branch wire fields (adewire/wire.go:313-355 add diffstat),
  AdeLinkStrip.vue, PhoneTaskChips.
- Tests: flow — branch wire carries diffstat; session end with dirty tree yields wait. UI — chips and
  diffstat shown desktop + phone.
- Risk: low. Size: M.

Ordering: P905 > P906 > P907 > P908 > P909 > P910 > P911 > P912 > P913. Hard deps: P908 after P906
(prompts describe new behaviour); P910 after P905; P911 after P910; P912 after P907 (push/PR events);
P913 after P912.

Streams (max 3, user must request batching):
- A: P905, P906, P908, P909 (agent tooling + prompts; gitintercept/state.go/registry.go).
- B: P907, P912, P913 (tracking; reconcile/timeline/needsYou). Starts after P906 lands (reconcile
  shares gitintercept/afterGit).
- C: P910, P911 (sandbox model + UI). Starts after P905.
- Shared files: tracker.go (A: stop answer; B: events) — additive hunks; model/settings.go (A: stop/
  approval keys; C: sandbox/exec defaults); AgentPane.vue (A toggles; C sandbox section);
  needsYou.ts (B waits; C denial wait). Small overlap, listed.

## 5. Owner decisions (recommended default)

- D1 Smart-script defaults (tools Read/Grep/Glob, 1 USD, 15m): keep as editable defaults in script
  editor; tools default = provider default (all) — recommended: all tools, keep budget/timeout.
- D2 Exec defaults curl/kubectl/gh/docker/unknown: Allow all levels; owner adds Ask/Deny in exec rules.
- D3 Hardening preset content (credential files, SSH agent, keychain, ~/.claude, git hooks off,
  cache redirect): on when owner turns sandbox on; each item toggle visible.
- D4 Phone sandbox editing: no (read-only chip).
- D5 Found-links from assistant text: off (honours P824).
- D6 Spawn for step agents: allow.
- D7 Stop gate: off; non-blocking reminder on board/timeline.
- D8 Protected branches (GitPane) also render as agent deny: off; opt-in checkbox.
- D9 Keep exec git / state git helpers: keep as helpers with zero refusals (atomic bookkeeping,
  lease safety, recorded output).
- D10 Pending drafts / details.edit / task.create approvals: auto-accept with undo.

## 6. Guard N25 extension

N25 today (scripts/check-conventions.ts:59-62, 1481-1594) catches DisallowedTools writes, `.Deny =`,
block flags, refusing hook answers, deny literals, `--tools`, opencode deny. Holes and additions:

1. Hole: `SandboxDenies` (harness/sandbox.go:34-57) builds `"Edit","Write","NotebookEdit"` and
   `"Bash(git "+sub+":*)"` via concat; no pattern matches. Add pattern for `"Bash(` string concat and
   for bare tool-name literal slices returned from functions named `*Den*`/`*Disallow*`.
2. New: `agentsandbox.Input{`, `AccessWrite`, `AccessRead`, `WriteSandbox()` literals forbidden
   outside `OwnerPolicy` resolver and adeflow parse (owner YAML).
3. New: hook `"decision": "block"` / opencode `session.prompt` push allowed only in a function that
   reads the owner stop-gate setting (line allow names the setting check).
4. New: execcmd `Defaults: Levels{` containing `Ask` or `Deny` forbidden; defaults come from owner
   settings.
5. New: refusal strings in ade git gates — pattern on `refuse`/`E_` returns inside `gate*` funcs in
   gitintercept.go, mergegrant.go, rebase.go forbidden.
6. New: llmprompts `space.rule.*` text with `Never `, `only through`, `Not in Bash` forbidden.
7. Narrow allows: drop whole-file allows for ade/sandbox_tui.go and internal/scriptruns/sandbox.go;
   replace with line allows at the owner-policy application sites.
8. Doc: rename N25 meaning to "Kira never adds a rule, gate, refusal or sandbox the owner did not
   configure"; update agents.md P901 section to cover MCP tools, exec, git, prompts.
