# v0.3.28

Chapter v0.3.28, branch `chapter/v0.3.28`, tag `v0.3.28`. First phase `P769` (highest phase: `P768`,
in `docs/history/07-v0.3.15.md`, chapter v0.3.27).

Owner request: chapter stops after P769. Owner reviews the result and decides whether the later
direction (below) is worth building. No chapter close row until then.

| # | Phase | Status |
|---|-------|--------|
| P769 | Generic `exec` MCP tool: parsed shell, per-binary renderers, audited approvals; kubectl and restricted curl first, with side-by-side screenshots against `kube_read` and `api_request` | Not started |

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
