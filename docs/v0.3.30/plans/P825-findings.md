# P825 findings: feature-level duplicate analysis

Source: `P825.md` plan, `P825-run.md` run log (every unit output and audit line). Analysis only, no product change.
`a/` means `apps/kira-space/`.

## Header

- Base commit: `41961b1618676320bcca4a1e81f26f5237a4fcf9` (`41961b161`), branch `chapter/v0.3.30`.
- Exclusions applied: all 30 rows of `docs/architecture/primitives.md`; fixed pilot families D001, D002, D004, D005, D009, D013, D016; not-dup pilot families D003, D006, D007, D008, D010, D011, D012, D014, D015 (return only with a new member module); P813/P814 function-level clusters by member span. Pool after exclusions: 43 families (go 17, ts 26).
- Arms: X-go, X-ts (inventory plus cross-compare), map arm S1/S2, S5 cross-package clones, planner seeds. Map arm S3/S4 not rebuilt (stale).

Units, fresh tokens (input plus cache creation plus output, from the audit lines):

| Unit | Fresh | Kind |
|---|---|---|
| I1 | 208,437 | inventory |
| I2 | 127,355 | inventory |
| I3 | 174,610 | inventory |
| I4 | 136,534 | inventory |
| I5 | 143,046 | inventory |
| I6 | 172,643 | inventory |
| I7 | 248,763 | inventory |
| X-go | 165,710 | cross |
| X-ts | 213,041 | cross |
| J-F007 | 140,069 | judge |
| J-F030 | 56,510 | judge |
| J-F032 | 59,146 | judge |
| J-F017 | 69,283 | judge |
| J-F031 | 68,487 | judge |
| J-F024 | 67,094 | judge |
| J-F038 | 68,578 | judge |
| J-F028 | 64,463 | judge |
| J-F029 | 54,479 | judge |
| J-F001 | 82,659 | judge |
| J-F023 | 64,705 | judge |
| J-F004 | 67,316 | judge |
| T-ui | 200,121 | test |
| T-unit | 69,242 | test |

Totals against caps:

| Kind | Spent | Cap | Note |
|---|---|---|---|
| inventory | 1,211,388 | 1,300,000 | within |
| cross | 378,751 | 300,000 | over by 78,751 |
| judge | 862,789 | 1,000,000 | 12 judges |
| test | 269,363 | 400,000 | within |
| total | 2,722,291 | 3,000,000 | within, 277,709 left |

Deviations:

- Cross-compare spent 378,751 against the 300,000 kind cap: X-ts was started without a pre-check. Total cap stayed safe.
- T-ui ended at 200,121 fresh, 121 over its 200,000 hard stop. Not rerun.
- Judge order deviated from rank order: seeds and X families first (F007, F030, F032, F017, F031, F024, F038, F028, F029, F023), then map-arm F001 and F004, because the top map-arm co-use sets (F002, F003, F009, F011, F015 adapters; F005 editors) are interface-parallel or import co-use only. Only 12 of 43 pool families were judged. The rest is the unjudged tail below.
- I2 made 4 `codegraph_explore` calls for 51 modules, against the prompt's one per 10.
- T-ui left `files` empty on 11 keep clusters (T06, T07, T08, T12, T17, T18, T19, T20, T22, T23, T24); filled below from `p825/test-clones.json`.
- Audit forbidden-read flags on judge, T-ui and T-unit units matched the agent's own rendered prompt or output path under `p825/`, not real leaks (no `plans/`, `docs/v0.3.30/`, verdict or other-dossier read). T-ui's `/verdicts/` flag is the same kind (its own prompt text).
- The run brief said 13 judges; the run log holds 12 judge sections (list above).

Arm yield (families judged `partial` or `feature-dup`, kept by judges):

| Arm | Judged | Kept | Kept ids |
|---|---|---|---|
| seed (incl. x,seed overlaps) | 5 (F007 F017 F031 F024 F023) | F007, F017, F031, F024 | 4 |
| X only (inventory plus cross) | 5 (F030 F032 F038 F028 F029) | F032, F028 | 2 |
| map | 2 (F001, F004) | F004 | 1 |
| clone (S5) | 0 | none | 0 |

Judged 12: partial 7 (F007 F032 F017 F031 F024 F028 F004), not-dup 5 (F030 F038 F029 F001 F023), feature-dup 0.

## Table A: feature families

Score = net / w(risk); w low 1, med 1.5, high 3. Judged families only, ranked by score, `bugRisk` above equal scores. All judged `escape` false except F024.

| Rank | Id | Name | Lang | Verdict | Net | Risk | Score | Escape |
|---|---|---|---|---|---|---|---|---|
| 1 | F017 | config-editor-panes | ts | partial | 60 | low | 60.0 | no |
| 2 | F007 | config-file-view-save | go | partial | 60 | med | 40.0 | no |
| 3 | F031 | settings-draft-diff-patch | ts | partial | 25 | low | 25.0 | no |
| 4 | F032 | secret-mask-forms | go | partial | 25 | med | 16.7 | no |
| 5 | F004 | co-use members slickgrid (console, grid) | ts | partial | 20 | med | 13.3 | no |
| 6 | F001 | co-use configfs yaml (ade, adeflow, +7) | go | not-dup | 0 | low | 0 | no |
| 7 | F023 | config-file-queries | ts | not-dup | 0 | low | 0 | no |
| 8 | F029 | hash-guarded-draft-save | ts | not-dup | 0 | low | 0 | no |
| 9 | F030 | journaled-multi-file-write | go | not-dup | 0 | low | 0 | no |
| 10 | F038 | blocking-approval-broker | go | not-dup | 0 | low | 0 | no |
| 11 | F028 | conflict-overwrite-resend | ts | partial | -5 | low | -5 | no |
| 12 | F024 | process-run-remaining | go | partial | -15 | low | -15 | yes (process-run) |

Pool arms: F001 map; F004 map; F007 seed; F017 seed; F023 x,seed; F024 seed; F028 x; F029 x; F030 x; F031 seed; F032 x; F038 x.

### F017 config-editor-panes (ts, partial, net 60, low)

- Members: `a/frontend/src/ade/v2/agents/useAgentFileEditor.ts:18` (51, owns, calls seam); `a/frontend/src/ade/v2/context/AdeContextPane.vue:36` (69, owns); `a/frontend/src/ade/v2/settings/AdeSettingsPane.vue:38` (66, owns); `a/frontend/src/ade/v2/workflows/AdeYamlPane.vue:40` (10, calls); `a/frontend/src/repo/RepoFilePane.vue:41` (16, calls); `packages/workbench/src/config/useConfigFormDraft.ts:34` (143, owns).
- Draft lifecycle already unified (`useGuardedDraft`, `useConfigFormDraft`, `useAgentFileEditor`, `SaveConflictAlert`, `ConfigFileProblem`, `SaveBar`). Remaining copy: `AdeContextPane` and `AdeSettingsPane` templates (lines 36-101 vs 38-101), identical apart from testids, language, i18n keys, `keepsOnResume` note and the settings grid.
- Primitive: new `a/frontend/src/ade/v2/agents/AdeAgentFilePane.vue` next to `useAgentFileEditor`. Props `query`, `save`, `testidPrefix`, `language`, `ariaLabel`, `noneHint`, `appliesHint`, `overSizeError`; default slot for extra notes. Owns the `useAgentFileEditor` call, the `form.save` shortcut and the shared template. Settings wraps it in its grid beside `AdeSettingsSecrets` and `AdeSettingsResult`.
- Migrate: `AdeContextPane.vue:13`, `AdeSettingsPane.vue:15`. Net: about 164 pane lines out, about 92 plus 12 wrapper in.
- bugRisk: `AdeSettingsPane` header comment still says Markdown while it edits YAML and it reuses context i18n keys (`space.ade.context.lastGood.hint`, `space.ade.context.size.status`). Both pass `:can-save="dirty"`, so an over-`maxBytes` draft still saves; a fix must be made twice or the panes drift.
- Arms: seed.

### F007 config-file-view-save (go, partial, net 60, med)

- Members: `internal/configfs/folder.go:97` (55, owns, seam); `internal/scripts/loader.go:266` (44); `internal/agentcfg/store.go:139` (48); `a/internal/repocfg/service.go:149` (36); `a/internal/connfiles/loader.go:387` (29); `a/internal/apifiles/form.go:49` (27). All owns. `internal/agentctx/store.go:78` is a sixth copy outside the family.
- Five modules rebuild the same view from `configfs.Folder`: Get entry, map `Problem` to a local `{Line,Message}` type (5 copies: repocfg `ViewProblem`, agentcfg `ViewProblem`, scripts `FileViewProblem`, apifiles and connfiles `ProblemView`/`problemView`), `LastGood = Problem != nil && Value != nil`, then `Folder.Read` with or without a UTF-8 and `Editable` guard.
- Primitive (owner `internal/configfs`, extend): `configfs.ViewProblem{Line,Message}` plus `ProblemView(*Problem) *ViewProblem`; `configfs.FileView{File,Path,Text,Hash,Problem,LastGood,Editable}` embeddable in each module's JSON view; `Folder[T].View(file) (FileView, bool)` doing Get, LastGood, Read with `utf8.Valid`, `Editable=false` on read error or bad UTF-8; a Folder option (or `SaveExpect`) so `baseHash ""` means file must be absent, replacing agentcfg's hand-rolled `TextHash` conflict check. Module locks, reloads, problem signatures, ids, secrets and repocfg's starter template stay.
- Migrate (15 sites): `scripts/loader.go:266,284`; `agentcfg/store.go:66,139,172`; `repocfg/service.go:51,99,163`; `connfiles/loader.go:197,354,388`; `apifiles/store.go:305,381`; `apifiles/form.go:12,49`.
- Net: about 125 lines out, about 45 in, discounted because repocfg `Path` means repo path and cannot embed cleanly. Risk med: five bound JSON shapes and frontend types move; apifiles gains an editable flag.
- bugRisk: `apifiles.detailLocked` (`form.go:49-75`) and `connfiles.detail` (`loader.go:387-415`) return `string(src)` with no `utf8.Valid` check (connfiles hardcodes `Editable` true, apifiles has none), while scripts, agentcfg, repocfg, agentctx mark non-UTF-8 non-editable; a non-UTF-8 api or connection file loads into the YAML editor and a save writes U+FFFD-replaced bytes. `agentcfg.Save` (`store.go:172-186`, same in agentctx) re-implements `Folder.Save`'s baseHash check outside the folder lock.
- Arms: seed. Main session spot-check confirmed (see Verification).

### F031 settings-draft-diff-patch (ts, partial, net 25, low, bugRisk named)

- Members: `packages/workbench/src/components/SettingsShell.vue:46` (22, owns); `packages/git-ui/src/components/dialogs/RepoSettingsDialog.vue:139` (58, owns).
- Primitive (owner `packages/workbench/src/behaviour`, new `draftDiff.ts`): `valuesEqual(a,b)` (array element-wise, object by JSON, primitive `===`) and `diffPatch<S>(base,current): Partial<S>|undefined` walking `Object.keys(base)`. `SettingsShell` keeps its section loop and calls `diffPatch` per section; `RepoSettingsDialog` calls it once for `isDirty` and `save`.
- Migrate: `SettingsShell.vue:46,57`; `RepoSettingsDialog.vue:139,164`. Net: about 58 out, about 33 in.
- bugRisk: `RepoSettingsDialog.isDirty` (139-145) walks every draft key, but `save` (164-194) hand-lists eight leaves. A new leaf (its header comment says it needs a "patch-diff line") marks the dialog dirty yet Save closes without writing it, silently dropping the edit. Array compare differs too: `join('\n')` vs element-wise.
- Arms: seed.

### F032 secret-mask-forms (go, partial, net 25, med, bugRisk named)

- Members: `a/internal/apivars/mask.go:21` (27, owns); `a/internal/keptvars/forms.go:72` (48, owns, seam); `internal/secrets/mask.go:17` (32, owns).
- Primitive (owner `a/internal/keptvars`, extend): keep `Spellings(text)` (raw, JSON-escaped, query, path, base64 from 8 bytes) as the one echo-spelling generator; add `SortPairs(lists ...[]string) []string` (longest-old-first stable merge, the body of `agentapi.mergedReplacer`). `apivars.ReplacerPairs` loops `keptvars.Spellings(u.Rendered)` plus `SortPairs`; `SecretPairs` and `agentapi.mergedReplacer` call `SortPairs`. `secrets.NewMasker` stays (bullet mask over plaintext, lower layer, `keptvars` is stdlib-only).
- Migrate: `apivars/mask.go:21`; `agentapi/send.go:216,229`; `keptvars/forms.go:102`. Net 25. Risk med: bridge masking widens to JSON and base64 forms, so persisted history text and bridge mask tests change.
- bugRisk: `apivars.ReplacerPairs` emits only raw, QueryEscape, PathEscape. Bridge HTTP (`http.go:79,154,182`) and gRPC (`grpc.go:423,442`) masking miss JSON-escaped and base64 echoes of a substituted secret that `agentapi` masks for the same `UsedSecret` (`send.go:214` `secretSpellings` exists only to patch the gap). A server echo in those forms lands unmasked in `response_history` and `op_log`. `apivars` also sorts per secret, not per emitted pattern.
- Arms: x (X-go).

### F004 slickgrid hosts (ts, partial, net 20, med, bugRisk named)

- Members: `a/frontend/src/studio/views/console/ConsoleSlickGrid.vue:565` (134, owns); `a/frontend/src/studio/views/grid/SlickGridHost.vue:1490` (176, owns); `a/frontend/src/studio/views/shared/slick/gridHostShared.ts:1` (123, owns, seam). The git-ui members in the pool set (components, graph, lib) and `grid/slick` are not duplicates (judge).
- Primitive (owner `studio/views/shared/slick/gridHostShared.ts`, extend): `baseKiraGridOptions(rowHeight, dataSource, overrides)` (the about 15 identical options) and `teardownKiraGrid({grid, eventHandler, selectionModel, resizeObserver})` (shared hand-ordered disconnect, `unsubscribeAll`, `selectionModel.destroy`, `grid.destroy(true)`).
- Migrate: `ConsoleSlickGrid.vue:582,682`; `SlickGridHost.vue:1520,1638`. Net 20, risk med.
- bugRisk: copies already drift. `SlickGridHost` seeds `scrollVelocityTracker` after restoring `scrollTop` (comment: earlier breaks the first gesture); `ConsoleSlickGrid` seeds at mount (about line 631) then restores scroll in `restoreViewState`, feeding a spurious jump. Option sets diverge silently (console omits `forceSyncScrolling`, uses `explicitInitialization false`).
- Arms: map.

### F024 process-run-remaining (go, partial, net -15, low, escape, bugRisk named)

- Members: `a/internal/githost/github/runner.go:97` (39, owns); `internal/procgroup/session.go:38` (65, owns, seam); `internal/toolexec/exec.go:181` (45, owns); `a/internal/gitclient/runner.go:207` (24, owns).
- `github.execRunner.Run` re-implements `procgroup.RunSession` using only low-level `GracefulCancel`/`Kill` helpers, skipping the "Supervised process run" row's `RunSession`. `toolexec.spawn` stays (no timeout, `onStart`/tail/overflow contract, 7+ callers). `gitclient` Start stays (streaming Process with stdin pipes, Close, OnStderr tee, Setsid).
- Primitive: existing `procgroup.RunSession(ctx, argv, Opts{Env,Stdout,Stderr,Timeout,Grace,Kill})` returning `Exit{Code,TimedOut,Cancelled,Incomplete}`, no API change. github passes its `boundedWriters`, maps `TimedOut`/`Cancelled` to `context.DeadlineExceeded`/`ctx.Err()` and `Code` to `Result.ExitCode`. `Run` shrinks 39 to about 24; `Setpgid` becomes `Setsid`.
- Migrate: `githost/github/runner.go:97`. Net -15 (the judge counts added mapping against removed body), low risk.
- bugRisk: github `Run` arms `GracefulCancel` then `stopEscalate` after `cmd.Run` with no follow-up group SIGKILL on timeout or cancel (unlike `session.go:69-73` and `exec.go:210-212`); a SIGTERM-ignoring `gh` child outlives the 10 s API timeout. It also turns `exec.ErrWaitDelay` into a hard error where `RunSession` reports `Incomplete` with the exit code.
- Arms: seed.

### Judged not-dup or below the bar

- F001 not-dup: co-use of `configfs` yaml-edit seam; remaining node code per-domain. One parallel walk (`proof.InlineToJSON` vs `configfs` `walker.value`) differs in output and error model. Note only: the same refusal rules (anchor, alias, merge, non-string key) live twice.
- F023 not-dup: load, draft, save already unified in `packages/workbench/src/config`; per-member 3-hook TanStack binding only (factory would fit 2 members, net about 14).
- F029 not-dup: `useFileEdit` declined by design (`docs/architecture/ui-conventions.md:295`: Monaco buffer, three-state conflict).
- F030 not-dup: roll-forward intent journal (adeflow) and undo journal (configsync) run opposite protocols; about 10 shared lines each.
- F038 not-dup: `notify.PendingQueue` already shared; each broker's remaining logic is owner-specific.
- F028 partial, net -5, no named bugRisk: `guardedSavedWrite` loop copied in `immediateMutation.ts:36` and `grid/pendingChanges.ts:580`; optional `when`/`confirm` collapses both. Below the bar.

## Table B: test clusters

`ts.test` pass: jscpd baseline union 19,662 lines, 869 files, 1,261 pairs, 601 clusters; top 30 judged (24 ui T01-T24, 6 unit U01-U06). Ranked by net. Helper paths under `a/tests/ui/studio/support/` unless noted. U04 had no `verdict` field in the output (audit flagged `verdict undefined`); its reason reads as extract and it is counted as extract here.

| Id | Files | Union lines | Helper path and API | Net | Risk |
|---|---|---|---|---|---|
| T04 | 12 specs (autocomplete, sql-schema, console-*, definition, cell-editor, tree, tab-filter-state, grid-copy-menu); 110 sites in 46 files | 540 | `connectionArgs.ts`: new `newConnectionControl(args, summary): ControlSnapshot[]` returning `[{connectionsList, []}, {connectionsCreate, args, summary}]` | 520 | low |
| T01 | 12 specs (slick-grid, perf, scroll-trace, row-coloring, budgets, control-sizing, mode-switch, document-*, immediate-write-connection-drop, font-roles) | 1,092 | `connectionArgs.ts`: existing `postgresCreateArgs`/`mongoCreateArgs`/`newConnectionArgs(name, kind)` replace ~24 stale 17-line literals | 380 | low |
| T09 | `interaction.spec.ts` (PORT 293-1010, 16 read snapshots; also covers T17, T20 lines) | 268 | file-local `ORDERS_COLUMNS`, `CUSTOMERS_COLUMNS`, `EMPLOYEES_COLUMNS`, `PRODUCTS_COLUMNS` plus `readSnap(payload, columns, rows, pageSize)` over `engineFixture.orderItemsPage` | 300 | low |
| T14 | 8 specs (slick-grid, perf, scroll-trace, row-coloring, budgets, resize-handle-color, view-head-band, tabs); 26 sites | 166 | `connect.ts`: existing `connectAndExpand(page, name, color)` | 200 | low |
| T05 | 8 specs (credential-reveal, secrets, connection-paste-credentials, datagrip-import, preconnect, dbmcp-review-connection, dbmcp-unreachable, color-rails) | 433 | `engineFixture.ts`: existing `connectionSummary(kind, port, database, username, id, name, color)`, spread and override | 190 | low |
| T10 | `data-view.spec.ts` (about 12 `LogicalPage` consts) | 219 | `postgresFixture.ts`: existing `BIG_ROWS_COLUMNS`, `bigRowsRows(count, startId)` | 170 | low |
| T15 | 12 specs (cell-editor, document-*, grid-*, mask-preview, stream-*, tab-switch-retention, console-script); 66 sites in 42 files | 165 | `connect.ts`: new `connectFirst(page)`; `connectAndExpand`, `connectRedis`, `connectMongo` call it | 160 | low |
| T03 | 8 specs (http-history, http-request, api-ui-consistency, http-raw, http-variables, http-dynamic-values, http-request-body, module-state); 22 literals | 656 | `apiMode.ts`: existing `httpResponse(overrides?, base?)` | 150 | low |
| T13 | 4 specs (`*-docker-automations`: copy-coverage, copy-wording, consistency, ui-leftovers) | 188 | `dockerFixture.ts`: existing `BRIDGE_PKG`, `OK_STATUS`, `setupDocker(relaunch, {handlers})`; new `customScript(overrides)` | 90 | med |
| T02 | mask-preview.spec.ts, http-curl.spec.ts | 691 | `postgresFixture.ts`: existing `connectAndExpandControl(connectionId)`, `engineFixture` `readSnapshot`; file-local `secretCurlControl(revealResponse)` | 85 | low |
| U04 | `packages/git-ui/src/state/{changeRequests,working,repoSettings,reviewFiles}.spec.ts` | 221 | `packages/git-ui/src/testing/fakeTransport.ts`: new `stateOnFake<S>(make, {repoId?, onRequest?}): {transport, state}` | 80 | low |
| T11 | 10 api specs (api-ui-consistency, grpc-request, api-cross-window-sync, api-secret-reveal-isolation, api-lifecycle, collections, api-request-conflict, api-tab-close, api-variables-matrix, http-variables); 11 literals | 209 | `apiMode.ts`: new `savedHttpRequest(overrides?)`; move `UNARY_SCHEMA` there | 80 | low |
| T16 | 7 console specs; 31 copies | 154 | `connect.ts`: new `openConsoleView(page, path): Promise<Locator>` | 55 | low |
| T21 | `a/tests/ui/copy-icon-button.spec.ts`, `settings-ops-merged.spec.ts` | 135 | `a/tests/ui/support/dbOps.ts`: existing `gitOp(record)` | 28 | low |

Extract total (T-ui 13 clusters): net 2,408. With U04: 2,488.

Kept (verdict keep, net 0):

- T06 (414, 23 files: `a/tests/ui/ade-*`, per-spec openers, one 18-line local copy in `automations-mcp.spec.ts` 235-256 vs 265-286).
- T07 (286, 31 files in `a/tests/ui/studio/`: import blocks).
- T08 (268, 6 files: api-ui-consistency, data-view-column-search, grpc-request, http-curl, module-state, sql-schema; counted under T04).
- T12 (207, 9 files: api-secret-reveal-isolation, api-ui-consistency, budgets, connection-files, data-view-column-search, data-view, +3; mixed).
- T17 (153, `interaction.spec.ts`; counted under T09).
- T18 (147, 11 files: ade-ids, ade-readable-names, ade-v2-details-autoupdate, ade-v2-plan, ade-v2-workflows, automations-mcp, +5).
- T19 (146, 9 files: ade-v2-details-autoupdate, -watch, -launch, -panel, docker-logs-copy, prompts-typing, +3).
- T20 (142, grid-stale-row, interaction, mutations specs).
- T22 (134, 13 files: connection-paste-credentials, console, control-sizing, document-new-save-double-submit, document-view-readonly, mode-switch, +7; counted under T14/T15).
- T23 (130, 11 files: ade-v2-automations, ade-v2-norepo, ade-v2-repo-required, ade-v2-review-open, ade-v2-stage-move, config-sync-repos, +5).
- T24 (130, 9 files: api-ui-consistency, approvals-confirm, approvals-exec-cli, approvals-exemption, dbmcp-review-connection, e2e-held-writes-exec, +3).
- U01, U02, U03, U05, U06: generated IPC fixtures (`a/tests/ipc/*/*.fixture.ts`, written by `internal/ipcfixture/*_test.go`, checked by `tests/unit/ipc-fixture-sync.spec.ts`); a shared TS table breaks the anti-drift guarantee. Change the generator, not the tests.

Overlap between clusters: T01 and T04 and T08 share the `connectionsCreate` literals (counted once, T01 for stale-arg literals, T04 for the prologue). T14 and T15 share `connect.ts` (T14 takes the 26 postgres copies, T15 the rest). Nets assume this split; do both of a pair in one group.

## Unjudged pool tail (31 families, no verdict)

Ranked by pool rank, beyond the judges' reach. Arms: map = S1/S2, clone = S5, x = inventory/cross, seed = planner seed. Map-arm co-use sets are mostly interface-parallel (adapters) or import co-use; one judge each would likely return not-dup, which is why the tail was left. Remaining judge cap: 137,211 fresh.

| Id | Name | Lang | Arms | Member modules |
|---|---|---|---|---|
| F002 | co-use adapters+page (clickhouse,kafka+7) | go | map | a/internal/adapters/{clickhouse,kafka,mongo,mysqlfamily,postgres,redis,s3,sqlite,sqs} |
| F003 | co-use adapters+page (kafka,mongo+6) | go | map | a/internal/adapters/{kafka,mongo,mysqlfamily,postgres,redis}, a/internal/grpcclient, a/internal/httpclient, internal/docker |
| F005 | co-use editor (files,editor+5) | ts | map | a/frontend/src/ade/v2/files, a/frontend/src/studio/editor, a/frontend/src/studio/views/httprequest, a/frontend/src/views/repo, packages/workbench/src/editor, packages/workbench/src/editor/monarch, packages/workbench/src/llmPrompts |
| F006 | co-use members (request,state+4) | ts | map | a/frontend/src/ade/v2/request, a/frontend/src/state, a/frontend/src/studio/approvals, a/frontend/src/views/repo, packages/shared, packages/shared/domain |
| F008 | co-use toolexec+loginshell (cliprobe,docker+4) | go | map | a/internal/cliprobe, internal/docker, internal/harness, internal/harness/claude, internal/harness/claude/mcpinstall, internal/harness/opencode (escape suspected: singleflight) |
| F009 | co-use adapters+page (clickhouse,mongo+2) | go | map,clone | a/internal/adapters/{clickhouse,mongo,mysqlfamily,postgres} |
| F010 | co-use shared+page (console,grid+2) | ts | map,clone | a/frontend/src/studio/views/{console,grid,grpcrequest,stream} |
| F011 | co-use adapters+page (clickhouse,mysqlfamily+2) | go | map | a/internal/adapters/{clickhouse,mysqlfamily,redis,sqlite} |
| F012 | co-use palette+sqlb (bridge,connfiles+2) | go | map | a/internal/bridge, a/internal/connfiles, a/internal/storage/repos, internal/scripts |
| F013 | co-use sqlb (bridge,repos+2) | go | map | a/internal/bridge, a/internal/storage/repos, internal/scriptruns, internal/secrets |
| F014 | co-use tokenauth (dbmcp,mcpauth+2) | go | map | a/internal/dbmcp, a/internal/mcpauth, a/internal/mobileweb, internal/agentmcp |
| F015 | co-use adapters+page (mongo,redis+2) | go | map | a/internal/adapters/{mongo,redis,s3,sqs} |
| F016 | co-use members (src,gitwire+2) | ts | map | packages/git-ipc/src, packages/git-ipc/src/generated/gitwire, packages/shared/protocol, packages/shared/protocol/wire |
| F018 | co-use shared+editor (console,grpcrequest+1) | ts | map,clone | a/frontend/src/studio/views/{console,grpcrequest,httprequest} |
| F019 | co-use slick (console,grid+1) | ts | map | a/frontend/src/studio/views/{console,grid}, packages/git-ui/src/components |
| F020 | co-use members (ui,screenshots+2) | ts | map | packages/docker-ui/src/testing/ui, packages/workbench/src/testing/{screenshots,ui,ui/scenarios} |
| F021 | co-use state+resizable (files,panel+1) | ts | map | a/frontend/src/ade/v2/{files,panel,review} |
| F022 | co-use agent+automations (sessions,workbench+1) | ts | map | a/frontend/src/ade/v2/sessions, a/frontend/src/workbench, packages/workbench/src/automations/form |
| F025 | co-use plan+state (panel,run+1) | ts | map | a/frontend/src/ade/v2/{panel,run,services} |
| F026 | clone git-ui/src/lib <> git-ui/src/state | ts | clone | packages/git-ui/src/lib, packages/git-ui/src/state |
| F027 | clone studio/views/console <> shared | ts | clone | a/frontend/src/studio/views/{console,shared} |
| F033 | clone git-core/src/model <> git-ipc/src | ts | clone | packages/git-core/src/model, packages/git-ipc/src |
| F034 | clone git-core/src/store <> git-ipc/src | ts | clone | packages/git-core/src/store, packages/git-ipc/src |
| F035 | secret-reveal-re-ask | ts | x | a/frontend/src/studio/api, a/frontend/src/studio/project/state, a/frontend/src/studio/kept (calls) |
| F036 | ade-task-card-model | ts | x | a/frontend/src/ade/v2/plan, a/frontend/mobile/state, a/frontend/mobile/screens (calls), a/frontend/src/ade/v2/later (calls) |
| F037 | clone studio/workbench/exec <> git-ui dialogs | ts | clone | a/frontend/src/studio/workbench/exec, packages/git-ui/src/components/dialogs |
| F039 | clone git-core/src/preflight <> git-ipc/src | ts | clone | packages/git-core/src/preflight, packages/git-ipc/src |
| F040 | reveal-gate-outcome | go | x | a/internal/apivars, a/internal/connections, a/internal/localauth (calls) |
| F041 | clone internal/agentcfg <> internal/agentctx | go | clone | internal/agentcfg, internal/agentctx |
| F042 | search-pattern-compile | ts | x | a/frontend/src/studio/editor, packages/git-core/src/search |
| F043 | clone workbench automations/run <> schedule | ts | clone | packages/workbench/src/automations/run, packages/workbench/src/automations/schedule |

Leads worth a judge first if the cap is reopened: F035 (reveal re-ask, X-ts says `connectionReveal.ts` re-implements `runReveal`), F040 (Go reveal-gate outcome vocabulary redeclared "rather than imported"), F036, F042 (compile search pattern, whole-word rules diverge, error handling differs), F041 (agentcfg and agentctx; F007 judge already names `agentctx/store.go:78` as a sixth view copy), F016 and F033/F034/F039 (git-core vs git-ipc clones, 832-line top S5 pair, likely generated-type mirrors). Cross-lang mirror notes from X units, no family: Go `gitpreflight/operation.go:8` vs `@kira/git-ipc` `InProgressKind`; Go `connections/service.go:61` vs `connectionReveal.ts:5`; Go `gitsearch/query.go:76` vs `packages/git-core/src/search/query.ts:51`; Go `internal/approvals` Kind constants and `mobileweb/approvals.go` vs `ade/v2/request/kinds.ts:7` and `mobile/approvals/kinds.ts:7`.

## Proposed fix groups

Rule (plan section 4): family qualifies at verdict `feature-dup` or `partial` and (net >= 40 or a named `bugRisk`) and risk not high unless net >= 150; test cluster qualifies at verdict `extract` and net >= 60. One group = one seam module or subsystem, about 600 changed lines at most, numbered P826 upward in findings order. The main session decides and adds the rows. Test impact is stated per group.

Qualification check: F007, F017, F031, F024 qualify as expected (F024 by its named bugRisk, net is -15; the fix is a bug fix, not a size win). F032 and F004 also qualify, both by a named bugRisk at net 25 and 20 (not in the expected list). F028 does not (net -5, bugRisk "none seen"). F001, F023, F029, F030, F038 are not-dup. T16 (55) and T21 (28) do not qualify (net under 60); T16 shares `connect.ts` with T14/T15 and can ride that group at no extra risk if the main session wants it.

| Group | Subsystem and seam | Families or clusters | Net | Risk |
|---|---|---|---|---|
| P826 | ade v2 agent file pane, `ade/v2/agents` | F017 | 60 | low |
| P827 | `internal/configfs` Folder.View | F007 | 60 | med |
| P828 | `packages/workbench/src/behaviour` draftDiff | F031 | 25 | low |
| P829 | `a/internal/keptvars` masking forms | F032 | 25 | med |
| P830 | `studio/views/shared/slick` grid host | F004 | 20 | med |
| P831 | `internal/procgroup` RunSession | F024 | -15 | low |
| P832 | tests `studio/support/connectionArgs.ts` + `engineFixture.ts` | T04, T01, T05 | 1,090 | low |
| P833 | tests `studio/support/connect.ts` | T14, T15 (T16 optional rider) | 360 | low |
| P834 | tests `studio/support/apiMode.ts` | T03, T11 | 230 | low |
| P835 | tests `studio/support/postgresFixture.ts` and `interaction.spec.ts` | T02, T09, T10 | 555 | low |
| P836 | tests `studio/support/dockerFixture.ts` | T13 | 90 | med |
| P837 | tests `packages/git-ui/src/testing/fakeTransport.ts` | U04 | 80 | low |

### P826: F017, `AdeAgentFilePane`

- Change: add `a/frontend/src/ade/v2/agents/AdeAgentFilePane.vue`; `AdeContextPane.vue` and `AdeSettingsPane.vue` become thin wrappers (settings keeps its grid and secrets/result panes); fix the stale Markdown header comment and the `context` i18n key reuse by giving settings its own keys.
- Decision for the plan: block save when over `maxBytes` (bugRisk), done once in the shared pane. Frontend rules: `<script setup lang="ts">`, Tailwind, shadcn-vue parts as the panes already use.
- Size: about 100 lines in, about 164 out, about 300 changed lines.
- Test impact: existing UI specs for context and settings panes keep their testids (`testidPrefix`); i18n catalog keys for settings added. A UI spec for the over-size save block (and its flow half if the size rule exists in Go: check `agentcfg` `maxBytes`).

### P827: F007, `configfs` Folder.View

- Change: add `configfs.FileView`, `ViewProblem`, `ProblemView`, `Folder[T].View(file)` and the absent-file `baseHash` option in `internal/configfs`; migrate scripts, agentcfg, repocfg, connfiles, apifiles (and `agentctx/store.go:78`, same shape, in scope by seam). Delete the five local problem types and `problemView` helpers. apifiles gains an `editable` flag, connfiles reads real `Editable`, agentcfg and agentctx drop the hand-rolled hash check (closing the non-UTF-8 bug and the check-outside-lock gap).
- Frontend: JSON shapes move; one shared TS type in `packages/workbench/src/config` (repoConfigTypes, `ScriptFileView`, api `FileDetail`) if the plan finds the field names unchanged; `ConfigFileProblem` consumers unchanged.
- Size: about 170 lines out, about 45 in on Go, plus TS type edits and tests; fits one phase (about 450 changed lines). Split off the frontend type unification as `Part 2` if the plan finds it over 600.
- Test impact: new flow test per module for a non-UTF-8 file (apifiles, connfiles load read-only, no overwrite on save) and for agentcfg new-file conflict; `configfs` conformance of `View`. UI half: api and connection file dialogs show non-editable state for a non-UTF-8 file (a UI spec per the e2e-split rule). Existing flow tests asserting the old JSON keys update with the field names.

### P828: F031, `draftDiff`

- Change: add `packages/workbench/src/behaviour/draftDiff.ts` (`valuesEqual`, `diffPatch`); `SettingsShell.vue` and `RepoSettingsDialog.vue` call it; `isDirty` and `save` derive from the same diff, so a new leaf cannot dirty the dialog and be dropped. Array compare becomes element-wise in both.
- Size: about 33 in, about 58 out, about 150 changed lines.
- Test impact: one unit test for `diffPatch` (nested objects and arrays, the only interacting-rules case in this group); UI spec for `RepoSettingsDialog` saving each leaf and the `source: 'repo'` leaf; existing `SettingsShell` specs unchanged. Flow half: none (client-only logic; patch shape is the existing IPC call).

### P829: F032, `keptvars` spelling and pair sort

- Change: add `keptvars.SortPairs`; `apivars.ReplacerPairs` uses `keptvars.Spellings` plus `SortPairs`; `agentapi.mergedReplacer` and `keptvars.SecretPairs` call `SortPairs`; `secretSpellings` in `agentapi/send.go:214` removed if redundant. `secrets.NewMasker` stays. Bridge HTTP and gRPC masking now cover JSON-escaped and base64 echoes (closes the leak into `response_history` and `op_log`).
- Size: about 100 changed lines.
- Test impact: new flow test: a server echoing a substituted secret JSON-escaped and base64 in HTTP and gRPC responses must not appear in `response_history` or `op_log`. Existing bridge mask tests update where they assert the old narrow form set. Frontend half: UI spec that a masked echo shows masked in the request history view.

### P830: F004, `gridHostShared` options and teardown

- Change: add `baseKiraGridOptions` and `teardownKiraGrid` to `studio/views/shared/slick/gridHostShared.ts`; both hosts call them; align `scrollVelocityTracker` seeding in `ConsoleSlickGrid` (seed after restoring `scrollTop`, as `SlickGridHost` does) and decide `forceSyncScrolling` and `explicitInitialization` on purpose, recorded in a comment.
- Size: about 100 lines in, about 80 out, about 250 changed lines. Risk med: hand-ordered teardown; the existing documented declines (raw ResizeObserver and scroll listeners) stay.
- Test impact: UI specs `slick-grid.spec.ts`, `scroll-trace.spec.ts`, `perf.spec.ts`, `budgets.spec.ts` (run in PR CI); add a UI spec for a restored console tab's first scroll gesture. No Go change.

### P831: F024, github runner onto `procgroup.RunSession`

- Change: `a/internal/githost/github/runner.go` `Run` calls `procgroup.RunSession`; keep `boundedWriters`; map `Exit` to `Result` and ctx errors; default timeout stays; `Setpgid` to `Setsid`. Mark `toolexec.spawn` and `gitclient` Start as kept in the plan (reasons in F024).
- Size: about 40 changed lines, net -15 lines; this is a bug fix (missing group SIGKILL, `ErrWaitDelay`), not a size win.
- Test impact: flow test: a fake `gh` that ignores SIGTERM must be killed at timeout (no child outlives the API timeout), and one that exits while a grandchild holds stdout returns the exit code (`Incomplete`). Existing `githost/github` runner tests update to the `RunSession` seam. No frontend half (no UI surface).

### P832 to P837: test helper groups

Changed lines are mostly deletions; the plan for each caps added helper lines and splits by file if one pass would touch over about 600 lines.

- P832 (`connectionArgs.ts`, `engineFixture.ts`): T04 new `newConnectionControl` (110 sites, 46 files), T01 swap 24 stale literals for `postgresCreateArgs`/`mongoCreateArgs`, T05 swap 8 hand-written `ConnectionSummary` literals for `connectionSummary(...)`. Net 1,090 lines over about 60 specs. Split in two phases (`Part 1` T04, `Part 2` T01 and T05) if the plan finds over 600 changed lines. Test impact: UI suites only (PR CI); a stale literal swapped for the real args can change what `mockRuntime.findSnap` matches, so run each touched spec once.
- P833 (`connect.ts`): T14 `connectAndExpand` for 26 inline copies, T15 new `connectFirst` for about 40 more, collapse the three copies inside `connect.ts`. T16 `openConsoleView` optional rider. Net 360. Test impact: UI suites only.
- P834 (`apiMode.ts`): T03 `httpResponse` for 22 literals in 8 specs, T11 new `savedHttpRequest` plus shared `UNARY_SCHEMA`. Net 230. Test impact: UI suites only.
- P835 (`postgresFixture.ts` and `interaction.spec.ts`): T02 `connectAndExpandControl` and `readSnapshot`, T09 file-local column consts plus `readSnap` (about 717-line PORT block), T10 `BIG_ROWS_COLUMNS`/`bigRowsRows`. Net 555. Test impact: UI suites only; `interaction.spec.ts` carries the most risk of a lost distinction, check each of the 16 snapshots against its assertions.
- P836 (`dockerFixture.ts`): T13 four `*-docker-automations` specs import `BRIDGE_PKG`, `OK_STATUS`, `setupDocker`; new `customScript(overrides)`. Net 90, med risk: local `setupDocker` serves empty Images and Volumes, so handlers must be passed explicitly. Test impact: UI suites only.
- P837 (`packages/git-ui/src/testing/fakeTransport.ts`): U04 `stateOnFake` for `changeRequests` (19 tests), `working`, `repoSettings`, `reviewFiles` specs. Net 80. Test impact: the four spec files run under Vitest; no new tests.

Families below the bar stay listed above with no phase: F028 (-5), F001, F023, F029, F030, F038 (not-dup), and the 31 unjudged.

## Pilot comparison

Pilot (`d8628d451^` harness, D001-D016): net 118 over 7 partial families. This run: 12 judged, 7 partial (F007 60, F017 60, F031 25, F032 25, F004 20, F028 -5, F024 -15), so judged net 170 over 7 partial (190 over the five positive ones), 5 not-dup (net 0), 0 feature-dup. Six families qualify for fix groups (F017, F007, F031, F032, F004, F024), net 175. Mean judge cost 71,899 fresh per family, against about 85,000 in the pilot. The test pass adds 14 extract clusters (T-ui 13 plus U04), net 2,488 lines; the pilot had none. Map arm kept 1 of 2 judged; S5 clone families were all left in the tail, so their yield is unknown. Seeds and X families carried the findings.

## Verification

- Spot-check by the main session on F007 members: `apps/kira-space/internal/repocfg` `FileView` and `view`, `connfiles` and `apifiles` `problemView`/`problemSig` copies, confirmed real. Seam and members agree with the judge.
- Every unit section in `P825-run.md` carries an audit line with `codegraph` call count of at least 2 and, for X units, no unknown module; the forbidden flags are explained in Header.
- Spend sums to 2,722,291, within the 3,000,000 cap; kind-cap deviation (cross) noted.
- Step 8 checks (worktree removal, diff scope, `lint:dup`) are recorded in the commit report, not in this file.
