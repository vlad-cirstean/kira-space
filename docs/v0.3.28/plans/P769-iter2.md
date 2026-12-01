# P769 amendment (iter2)

Base: `3dd4cfa9b` (P769 implemented in 15 commits; SPEC row widened with rules, `environmentId`,
`select`). Plan against current tree. Line refs are current. One sequential Sonnet implementer.

Adds four things the shipped `exec` lacks: rules before the prompt (curl and kubectl), unknown-binary
default, `environmentId` for curl, response `select`. Then, as last droppable commit, owner's `keep`.

Owner decisions folded in (override SPEC wording, update SPEC in commit 1):

- `select` on a non-JSON body is no error. Filter runs on the body as one string, result states the mode.
- Size cap applies before the filter. Over-cap body keeps its last lines (tail) and says so.
- `keep` ships as its own last commit and can be dropped without touching the rest.

## 1. Seams and rules (curl)

Facts:

- `exec` curl already goes through `agentapi.Plan` (`dbmcp/exec_tools.go` curl :248-284). Plan calls
  `checkAccess` (`agentapi/resolve.go` :75-91), which calls `apiaccess.Policy.Decide`
  (`apiaccess/policy.go` :164-184). A deny rule returns an error; with no match, `dbMcp.apiDefault`
  deny returns an error, ask gives `VerdictUnmatched`. Allow sets `Planned.AllowedByRule`
  (`agentapi/types.go` :105).
- Policy built in `bridge/dbmcp_api.go` AgentAPIAccess :37-53 (Compile rules, `WithDefault(APIDefault)`,
  fail closed). Same policy object serves `exec` and `api_request`: no second engine needed.
- Rules UI: `frontend/src/studio/workbench/settings/ApiAccessRulesSection.vue` (rule list plus
  `apiDefault` ask/deny `SecondaryTabs`, patches `{dbMcp:{apiRules}}`, `{dbMcp:{apiDefault}}`).
  Settings `storage/model/dbsettings.go` APIRules :32, APIDefault :34.
- So deny and default-deny already refuse curl before any prompt (Plan error, `errResult`, audit row
  `refused`). Gap: prompt rule at `exec_tools.go:267` is
  `r.plan.Effect != execcmd.Read || needsAPIApproval(...)`: an allow rule never skips the prompt for a
  write, and `Approval "never"` is ignored for writes.

Change:

- `exec_tools.go:267` becomes the `api_request` rule (`api_tools.go:131`):
  `needsAPIApproval(s.apiSettings(), ap) || ap.MissingInputs() > 0`. `needsAPIApproval` (:229-237)
  already returns false on `AllowedByRule`, false on approval `never`, read auto-approve per env.
- Keep the `exec` effect cross-check (declared vs Kira's) before Plan; unchanged.
- No UI change for curl rules. Tool description adds nothing; a deny surfaces as the rule's error text.
- Do not gate `exec` curl on `dbMcp.apiRequests` switch (owner question Q1).

## 2. kubectl levels and unknown default

Today: `exec_tools.go` kubectl :170-206 prompts when
`r.plan.Prompt || r.plan.Effect != execcmd.Read || c.Mcp.Approval != "allow"` (:189). `kube_read`
keeps reading `Mcp.Approval` (prompt|allow) via `kubeApprove` (`kube_tools.go` :178); untouched.

Storage:

- Migration `apps/kira-space/internal/storage/migrations/0115_p769_kube_exec_levels.sql` (latest is
  `0114_p767_legacy_colours.sql`; pattern `0105_p717_kube_mcp_review.sql`):
  `ALTER TABLE kube_clusters ADD COLUMN mcp_exec_read TEXT NOT NULL DEFAULT 'allow' CHECK (mcp_exec_read IN ('allow','prompt','deny'))`,
  same for `mcp_exec_write` and `mcp_exec_destructive` with default `'prompt'`.
- Values `allow|prompt|deny`, same as connection MCP classes (`ConnectionMcpTab.vue` :94-127). UI
  label for `prompt` is "Ask".
- `kubernetes/types.go` McpSettings :45-53 gains `Exec ExecLevels \`json:"exec"\`` with
  `Read, Write, Destructive string`. `SetMcpArgs` :61 carries it.
- `kubernetes/service.go` SetMcp :331-357: empty level fills its default, any other value outside the
  three refuses (reuse a `validLevel` beside `validApproval` :326). `bound.go` SetMcp :42 passes through.
- `storage/repos/kube_clusters.go`: `kubeClusterCols` :23-28, SetMcp :51-63, `scanKubeCluster` :84-100.
- Regenerate kiraschema:
  `go test ../../apps/kira-space/internal/storage -run "TestKiraSchema|TestSchemaSnapshot" -update`;
  commit `internal/kiraschema/kiraschema_gen.go` and `testdata/schema.sql` changes.
- Migration test beside `storage/migrate_p603_test.go` (TestMigration0097KubeMcpAccess pattern):
  existing row gets `allow/prompt/prompt`; bad value rejected by CHECK. One test only.
- Bindings: `wails3 task common:generate:bindings` (kubernetes `models.ts`).

Wire and UI:

- `frontend/src/studio/kubernetes/wire.ts` KubeMcpSettings :31-40 adds
  `exec: { read: KubeExecLevel; write: KubeExecLevel; destructive: KubeExecLevel }`;
  `control.ts` setMcp :24 passes it.
- `components/ClusterMcpDialog.vue`: under the existing approval field, a "Run with exec" group of three
  `SecondaryTabs` (Read, Write, Destructive), each Allow/Ask/Deny, shown only when `enabled`. Reuse
  `ConnectionMcpTab.vue` modeOptions labels (`common.action.deny.label`,
  `studio.project.connectionDialog.mcp.allow.label`, `.prompt.label`). Testid
  `cluster-mcp-exec-<effect>-<level>`. Tailwind only, no scoped style. New i18n keys for group title
  and three row labels; run copy-coverage.
- Contracts `tests/contract/dbmcp-kube.json`, `kubernetes.json`: regenerate with the new `exec` field.

Decision in `exec` kubectl (replaces :189):

```
level := c.Mcp.Exec.<for r.plan.Effect>
deny   -> errResult("cluster <name> denies <effect> commands through exec"), no prompt, audit refused
allow  -> run unasked, unless r.plan.Prompt (kubectl exec subcommand) forces ask
prompt -> ask
```

After approval, recheck switch and cluster as today, and recheck level is not now `deny`.
`c.Mcp.Approval` is no longer read by `exec`.

Unknown-binary default:

- New setting `dbMcp.execUnknown` `ask|deny`, default `ask`. Lives beside `ExecTool`:
  `model/dbsettings.go` DbMcpSettings :48 and DbMcpPatch :102; `repos/settings.go` read :72 and
  UpsertOptional :361, read fail closed like `readAPIDefault` :105-118 (unknown value reads `deny`);
  `settingsDomain.ts` schema :160 and defaults :354, :457.
- `bridge/dbmcp.go` execConfig :317 passes it into `ExecConfig` (`exec_tools.go` :21-28) as `Unknown`.
- Applies on the `outsideSubset` path (`exec_tools.go` outside :208-226). `deny` refuses before any
  prompt: "commands outside the kubectl and curl subset are denied in Settings". Without
  `outsideSubset`, unknown binary keeps today's refusal with grammar.
- UI: `StudioMcpServerPane.vue`, beneath the exec switch (template :182-184), an Ask/Deny
  `SecondaryTabs`, shown when exec is on. Testid `settings-db-mcp-exec-unknown-<value>`.
- An outside command naming `kubectl` stays on the outside path (raw command, process PATH, always
  asks); cluster levels do not apply (Q2).

## 3. environmentId (curl)

- `execArgs` (`exec_tools.go` :39-44) gains `EnvironmentID string \`json:"environmentId,omitempty"\``.
- curl() passes it into `agentapi.Input.EnvironmentID`, as `apiRequestArgs.input()` does
  (`api_tools.go` :88-95). Unknown id refuses via `environmentOf` (`agentapi/resolve.go` :93-102,
  "no environment %q; call list for the ids").
- Non-curl command with `environmentId` refuses: "environmentId applies to curl only".
- Env `AutoApproveReads` then works for exec curl through `needsAPIApproval` (section 1).
- llmprompts `DbmcpToolExec` (`llmprompts/registry.go` :913-923) adds arg `environmentId`, same text as
  `api_request` :887 ("From list. Omit for none.").
- Card already shows the planned request; env name comes with `Planned` (no card change).

## 4. select

Library:

- `github.com/itchyny/gojq v0.12.20` (MIT). Linked imports: stdlib plus
  `github.com/itchyny/timefmt-go v0.1.9` (MIT). go.mod gains test or CLI-only requirements not linked
  into the binary (go-cmp BSD-3, itchyny/go-yaml Apache-2.0, mattn/go-isatty MIT, mattn/go-runewidth MIT,
  clipperhouse/uax29/v2 MIT, x/sys BSD-3). Verify with `go version -m` on the built binary that only
  gojq and timefmt-go are new. Record license check in commit body.

Runner: new `apps/kira-space/internal/execcmd/selectq.go`.

- `CompileSelect(expr string) (*gojq.Code, error)`: refuse empty, over 1,000 bytes, or failing parse.
  `gojq.Compile` with no options. Probe on v0.12.20 confirms:
  - `env`, `$ENV` give `{}` (no `WithEnvironLoader`).
  - `input`, `inputs` fail at compile ("input(s)/0 is not allowed").
  - `debug`, `stderr`, `input_filename`, `input_line_number`, `$__loc__`, `$__prog_args`: not defined.
  - `import`, `include`: "cannot load module".
  - `halt`, `halt_error` yield `*gojq.HaltError` at run: runner refuses it as an error.
  - `now` works; harmless.
- `RunSelect(ctx, code, input any) (out any, err error)`: `RunWithContext` under a 2 s timeout;
  collect values while summing their JSON size, stop over 64 KiB (`execOutputMax`) with
  "select output over 64 KiB; narrow the filter". One value returns as is, several as an array, none as
  `null`.
- Compile at call start, before Plan or approval, so a bad expression never reaches the owner.

Input and modes:

- Input cap: 2 MiB (`agentapi.MaxScriptBodyBytes`). Cap runs before the filter, on the masked body.
- Over cap: keep last whole lines within cap (tail), drop a partial first line. Result says
  `truncated: true` and the kept size.
- JSON mode when the capped body parses as JSON (`json.Decoder` with `UseNumber`, gojq handles
  `json.Number`). Otherwise text mode: input is one string. A truncated JSON body is text by
  construction; the mode line tells the agent.
- Result shape: `{"select": {"mode": "json"|"text", "inputBytes": n, "truncated": bool}, "output": <value>}`
  plus a `note` line, e.g. "filter ran on text, 18 KB". Masking runs again on the output (`raw.Mask`,
  as transform does): kept and env secrets never return.
- Hint: in text mode, a run error matching "expected an object but got: string", "expected an array
  but got: string" or "cannot iterate over: string" appends
  `response is text, not JSON; use split("\n") to work with lines`.

Where it runs:

- curl: when `select` (or `keep`) is set, `in.ScriptBodyBytes = agentapi.MaxScriptBodyBytes` (as
  `api_request` transform does, `api_tools.go:148`) and new `Input.TailCap bool` (not part of
  `sameRequest`, types.go :123). In `agentapi/send.go` maskResult :254-280, `TailCap` makes the cap a
  tail cut on line boundaries after masking (new `capTail` beside `capText` :283) and sets the
  existing truncated flag. Filter runs on `Result.Body`.
- kubectl: `spawn` (`exec_tools.go` :229-246) gets the select path: stdout tail-capped at 2 MiB, then
  filter, then `execOutputMax` on output. Without select, today's head cut at 64 KiB stays.
- outside path: `select` refused ("select applies to kubectl and curl"). Outside output is never
  filtered.

kubectl `-o json`:

- With `select`, the verb's flag table (`execcmd/kubectl.go`) has `--output`, and argv has no `-o` or
  `--output`: append `-o json` to argv before classify. Implementer reads the table to list verbs
  (expected `get`, `apply`, `scale`, `rollout status` no; check each). Card argv and op row show it.
- Verb without `--output` (`logs`, `describe`, `top`, `delete`): text mode, no injection.
- Agent-given `-o yaml` with select: text mode, no change.

Card and audit:

- `exec_approval.go` execPayload :46-56 adds `Select string \`json:"select,omitempty"\``;
  `execItemParts` :58-97 adds a "Return: <expr>" item. `packages/shared/domain/dbmcp.ts`
  execPayloadSchema :382-405 adds `select: z.string().optional()`. `ExecBody.vue` adds one
  `ApprovalDetailItem` "Return", font-data, expression as text.
- `dbaudit/recorder.go` summaryKeys :34-38 adds `"select"` and `"environmentId"`. The expression is
  agent text, no value; `oplog.RedactJSON` still runs on the summary.

Description and budget:

- `DbmcpToolExec` args: `select` "jq filter on the response, after masking. JSON body: filter gets the
  parsed value. Other text: one string; use split(\"\\n\"). Over 2 MiB: last lines kept." Keep
  description under `toolDescriptionMax` 300.
- Remove from SPEC the "non-JSON returns a clear error" line (commit 1).
- `toollist_budget_test.go`: measure, raise `toolListTokenBudget` (4447) by the measured delta, one
  comment line naming P769 iter2 and the cost.

## 5. Tests

Flow, `internal/flows/dbmcpflow/exec_test.go` TestExecTool :37, new subtests, each a contract key in
`tests/contract/dbmcp-exec.json` (contractExec):

- `curlDenyRule`: deny rule on host; refused before prompt; no op row; audit refused.
- `curlAllowRule`: allow rule on host; POST runs with no approval raised.
- `curlEnv`: environment with var `{{token}}` in a header; request goes out with value, card and
  result masked.
- `kubeLevelDeny`: cluster `destructive: deny`; `kubectl delete` refused, no prompt, no spawn.
- `kubeLevelAllowWrite`: cluster `write: allow`; `kubectl scale` runs unasked.
- `unknownDeny`: `execUnknown: deny`; outside command refused, no prompt.
- `selectJSON`: `kubectl get pods` with `select: ".items[].metadata.name"`; argv has `-o json`;
  output names; card payload `select`.
- `selectText`: curl text body, `select: 'split("\n") | map(select(test("ERROR")))'`; mode text.
- `selectTail`: body over 2 MiB of lines; `truncated: true`, last line present, first absent.
- `selectHint`: text body, `.foo`; error ends with the hint.

UI, `tests/ui/studio/approvals-exec.spec.ts`: same keys that raise or refuse a card (`curlDenyRule`
audit row, `kubeLevelDeny` audit row, `selectJSON` card "Return:" line, `curlEnv` card). Cluster dialog:
extend `tests/ui/studio/kubernetes-mcp.spec.ts` with set and save of three levels. Settings pane:
`execUnknown` toggle in the existing exec settings spec.

Unit, `execcmd/selectq_test.go`, table only: each restricted name (env, $ENV, input, inputs, debug,
stderr, input_filename, halt, halt_error, import, include), timeout (`[range(1e9)]`), output cap,
tail cap on line boundary. Nothing else gets a unit test. Migration test per section 2.

Screenshots (`tests/screenshots/studio/execReview.shot.ts`):

- Re-capture: `exec-review-curl-write` (no visual change expected, re-run confirms), cluster MCP dialog
  crop in `kube-review` visual.
- New: `exec-review-curl-rule-refused` (audit row), `exec-review-kube-level-refused`,
  `exec-review-select` (card with "Return:"), `exec-review-cluster-levels` (dialog). Commit 9 adds
  `exec-review-keep`.

## 6. Ordered commits

1. `docs: amend P769 SPEC for select text mode and keep` (SPEC bullet only).
2. `feat(exec): apply API rules and approval setting to curl` (exec_tools :267, flow subtests
   curlDenyRule, curlAllowRule).
3. `feat(kubernetes): per-cluster exec levels` (migration 0115, model, service, repo, kiraschema,
   migration test, bindings, wire, dialog, i18n, contracts).
4. `feat(exec): apply cluster levels and unknown-binary default` (exec kubectl decision, `execUnknown`
   setting end to end, StudioMcpServerPane control, flow subtests kubeLevel*, unknownDeny).
5. `feat(exec): environmentId for curl` (args, Input, description, curlEnv).
6. `feat(execcmd): restricted jq runner` (gojq dependency, selectq.go, unit table).
7. `feat(exec): response select` (agentapi TailCap, kubectl `-o json`, card, schema, audit key,
   description, budget, flow subtests select*).
8. `test(exec): UI specs and screenshots for rules, levels and select`.
9. `feat(exec): keep response values as secrets` (section 7; droppable).

Run per commit: Go build, `go vet` on touched packages, typecheck, lint. Near end: own flow and UI specs
once, `bun run screenshots -- execReview`.

## 7. keep (commit 9, droppable)

Shape: `keep: {"NAME": "<jq expr>"}`, at most 8 names.

Where kept values are written today: `dbmcp/kept_script.go` commit :551-593 via `KeptStore.Put`
(`dbmcp/kept_tools.go` :19) into `keptvars.Store.Put` (`keptvars/store.go` :190-245); summary via
`keptSummary` :528, failure via `keptFailure` :543; source via `keptSourceOf` :681.

Rules:

- Name: `keptvars.ValidName` (`^[A-Za-z][A-Za-z0-9_]{0,39}$`), refused at call start.
- Expression: same `CompileSelect` at call start; same input (capped, masked, mode) as `select`.
  `keep` alone also sets `ScriptBodyBytes` and `TailCap`.
- Run after the response, only on HTTP 2xx (curl) or exit 0 (kubectl). Otherwise nothing kept, result
  says why.
- Result `null`, empty string or no value: error for that name, nothing stored for it. Several values:
  error ("keep needs one value"). Value JSON over `keptvars.MaxValueBytes` (1 MiB): `ErrTooLarge`.
- Store: `Put{Scope: keptScope(ctx), Name, Value, Secret: true, Source{Kind: SourceScript, MCP: "exec",
  Tool: "exec", Request: masked method and URL (curl) or argv text (kubectl)}, Origin, TTL: Retention()}`.
  Origin: request origin for curl (binds value to that host, like `api_request` kept secrets); empty for
  kubectl (unbound, as `kube_script` does).
- Overwrite: same name from a script source replaces; a user-supplied name refuses with `ErrNameTaken`;
  scope and store caps refuse, never evict. Expiry and review UI unchanged.
- Partial: each name stands alone; result lists kept names and failures (`keptSummary`, `keptFailure`
  shape: names, type, bytes, never value).
- Masking: input is already masked, so a known secret cannot be kept in clear. A new token from a login
  body is not yet masked and is stored; it is masked from then on via `s.Kept.Secrets()` in `newMask`
  (`agentapi/send.go` :185-209), so the agent never sees it, not even in this call's output or
  `select` result.
- Card: execPayload `keeps []string` (names only), ExecBody "Keeps: A, B". Audit summary key `keep`
  lists names; `recorder.go` summarise keeps the key only if value is a name list (convert map to sorted
  names in exec before audit args, or add a keep branch beside `runQuerySummary`).
- Description: `keep` arg "Store named jq results as secrets for later {{secret.NAME}}; you never see
  them."
- Budget re-measured in same commit.
- Tests: flow subtest `keepLogin`: POST /login returns `{"token":"t-123"}` with `keep: {"tok":".token"}`,
  then GET with `Authorization: Bearer {{secret.tok}}`; server sees the token; card payload, result
  and audit row never contain `t-123`. Second subtest `keepNull`: `.missing` stores nothing, error names
  it. UI spec same key, card shows "Keeps: tok". Screenshot `exec-review-keep`.

Not covered: several requests in one approval (login and use are two approvals unless rules allow
them); `keep` on the outside path; plain (non-secret) kept values; reading a kept value back.

## 8. Risks

- Dropping always-ask for curl writes: an allow rule or approval `never` now runs writes unasked. Same as
  `api_request`; intended by SPEC. Flag in Result.
- Tail cut of JSON yields text mode silently changing filter meaning; mitigated by mode and truncated
  flags in every result.
- gojq `now` and `@base64d` allowed; no I/O reachable. `limit`/`repeat` bounded by timeout and output cap.
- `-o json` injection changes argv the owner sees; card shows final argv, so approval stays honest.
- Migration on `kube_clusters` touches a hot table; additive with defaults, no backfill.
- kubectl keep values unbound to an origin can be sent to any host via curl. Same as `kube_script`
  kept secrets today.

## 9. Owner questions

- Q1: should `exec` curl also require `dbMcp.apiRequests` on? Plan: no, `execTool` alone gates it.
- Q2: should an `outsideSubset` command naming `kubectl` follow cluster levels? Plan: no, it always
  asks; `execUnknown: deny` refuses it.
- Q3: keep, `exec` curl unasked under an allow rule: login-then-use can run with no prompt at all.
  Acceptable?
