# P814 Part 1: dedupe Go outside flows

Row: entries of `scripts/dedup/testdata/confirmed.json` with `area` `go other`: 6 P812, 5 P807,
1 both (12). Ledger estimate net 190 lines, risk up to med. Sources: `plans/P812-ledger.md`,
`plans/P807-ledger.md`, refute text in `scripts/dedup/testdata/sweep/verdicts/X*.jsonl` and
`scripts/dedup/testdata/verdicts/H0xx.refute.json`.

Roles: one Sonnet implementer, sequential, commit groups §3 in order. No planner step left. Plan
base: `ba1231bbf` (P813 result landed). Part 2 (`P814-part2.md`) may run as a parallel stream (§3).

## 0. Rules for the implementer

- Behaviour stays. A helper replaces duplicated code only where every caller keeps its error text,
  ordering, return shape (nil versus empty) and side effects. Where this plan names a caveat, read
  both bodies before editing and keep the caveat.
- Test code keeps every assertion. Only C-785c9cb6 touches a test file; its fatal message changes
  wording, nothing else.
- Contract goldens in `apps/kira-space/tests/contract/*.json` stay byte-identical. After commits 4
  and 5 run `git diff --exit-code apps/kira-space/tests/contract`; a diff is a regression. Never run
  `KIRA_CONTRACT=write`.
- Index rule (CLAUDE.md "Capability index"): every commit that adds, moves, renames or removes a
  symbol runs `bun run dup:map:refresh` and stages `scripts/dedup/testdata/index/` in the same
  commit. Label each new helper with `bun run dup:map:refresh --set '<file>#<name>' --label <l>
  --desc <text> --generic|--feature` (labels §5; every verb and object is in
  `scripts/dedup/vocabulary.json`). Finish each commit with `bun run dup:index --check` printing
  `index fresh`. Never edit index files by hand.
- Go 1.27.3: `slices`, `strings.Trim`, builtin `new(expr)` available.
- Fast checks per commit: `PATH=$HOME/go/bin:$PATH bun run lint:go`, `go vet` on touched packages,
  targeted `go test` (§4). No new unit tests.
- Commit messages Conventional Commits, scopes in §3. No `--no-verify`. No push.

## 1. Discovery record

CodeGraph (`codegraph_explore`, projectPath this worktree) opened every member and its callers:
postgres and mysqlfamily `runArrayQuery`/`streamArrayQuery` plus callers (`postgres/read.go
countRows`, `postgres/tablerefs.go ResolveTables`, `mysqlfamily/read.go countRows`), sqlite
`runArrayQuery` (already the collector shape, precedent), `adapters.RunWithAbortRace`;
gitreview `Store.{WorkingRecords,WorkingRecord,Removed,Records,Record,Comments,OpenComments,Delete,
DismissRemoved,SetRemovalChecked}`, `sessionID` (store.go:108), `rangesForSession` (store.go:122,
sole caller `Records`), `Store.conn`; adeflow `StepLibrary.Save` (steps.go:214), `Reader.Save`
(writer.go:83), `ParseWith` (parse.go:44), `yamlErrLineOf`, `invalidf`; dbmcp `execRun.cli`
(exec_cli.go:59), `execRun.kubectl` (exec_tools.go:391), `execRun.git` (exec_git.go:93),
`decide`, `ask`, `request`, `dockerContext`, `cardServer`, `execPath`, `execEnabled`,
`execReviewSetting`, `spawn`, `argvText` (exec_tools.go:662), `commandView` (exec_approval.go:50);
execcmd `finishView` (view.go:590), `ShellQuote` (view.go:69); dbmcpflow `cancelOp`
(ops_test.go:54), `callTool` (scripts_test.go:56); connfiles `trimDash` (loader.go:468), `Slug`,
`freeStemLocked`, `Secrets.Reveal` (secrets.go:145); enginecache `PageCacheKey` (pages.go:59),
`trimmed` (:89), `isSpace` (:100); storage/repos `nilIfEmpty` (adehandover.go:460),
`nullableString` (adesessions.go:427), `boolToInt` (connections.go:221), `boolInt`
(aderepoconfig.go:249); `adapters.LeafChildren` (tree.go:24), clickhouse `Children` (adapter.go:156,
`relationKinds` :19), mongo `Children` (adapter.go:179).

`bun run dup:find` per planned helper:

| Planned helper | Hits |
| --- | --- |
| `execcmd.ShellJoin` | `argvText` (stays, §6), `ShellQuote` (wrapped), loginshell `Quote`, dbmcpflow `sq` (test oracle, stays) |
| `execRun.decideOrDeny` / `runGated` | `execDenyText` (called), flows `TestExecCLI`/`TestExecReviewCLI` (cover it); no equivalent |
| `Store.session` | `sessionID` (wrapped); no other review-session lookup |
| `rewriteDoc` | apifiles `parseDoc`, agentport `bytes` (other packages, different contract) |
| runArrayQuery collector | sqlite `runArrayQuery` (same shape already), no shared generic across drivers (row types differ) |
| `LeafChildren`, `nullableString`, `boolInt`, `strings.Trim` | existing; the entries adopt them |

## 2. Entries

### G1 adapters

**S-32eb2e5c** (net 70, med; X008 upheld). `postgres/query.go:41-75` and
`mysqlfamily/query.go:32-84`: `runArrayQuery` duplicates `streamArrayQuery` (postgres :78-114,
mysql :88-142) except append versus `onRow`. Rewrite each `runArrayQuery` body as a collector:

```go
var out [][]*string
if err := streamArrayQuery(ctx, conn, sql, params, op, track, opts, func(row []*string) error {
	out = append(out, row)
	return nil
}); err != nil {
	return nil, err
}
return out, nil
```

Caveats: return `nil` on error, never `out`. `RunWithAbortRace` runs the query in a goroutine under
`context.WithoutCancel` and returns on `ctx.Done` while that goroutine may still append; a partial
slice must never escape. Confirm `streamArrayQuery` copies each cell (`cellText`) before `onRow`,
so retained rows never alias scan scratch; it does in both drivers today. mysql: move the scratch
comment ("raw/dest are scan scratch reused per row; cellText copies each non-nil cell") onto
`streamArrayQuery` and drop its "identical comment" back-reference to `runArrayQuery`. Signatures
stay; callers unchanged. Plan ~65 lines saved.

**S-b02568c7** (net 5, low; X008 upheld). clickhouse `Children` :188-191 becomes `return
adapters.LeafChildren(objectSegment.Kind, relationKinds)`. mongo `Children` :212-215: add
`var leafObjectKinds = map[string]bool{"collection": true}` beside the adapter and call
`adapters.LeafChildren(seg.Kind, leafObjectKinds)`. Verify the not-found message `LeafChildren`
builds is byte-identical to each removed inline one before deleting (X008 says it is).

### G2 gitreview

**S-acc16d36** (net 26, low; X009 upheld). Add in `store.go`:

```go
// session opens the DB and finds repoID/branch's session row; ok false when none.
func (s *Store) session(ctx context.Context, repoID, branch string) (db *sql.DB, id int64, ok bool, err error)
```

Body: `s.conn()` then `sessionID(ctx, db, repoID, branch)`, errors passed through unchanged.
Convert the preludes of `WorkingRecords` (working.go:43-50), `WorkingRecord` (:105-111, keeps its
`err != nil || !ok` merge), `Removed` (removed.go:167-174; must still return `[]Removed{}`, never
nil, when `!ok`), `Records` (store.go:174-181), `Record` (:225-232), `Comments`
(comments.go:98-105), `OpenComments` (:114-121). Also convert the same prelude in `Delete`
(store.go:374-382), `DismissRemoved` (removed.go:219) and `SetRemovalChecked` (:248) where the body
matches exactly; skip any whose `!ok` branch differs and say which in the commit body.

`rangesForSession` gains a table argument: `rangesForSession(ctx, db, table string, id int64)`.
Table names are package constants, never caller input; the query string interpolates only those.
Error text names the table. `Records` passes `review_range`; `WorkingRecords` replaces its inline
`review_working_range` loop (working.go:80-99) with the helper and the `Records` merge
(store.go:216-219): only paths present in `out` get ranges, as now. Keep the existing error prefix
wording per table so a log grep still finds it.

### G3 adeflow

**S-aadd1fc7** (net 12, low; X009 upheld). Add to `writer.go`:

```go
// rewriteDoc rewrites p from its YAML node tree under the caller's lock; baseHash guards edits.
func rewriteDoc(p, file, baseHash string, encode func(doc *yaml.Node) ([]byte, error)) error
```

It replaces the shared middle of `StepLibrary.Save` (steps.go:224-243) and `Reader.Save`
(writer.go:93-112). Keep the exact order: read file; baseHash check before the read-error switch
(returns `ErrConflict`); unmarshal with `invalidf("fix the YAML error on line %d first", ...)`;
non-NotExist read error returned; encode; `os.WriteFile(p, out, 0o644)`. Locks stay in the
callers. `Reader.Save` writes `filepath.Join(r.Dir, file)`, equal to `p`. Callers then return
`l.entry(file)` / `r.entry(file, p)` as now.

**S-f1dff833** (net 4, low; X007 upheld). `parse.go ParseWith` :47-51 becomes `return
adewire.Workflow{}, &adewire.WorkflowError{Line: yamlErrLineOf(err), Message: syntaxMessage}`.
`strconv` import stays (used at :431).

### G4 dbmcp exec gate

**C-4f60fc1b** (P807 H018 upheld net 18, med; sweep S-93b32ee7: X004 upheld `decideOrDeny`, X001
weakened the `registered()` variant to net 16). Security gate: no reorder.

1. `func (r execRun) decideOrDeny(res execcmd.Result) (Decision, string)` with `Decision` the type
   `r.decide` returns. Second result is the error text: `err.Error()` on decide error,
   `execDenyText(res, r.plan.Effect, d)` on Deny, `""` to go on. Replaces six blocks: git
   exec_git.go:107-113 and :123-129, cli exec_cli.go:66-72 and :101-107, kubectl
   exec_tools.go:394-400 and :423-429. Each site: `d, msg := r.decideOrDeny(res); if msg != "" {
   return errResult(msg) }`. The post-wait sites discard `d`.
2. `gatedCLI` spec plus `func (r execRun) runGated(g gatedCLI) (*mcp.CallToolResult, any, error)`
   for `cli` and `kubectl` only (git keeps its own body: different card, no LookPath, op note).
   Fields:
   - `binary string` (LookPath name: `e.Binary` / `"kubectl"`),
   - `path func() string`, called once after the first decide, as now (kubectl's
     `s.cfg.Exec.Env()` runs only after decide; `Env` may be nil, which `execPath` checks),
   - `env func(path string) []string`, called at spawn (cli `e.Env(path)`; kubectl
     `execcmd.MinimalEnv(env.Path, env.Kubeconfig)` from the `Env()` value its `path` closure
     captured),
   - `missing string` (cli: the generic `E_%s_MISSING: %s was not found on the PATH Kira uses. ` +
     `execNothingRan`; kubectl: its verbatim Kubernetes message),
   - `name, kind, server string` for the card (cli: `RuleTarget()` or `e.Label`, `e.Binary`,
     `cardServer(res, dockerHost)`; kubectl: `res.Context`, `"kubernetes"`, `""`),
   - `reviewKey string` (`e.Binary` / `"kubectl"`),
   - `recheck func() string`, run after `execEnabled`, before the second decide; nil for kubectl;
     cli returns the `dockerContext` message.
   Order inside `runGated`: decide-or-deny, path, LookPath, ask (when policy asks or confirm set),
   execEnabled, recheck, decide-or-deny, spawn. `cli` keeps its pre-decide `dockerContext` call (it
   yields `dockerHost` and may refuse before decide) and then calls `runGated`. Both cards keep
   `Select` and `Keeps`; `Server` set only when non-empty (kubectl sends none now).
   `Statement: argvText(res.Argv)` stays (§6).

### G5 execcmd card raw line

**C-cbdd9992** (P807 H019 weakened, net 12 med; kept half net ~0). Add to `execcmd/view.go`:

```go
// ShellJoin renders argv as one POSIX shell line, quoting each word with ShellQuote.
func ShellJoin(argv []string) string
```

Replace the two identical loops: `finishView` :590-597 (`Raw: ShellJoin(masked)`) and
`dbmcp/exec_approval.go commandView` fallback :57-61 (`return execcmd.ShellJoin(res.Argv), nil`).
Test helpers `textOf`/`rawLines` in `dbmcpflow/exec_view_test.go` stay as an independent oracle;
no dbmcpflow file changes. The `argvText` half is refused (§6).

### G6 dbmcpflow

**C-785c9cb6** (net 4, low; H022 upheld). `ops_test.go cancelOp` :54-61 becomes:

```go
func cancelOp(t *testing.T, sess *mcp.ClientSession, id string) *mcp.CallToolResult {
	t.Helper()
	return callTool(t, sess, "operations", map[string]any{"cancel": id})
}
```

Only loss: the op id in the transport fatal message (callTool names the tool). Every caller
(ops_test 117, 129, 155, 204, 211; scripts, engine_modes, mode, throttle tests) unchanged.
`browseCall`/`browseTable` stay (different result handling).

### G7 stdlib and dead helpers

**C-739c8de6** (net 21, low; H027 upheld). connfiles: `trimDash` (loader.go:468-476) becomes
`strings.Trim(s, "-")` at `Slug` (:458, :460) and `freeStemLocked` (:528); delete `trimDash`.
enginecache: add `const asciiSpace = " \t\n\r\v\f"`; `PageCacheKey` :66-67 uses
`strings.Trim(*req.Filter, asciiSpace)`; delete `trimmed` (:89-98) and `isSpace` (:100-102). Never
`strings.TrimSpace`: it trims Unicode space and would change cache keys. `toLower` stays.

**C-11fa8ca8** (net 4, low; H026 upheld). Delete `connfiles.Secrets.Reveal` (secrets.go:144-147);
no callers. `context` import stays (`Snapshot`).

**S-4b396593** (net 7, low). Delete `storage/repos/adehandover.go nilIfEmpty` (:460); its callers
(adehandover.go:453, detailscache.go:64) call `nullableString`.

**S-a5689f46** (net 7, low). Delete `storage/repos/connections.go boolToInt` (:221); its 3 callers
(incl. saved_queries.go:249) call `boolInt`.

Before each delete: `go build ./apps/kira-space/... ./internal/...` and `go vet` on the package.

## 3. Order and commits

Sequential, one implementer. One commit per bullet, each with index refresh.

1. `refactor(adapters): array query collects via stream, LeafChildren`: S-32eb2e5c, S-b02568c7.
2. `refactor(gitreview): Store.session and table-aware rangesForSession`: S-acc16d36.
3. `refactor(adeflow): rewriteDoc and syntax error return`: S-aadd1fc7, S-f1dff833.
4. `refactor(dbmcp): decideOrDeny and runGated exec gate`: C-4f60fc1b.
5. `refactor(execcmd): ShellJoin for card raw line`: C-cbdd9992 (kept half).
6. `test(flows): cancelOp via callTool`: C-785c9cb6.
7. `refactor: stdlib trims, drop duplicate repo helpers`: C-739c8de6, C-11fa8ca8, S-4b396593,
   S-a5689f46.

Counts: 12 entries, 12 implemented; 1 partial refusal (C-cbdd9992 `argvText` half).

Streams inside Part 1: not used. Small commits; every one rewrites `scripts/dedup/testdata/index/`.

Part 1 versus Part 2: independent. Part 1 owns only Go under `apps/kira-space/internal/**`; Part 2
owns only TS/Vue under `apps/kira-space/frontend/**`, `apps/kira-space/tests/{ui,visual,unit}/**`,
`packages/**`. No ordering dependency. The one shared path is `scripts/dedup/testdata/index/`
(generated). Run as Stream A (Part 1) and Stream B (Part 2), each in its own worktree off the same
base. Landing: rebase one onto the other; on an index conflict take either side, rerun
`bun run dup:map:refresh` (labels survive: they live in the TSV rows the refresh keeps), confirm
`bun run dup:index --check` prints `index fresh`, amend the conflicting commit. Any conflict outside
`scripts/dedup/testdata/index/` means the boundary was wrong: stop.

## 4. Tests

From repo root, `CGO_ENABLED=1`. Docker up for container suites
(`setsid nohup dockerd > /tmp/dockerd.log 2>&1 < /dev/null &`).

- Commit 1: `go test ./apps/kira-space/internal/adapters/postgres/...
  ./apps/kira-space/internal/adapters/mysqlfamily/... ./apps/kira-space/internal/adapters/clickhouse/...
  ./apps/kira-space/internal/adapters/mongo/...` (conformance, Docker), plus complete suite for
  those adapters: `bun run test:flows:complete` scoped by `-run 'Postgres|Mysql|Maria|Clickhouse|Mongo'`
  where the script accepts it, else whole. `-race` once on postgres and mysqlfamily (abort race).
- Commit 2: `go test ./apps/kira-space/internal/gitreview/... ./apps/kira-space/internal/gitsession/...
  ./apps/kira-space/internal/flows/reviewflow/...`.
- Commit 3: `go test -count=3 ./apps/kira-space/internal/adeflow/... ./apps/kira-space/internal/flows/adeflow/...`.
- Commits 4, 5: `go test ./apps/kira-space/internal/dbmcp/... ./apps/kira-space/internal/execcmd/...`,
  `go test -p 1 ./apps/kira-space/internal/flows/dbmcpflow/... -run 'Exec|Git|Kube|Approval'`,
  `git diff --exit-code apps/kira-space/tests/contract`.
- Commit 6: `go test -p 1 ./apps/kira-space/internal/flows/dbmcpflow/... -run 'Cancel|Op|Script|Mode|Throttle'`.
- Commit 7: `go build ./...`, `go vet ./apps/kira-space/internal/connfiles/...
  ./apps/kira-space/internal/enginecache/... ./apps/kira-space/internal/storage/...`, `go test` on
  the same three.

Phase end, once: `bun run test:go` (or `test:go:containers` plus `test:go:rest`), `bun run
test:flows`, `bun run lint:go`, `bun run dup:index --check`, `git diff --exit-code
apps/kira-space/tests/contract`. Real `claude` tests: not touched (no `internal/harness/claude`
change).

## 5. Index labels

New symbols: `Store.session` `--feature` load.record.review-session ("Opens the review DB and finds
a repo branch session row id; false when none"); `rewriteDoc` `--feature` save.yaml.workflow-doc
("Rewrites a workflow YAML file from its node tree after a base-hash conflict check");
`decideOrDeny` `--feature` guard.command-line.exec-rule-decision ("Decides an exec stage by rules,
returning the deny or error text to refuse with"); `runGated` `--feature`
guard.command-line.gated-cli ("Runs a rule-gated CLI exec: decide, lookup, ask, recheck, spawn");
`gatedCLI` struct as the refresh classifies it; `ShellJoin` `--generic`
quote.shell-arg.argv-join ("Joins argv into one POSIX shell line, single-quoting words that need
it"); `leafObjectKinds` and `asciiSpace` are vars/consts, label only if the refresh lists them.
Changed signatures (`rangesForSession`, `runArrayQuery`) keep their rows; refresh rehashes them.
Descriptions one line, at most 120 chars.

## 6. Refused and left out

- **C-cbdd9992 `argvText` half refused.** `argvText` (exec_tools.go:662) uses `strconv.Quote`,
  which keeps op notes and approval statements on one line and shows `""` for an empty word.
  `ShellQuote` keeps raw newlines and renders `''`. Switching changes text users and goldens see:
  behaviour loss. `argvText` stays for `Statement` and op notes.
- C-4f60fc1b: git keeps its own body (different card, no LookPath, `GitOutcome` op note); only its
  two decide blocks move to `decideOrDeny`. The `registered()` variant (X001 weakened) not taken.
- C-785c9cb6: `browseCall`/`browseTable` stay.
- C-739c8de6: `toLower` stays (ASCII-only by design); no `TrimSpace`.
- S-acc16d36: any of `Delete`/`DismissRemoved`/`SetRemovalChecked` whose `!ok` path differs stays
  inline.
- No new unit tests; no contract golden rewrite.
