# v0.3.28

Chapter v0.3.28, branch `chapter/v0.3.28`, tag `v0.3.28`. First phase `P769` (highest phase: `P768`,
in `docs/history/07-v0.3.15.md`, chapter v0.3.27).

Code review at chapter end: 2 rounds.

Batch (owner request): up to 3 phases run as concurrent streams, see `plans/batch.md`. Batch A: P770,
P771, P772. Batch B (after P771 lands): P773, P774, P775. P776 and P777 follow as streams free up.

| # | Phase | Status |
|---|-------|--------|
| P769 | Generic `exec` MCP tool: parsed shell, per-binary renderers, audited approvals, allow/deny rules and a response `select` filter; kubectl and restricted curl first, with side-by-side screenshots against `kube_read` and `api_request` | Done |
| P770 | Task list: border in the task colour, selected card keeps a same-width white border; drop the left ink stripe on tinted rows | Not started |
| P771 | CLI registry in Settings (binary, install steps, detection, renderer table) and one rule model shared by every `exec` tool | Not started |
| P772 | Git module slimming: remove stacks, undo, cherry-pick, revert, reset, global stash, sequencer buttons, stash-apply prediction | Not started |
| P773 | Remove the kubernetes module (cluster browser included) and the `api_request` tool, behind a parity gate against `exec` | Not started |
| P774 | `exec` renderers for docker and gh | Not started |
| P775 | Git through `exec` with audit, reconcile external branch changes, remove the ADE branch tool | Not started |
| P776 | `exec` commands in the ops panel with a working Stop | Not started |
| P777 | Remove the lease tool and its queues | Not started |
| P778 | Chapter close | Not started |

## P769

Agents get one `exec` tool instead of a tool per CLI. Kira never shows the owner a raw shell script:
it parses the command, classifies each binary's effect, and renders a short card ("Delete deployment
api in prod"). Goal of this phase: prove the approach on the two cases the owner doubts, curl and
kubectl, before any module is removed.

Scope:

- Real shell parser (`mvdan.cc/sh`, BSD-3; confirm license and that it is the only new dependency).
  Reject what the parser cannot reduce to a known command list: command substitution, `eval`,
  `source`, redirects to files outside the worktree, background jobs. Pipes and `&&` between known
  read-only commands allowed.
- Per-binary table: parsed argv in, `{effect: read|write|destructive, summary, details}` out. Regexes
  run only on parsed argv tokens, never on the raw string. Unknown binary or flag: refused with a
  message carrying the allowed grammar, unless the agent passes `outsideSubset: true`, which always
  prompts and shows the raw command.
- Agent declares `intent` and `effect`. Kira cross-checks against its own classification; a
  mismatch blocks and is audited.
- Renderers in this phase: `kubectl` (verb and noun grammar; reads `get/describe/logs/top`, writes
  `apply/scale/rollout`, destructive `delete`, `exec` always prompts) and `curl` (method, URL,
  headers, JSON body, auth by named secret; everything else outside the subset).
- Tool description generated from the renderer tables through `llmprompts`, so the supported subset
  and the escape flag are told to the agent without hand-written prose.
- Approval card reuses the shared approval dialog. Audit rows reuse the existing op log; no new store.
- Rules: one engine keyed on the rendered action. curl reuses `apiaccess` deny/allow rules and
  `dbMcp.apiDefault`; kubectl gets a per-cluster permission level for read, write and destructive
  (each allow, ask or deny; default read allow, write ask, destructive ask), and unknown binaries
  follow a default of ask or deny. Rules apply before the prompt; deny never prompts.
- `environmentId` argument for curl so environment variables work like `api_request`.
- Response `select`: optional jq expression (`gojq`, MIT; no env, no `input`, output cap, timeout)
  applied after secret masking; the card shows it as one "Return: ..." line. Non-JSON response with
  `select` is no error: the filter runs on the body as one string and the result states the mode. Size
  cap (2 MiB) applies before the filter; over-cap body keeps its last lines. No scripts in this phase.
- `keep`: optional map of names to jq expressions; each result is stored as a kept secret for later
  `{{secret.NAME}}`, never shown to the agent. Last commit, droppable.
- Keep `kube_read` and `api_request` untouched. Nothing is removed in this phase.
- Deliverable for owner review: screenshots of the same task as `exec` (restricted curl, kubectl) and
  as `api_request` and `kube_read`, back to back, for read, write and refused cases.
- Tests per CLAUDE.md: one scenario as backend flow test and as UI spec split at the IPC boundary.
  Unit tests only for the parser reduction rules and the effect classifier tables.

Out of scope here, owner decides after review: docker, gh, az/aws read-vs-write rule, read-only shell
basics, git through `exec` with audit, dropping the ADE branch tool (about 2,180 Go lines in
`ade/branch{request,rename,change,adopt}.go`, needs a reconcile step for external branch changes),
removing the kube module.

Plan: `plans/P769.md` (Opus), written before implementation.

### Result

`exec` ships behind Settings switch `dbMcp.execTool` (default off, hidden when off, tested). One command
per call: pipes and `&&` are refused for now; the parser keeps the reduction rules and classifier.

- `internal/execcmd`: `mvdan.cc/sh/v3` POSIX parse reduces to literal argv; any expansion, subshell,
  background job, `||`, list, assignment, heredoc, glob, brace list or tilde refuses (not escapable).
  Redirects `>`, `>>`, `<` only inside the symlink-resolved worktree. Renderer tables for `kubectl` and
  `curl` give effect, summary and details; grammar text is generated from them into the `command`
  argument description. Declared effect below Kira's own classification blocks. `outsideSubset` always
  prompts with the raw command; reduction refusals ignore it.
- kubectl runs the real binary (no shell, minimal env, kube module's path and kubeconfig). Reads on a
  cluster with `Mcp.Approval=allow` skip the prompt; write, destructive, `exec` and outside always
  prompt. Op rows are kind `kubernetes`.
- curl runs through `agentapi` (Plan, approval, Send), not real curl; no response review. No
  `environmentId`, so auth works only through kept `{{secret.NAME}}` or `{{plain.x}}` values; env-secret
  `{{token}}` auth is not possible via `exec`. The card never shows argv for curl.
- Approval kind `exec.run`; card `ExecBody.vue` (facts, argv, masked request, raw text when outside).
  `dbaudit` summary keeps intent, effect and outsideSubset, never the raw command.
- Tool-list budget raised by the measured cost of `exec`: 427 tokens (budget 4447).
- Tests: `execcmd` parse and classify unit tests (52), `TestExecToolHiddenWhileOff`, flow `TestExecTool`
  (contract `dbmcp-exec`), UI spec `approvals-exec.spec.ts` on the same contract. Fake `kubectl` persona
  added to the flow harness.
- Screenshots: `bun run screenshots -- execReview` writes 12 crops to `screenshots/crop/` (gitignored,
  not committed): read, write and refused for kubectl and curl, each against `kube_read` or
  `api_request`.
- Not done: audited refused rows for the contract come from hand-built entries in the shot file, not a
  live session-server run; the external helper-token server is never audited.

Iteration 2 (`plans/P769-iter2.md`), 9 commits:

- curl: `exec` applies `apiaccess` deny/allow rules and `dbMcp.apiDefault`; `environmentId` maps to the
  agentapi environment. Allow rule or approval `never` now runs a curl write unasked; owner accepted
  login-then-use under an allow rule.
- kubectl: per-cluster `mcp_exec_read/write/destructive` (allow|prompt|deny, defaults allow/prompt/prompt),
  migration `0115_p769_kube_exec_levels`, cluster dialog "Run with exec". Deny refuses without prompt.
- `dbMcp.execUnknown` ask|deny governs `outsideSubset`; fails closed on an unreadable value.
- `select`: gojq (v0.12.20) restricted runner, no env, `input`/`import`/`halt` refused, 2 s, 64 KiB output,
  1000-byte expression. JSON or text mode with hint; 2 MiB input keeps last lines. Card shows "Return".
- `keep`: map name to jq filter, stored as secret kept variables (max 8, curl 2xx or kubectl exit 0),
  masked from output; card shows "Keeps". kubectl keep values bind to no origin.
- Tool-list budget now 4647 tokens (select and keep descriptions, stock jq patterns).
- Tests: flow `TestExecTool` subtests for each case with contract `dbmcp-exec`; UI specs
  `approvals-exec`, `kubernetes-mcp`; screenshots `exec-review-select`, `exec-review-keep`, rule and level
  refused audit rows, cluster levels dialog.
- Not done: two kube-review visual baselines differ legitimately and need an owner snapshot update;
  wails bindings not regenerated (no wails3 here, untracked); refused-audit rows for rule/level denials are
  hand-built in the shot file, not reachable in the external-session flow.

