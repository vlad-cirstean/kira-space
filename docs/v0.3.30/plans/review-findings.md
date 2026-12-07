# v0.3.30 code review findings

Base: `28c33d055` (tag v0.3.29). No earlier review session exists in this chapter. Diff: `28c33d055..HEAD`
on `chapter/v0.3.30`.

Scope:

- P813 flows dedupe: Go flow tests and `flowharness` helpers.
- P814 Part 1 (Go): adapters (`LeafChildren`, `runArrayQuery`), `adeflow` YAML helpers, `dbmcp`
  gated exec (`runGated`, `gatedCLI`, `decideOrDeny`), `gitreview` store (`loadRecords`, `session`),
  `execcmd`, `enginecache`, `connfiles`, `repos`.
- P814 Part 2 (frontend): `useLayoutStore` taking ADE width (`adeLayout.ts` deleted),
  `hydrateThenSubscribe`, `repoTabs` preview reuse, `useInlineEdit` trim option, `revealExpiry`
  drop, `DbQueryBody` exemption, docker-ui `ResourceList`, `useMonacoTextEditor`, `useStepMoves`,
  `viteAppConfig` inventory plugin.
- lint:dup fix commits.
- Dedup toolkit `scripts/dedup/` (sweep, mapper, usage, capindex, flows, signals), `package.json`
  scripts, `go.mod` tools, `.githooks/pre-push`, `scripts/hook-scope.sh`, `.github/workflows/pr.yml`.
- One-hop callers of changed symbols.

Dimensions with no findings:

- Security: none. No credential reads, auth headers or token commands were added. G5 paths are
  untouched. The `dbmcp` gated exec keeps its order: decide, resolve path, ask, recheck, re-decide.
- Performance and resource efficiency: none.
- Production behaviour (Go and frontend): no regression found. Each merged helper matches every
  original's cleanup order, error returns and abort race. The preview-tab eviction change in
  `repoTabs` is already declared (`P814-part2.md:228`). Frontend rules hold: `<script setup
  lang="ts">`, shadcn-vue primitives, Tailwind, VueUse timers, and the ADE width in
  `useLayoutStore`.
- Lost test coverage: none. Each removed Go or UI case has an equal assertion elsewhere. Examples:
  `remote_test.go:222` RemoteRefUpdated, `worktree_remove_test.go:56` WorktreeLocked,
  `e2e_db_select_chain_test.go:107-115` masked held raw, and `assertRefused` keeping the secret-leak
  check.

## Findings (most severe first)

### 1. important: `usage.ts --audit` greps raw transcript, injected context included

- Location: `scripts/dedup/usage.ts:267-276` (`auditId`). Line 274 tests each pattern against the
  whole JSONL `text`.
- Problem: the contract in `P808.md:113` says this audit greps tool inputs and outputs. Commit
  `667d81880` ("audit ignores injected context") moved `auditProblems` to `touchedText` for exactly
  this reason. `auditId` was left on raw text, so the system prompt, CLAUDE.md attachments and the
  user prompt all count.
- Failure scenario: an agent prompt says "never read `testdata/confirmed.json`", and the operator
  runs `usage.ts --audit <id> --forbid confirmed\.json`. The pattern matches the prompt line itself.
  The audit exits 1 and the unit is wrongly discarded or re-run, which burns budget on a clean
  agent. The same happens for any forbidden path quoted in CLAUDE.md.
- Fix: test against `touchedText(text)`, as `auditProblems` does. To match `sweep` semantics, use
  tool inputs only (`toolCalls(text, /./)`). Add one spec case with the pattern only in a
  system/user line, and expect exit 0.

### 2. nit: `dup:map:run --status` fresh per card mixes in sweep spend

- Location: `scripts/dedup/mapper.ts:1213-1216` and `:1230` (`status`).
- Problem: the numerator sums every kept line in `testdata/spend/index.jsonl`. That log also holds
  `flow`, `tune`, `close` and, through `sweep.ts` (which imports `SPEND` from `mapper`), `judge` and
  `refute` lines. Today the log has 18 judge lines. The denominator counts only mapper plan cards.
- Failure scenario: after the sweep runs, "fresh per card" and "projected remaining" grow by the
  whole judge/refute spend divided by mapper cards. This overstates the remaining index cost, and an
  operator may stop or re-budget a mapper run that would fit.
- Fix: restrict the numerator to kinds whose units live in the mapper plan. Either filter
  `s.kind === 'ref' || s.kind === 'map'`, or keep only lines whose `unit` is in `plan0`.

### 3. nit: `LeafChildren` doc says "relational adapters"

- Location: `apps/kira-space/internal/adapters/tree.go:22`.
- Problem: `mongo/adapter.go:214` now calls it too, and Mongo is not relational. A reader trusting
  the doc may change the helper's semantics for SQL only and break Mongo's tree.
- Fix: say "adapters' shared Children leaf check".
