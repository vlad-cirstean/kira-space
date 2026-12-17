# v0.3.40

Chapter v0.3.40, branch `chapter/v0.3.40`, tag `v0.3.40`. First phase `P905` (highest phase: `P904`, chapter
v0.3.39 close). Starts from `main` at v0.3.39 (`cfb62de13`).

Owner request 2026-12-17: Kira only helps. It adds no rule, gate, refusal or sandbox the owner did not configure,
it tracks what happens so the owner sees and understands the state of a piece of work, and the only sandbox is
the one the owner picks by hand. Analysis: Opus report 2026-12-17 (scratch, not in the repo); decisions below are
its recommended defaults, accepted by the owner except where a row says otherwise.

Decisions (owner, 2026-12-17):
- Only the manual sandbox stays (the choice the owner makes when starting a session). Remove every automatic or
  agent-chosen sandbox, the step `sandbox` block and the legacy YAML workflow converter and step parser.
- A sandbox allows the task folder and the task's worktree folder `<wt root>/<task id>/` automatically; Kira creates
  that folder with the task and worktrees the agent creates go there by default (an offer, never a refusal).
- The sandbox gets network rules (an owner host allowlist); command restrictions come later.
- Git: the agent runs any git or `gh` command in Bash or exec. Kira tracks branches, worktrees, pushes and PRs from
  git's own state and the hook events, never refuses, never asks.
- Defaults: smart scripts get all tools (budget and timeout stay editable defaults); exec defaults for `curl`,
  `kubectl`, `gh`, `docker` and unknown commands are Allow; stop gate off (non-blocking reminder); drafts, detail
  edits and sub-task creation auto-accept with undo; step agents may spawn; protected branches are not agent denies;
  links found in agent text stay off; phone shows the sandbox read-only; the exec and `state` git helpers stay with
  zero refusals.

Streams (cap 3, per `docs/WORKING_AGREEMENT.md` "Streams"), each its own worktree; table order stays the phase
order. Dependencies: P906 after P905; P907 after P906; P908 after P906; P910 after P905; P911 after P910; P912 after
P907; P913 after P912. Wave 1: stream A P905, stream B P909. Later waves start as dependencies land: A continues
P906, P908; C P910, P911; B continues after P909 with P907, P912, P913 once P906 has landed. Shared files (small,
additive hunks): `ade/tracker.go`, `storage/model/settings.go`, `AgentPane.vue`, `needsYou.ts`,
`scripts/check-conventions.ts`, docs.

Chapter end: last phase, 1 review round, close phase, PR. No local non-UI full run (owner 2026-12-17; PR CI covers
it). Owner 2026-12-17: close the chapter itself when its phases are done, no approval step.

Owner rule 2026-12-11 (standing): after a chapter PR opens, also watch the post-merge workflows. Only a failed
release is fixed, in a new chapter with its own PR. Any other failing workflow goes to
`docs/architecture/known-open-items.md` for the next chapter.
Owner 2026-12-12 (standing): keep it simple; every plan weighs the simpler, more flexible solution first. Every
user-visible change ships on desktop and mobile; each plan names its phone surface and spec or says why none.

| # | Phase | Status |
|---|-------|--------|
| P905: Remove Kira-made sandbox and narrowing | Remove every sandbox, restriction or narrowing Kira applies on its own: the automatic smart-script sandbox in worktrees (`scriptruns/sandbox.go`, `appwire.go`), the orchestrator's agent-chosen spawn sandbox (`ade/sandbox_tui.go` `agentSandboxPlan`, `spawn.go`, `agentmcp/state.go`), the git denies in `harness.SandboxDenies`, silent hardening extras (hooks off, credential, SSH agent and keychain denies) unless the owner's manual sandbox asks, headless runs dropping the owner's `permissions.allow` and permission mode (`claude/settings.go`, `opencode/settings.go`), the step `sandbox` block and its parser, and the legacy YAML workflow converter and step parser (`adeflow/parse.go`, `options.go`, `steps.go`, `convert.go`) where nothing else uses them. The owner's manual sandbox choice stays. N25 part 1: catch the `"Bash("` concat and denial literal slices, narrow whole-file allows to line allows. Tests: flow (smart run in a worktree launches with no deny; headless gets owner allow and mode; spawn has no sandbox parameter); UI spec (no sandbox badge on a smart run; spawn dialog has no sandbox); phone spec or reason none. Docs `agents.md`, `ade-agents.md`. | Pending |
| P906: Git pass-through | Exec git `push`, lease and delete default Allow; remove every refusal in `ade/gitintercept.go`, `mergegrant.go`, `rebase.go`, `reservedBranchText` (`agenttools.go`), the forced `wt_XXXXXXXXXX` worktree path, `launchGate` requiring a branch or worktree to start a session, and the orchestrator-only limit on `state` branch and worktree actions; auto `repo.declare`. Advisory notes stay as result text only. Kira creates `<wt root>/<task id>/` with the task and the agent creates worktrees there by default (an offer). Delete the P885 known-open item. Tests: flow (step agent pushes through exec without a card; switch and rename to any branch pass; a worktree at a custom path is adopted; an undeclared repo is auto-declared); UI spec (no approval card for exec push); phone parity or reason none. | Pending |
| P907: Passive git tracking | Kira tracks branches, worktrees, pushes and PRs from git state, never from the agent's report. Reuse the existing repo watcher (confirm it covers `HEAD`, `refs/`, `packed-refs`, `worktrees/*/HEAD`; extend it, never add a second); `git worktree list --porcelain`, `for-each-ref` and `symbolic-ref` as the snapshot, debounced and only on shell tool calls and stop; fall back to the command line for reftable. Attribute a new worktree to a task by the creating session (hook events carry the session) and by path under `<wt root>/<task id>/`; unattached ones show with one-click attach and the candidates when ambiguous; record pushes from remote tips; infer base as inferred; look PRs up by branch through the host. Generalise `afterGit` in `ade/reconcile.go`. First step of the plan: measure snapshot cost. Tests: flow (Bash `git switch -c`, `git push` and `gh pr create` produce a branch row, a push event and a PR link; two sessions in one repo give an unattached worktree with candidates); UI spec (branch, pushed state and PR chip); phone parity. | Pending |
| P908: Prompts as offers | Rewrite `space.rule.*` fragments, the headless suffix and instructions and the compact reminder as offers: no "Never", "only through" or "Not in Bash" about git, worktrees or tools; drop the git fragments from `RequiredFragments`; offer the task's worktree folder; update goldens and the prompt budget (lower only). Tests: flow (rendered prompts hold none of those phrases; an owner override without the git fragments is accepted); UI spec (the prompt editor accepts the override). | Pending |
| P909: Stop gate and approvals owner-configurable | Owner settings for the stop gate (default off; a non-blocking reminder on the board and timeline instead, and the one-block-per-stop answer only when on), `task.create` (default auto-create with undo), draft decisions (a wrong-stage draft is accepted and marked stale; other agents' notes, links and proof default to accept), `details.edit` (default accept), review-task writes and step-agent spawn (default allow). Exec defaults for `curl`, `kubectl`, `gh`, `docker` and unknown commands become Allow, owner edits to Ask or Deny. Files: `ade/stopgate.go`, `tracker.go`, `claude/hooks/http.go`, `opencode/hooks/plugin.js`, `ade/taskcreate.go`, `taskfiles/decide.go`, `execcmd/*`, `storage/model/settings.go`, `AgentPane.vue`. Tests: flow (a stop passes with the setting off and blocks once with it on; a sub-task is created without a card); UI spec (the toggles; the timeline shows undo); phone parity or reason none. | Pending |
| P910: Manual sandbox and network rules | One resolver (`agentsandbox.OwnerPolicy`) for the manual sandbox choice; every launcher calls it. The sandbox allows the task folder and `<wt root>/<task id>/` automatically (a flow test where a sandboxed agent creates a worktree there and commits). Network: `on`, `off` or `off` with an owner host allowlist (reuse `agentsandbox.HostAllowlist` and the proxy, no second proxy). Mark each setting enforced or advisory per platform. A sandbox denial raises a wait and a timeline event, never a silent failure. Keep the write-deny on Kira's derived task files. Primitives row; N25 part 2 (forbid sandbox literals outside the resolver; restate N25 as "Kira adds no rule, gate, refusal or sandbox the owner did not configure"). Tests: flow plus an opt-in real `claude` row (Sonnet) for the sandbox. UI half in P911. | Pending |
| P911: Sandbox UI | The launch menu's sandbox choice gains network rules and the host allowlist; a task chip shows the active sandbox, enforced or advisory; a denial shows as a wait; the phone shows a read-only chip and the denial prompt. Shadcn-vue, Tailwind, a Pinia store, TanStack Query. Tests: UI spec and phone spec on a shared contract; visual baselines from the CI artifact. | Pending |
| P912: Timeline of what Kira observes | Timeline events with actor `kira`: session start and end, finished, needs input, compaction, push, PR open and merge, CI change, sandbox denial, reminder sent; the last tool per session persisted. Desktop and phone. Tests: flow (a scenario emits the events in order); UI spec and phone spec on a shared contract. | Pending |
| P913: Status at a glance | New wait kinds (finished and unseen, sandbox blocked, uncommitted work after the session ended, idle for long); several status chips on a task; per-branch diffstat on the branch wire (`adewire/wire.go`); phone parity. Tests: flow (the branch wire carries the diffstat; a session that ends with a dirty tree raises a wait); UI spec and phone spec. | Pending |
| P914: Close the chapter | Per root `CLAUDE.md` "Closing a chapter": mark this row Done and write its Result, append the `<!-- chapter v0.3.40 -->` history block, `git rm -r docs/v0.3.40/`, push, open the PR. Done by one Sonnet implementer, no plan. | Pending |
