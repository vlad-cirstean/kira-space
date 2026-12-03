# v0.3.29 code review, round 1

Base: `6fabfe66be3284e40f172267cd5350717d8b3ec9` (`git merge-base chapter/v0.3.29 chapter/v0.3.28`).
Scope: every commit on `chapter/v0.3.29` since base (P800, P801, P801 Part 2, P802, P803, full run).
`chapter/v0.3.28` may carry later fixes past base; ignored here.

Dimensions: (1) architecture/structure/maintainability/security, (2) functional correctness, (3)
performance and resource efficiency. Findings only; no fixes.

## P802 non-comment byte proof (rerun)

Rerun against P802 base `7401aa9b6` at chapter HEAD:

- Go token stream (comments stripped): 1244 files, 0 differences.
- TS/Vue/CSS/shell proof: 9 differences, all expected. They are the biome fix commit
  (`bridge/index.ts`, `slickTheme.css`, `e2e-settings-db.spec.ts`), N21 itself
  (`check-conventions.ts`, its spec) and docs `.md` files.
- Comments that code or scripts parse, checked one by one: `biome-ignore`, `//go:embed`, generated
  headers, ipcfixture headers, `kira-install-contract` (install.sh regression already fixed), Go
  `Output:` example blocks, `Deprecated:`, `lint:ignore`, AddGoComments output. None lost besides the
  already-fixed install.sh marker. `check-ui-primitives.sh` heredoc allowlist reason edits are text
  only; benign.

Nothing real in P802 non-comment bytes.

## Findings

### Dimension 1: architecture, maintainability, security

**F1** (Low): P802 id stripping left garbled comment text.

- Where: about 70 comment lines in 62 files. Examples:
  - `apps/kira-space/internal/adapters/kafka/kafka.go`: "(, docs/HISTORY.md (v1 ))".
  - `apps/kira-space/internal/adapterhost/data.go`: "Refresh ( the renderer's explicit refresh".
  - `apps/kira-space/internal/adapters/postgres/postgres_test.go`, `kafka_test.go`, `mongo_test.go`,
    `clickhouse_test.go`, `mysqlfamily_test.go`, `testsupport/spec.go` (about 31 sites): "( I2-28)".
  - `apps/kira-space/internal/adapters/{mysql,postgres}/caps.go`: "( I2-37)".
  - `apps/kira-space/internal/dbmcp/render.go`: "( split)".
  - `apps/kira-space/internal/adapters/postgres/query.go`: "( step 6)".
  - `apps/kira-space/internal/mask/mask_test.go`: "(, plan's own "earns a test")".
  - `apps/kira-space/internal/codeworkspace/files.go`: "(no Monaco grammar exists for either, )".
- Detect with `\( [A-Za-z"]|\(, |, \)|\(v\d \)` on added comment lines.
- Also, decision ids (`I2-28`, `I2-37`, `T2-5`) survived the sweep. These are the same kind of history
  reference the sweep removed.
- Failure scenario: reader meets "( I2-28)" or "(, docs/HISTORY.md (v1 ))" and cannot decode it. The
  sweep's goal (comments say why, not when) is half met, and the leftovers read worse than before.

**F5** (Low): migration 0122 carries a stale phase id.

- Where:
  - `apps/kira-space/internal/storage/migrations/0122_p804_drop_js_scripts.sql`: the filename, plus
    `-- P804: ...` in its body.
  - `apps/kira-space/internal/storage/migrations/embed.go:49`: `Name: "p804_drop_js_scripts"`.
- The phase is P803. P804 is chapter close.
- N21 does not scan `.sql`, so the guard misses both the stale id and the phase-id comment it forbids
  everywhere else.
- Renaming is safe only before release: `Name` and `File` become part of applied-migration history
  once shipped.
- No collision: `chapter/v0.3.28` tops out at 0121.
- Failure scenario: after release, the wrong id is frozen in every install's migration record and
  points readers at the wrong phase.

**F6** (Low): truncated and stale comments in P803 code.

- `apps/kira-space/internal/bridge/dbmcp.go:472`: the comment ends mid-sentence ("DbMcpPendingKeep
  is one value a held result will set, or").
- `apps/kira-space/internal/dbmcp/kept_run.go:66`: "dropName forgets one staged write or delete".
  P803's keep stages values, not script writes or deletes.
- `packages/shared/domain/dbmcp.ts:193`: "A select produced the held text from the raw result". This
  is wrong: `filtered` is also true for keep-only (see F2).
- Failure scenario: the comments mislead the next maintainer about bridge contract and held-result
  shape.

**F7** (Low): the N21 guard is too broad in one way and too narrow in another.

- Where: `scripts/check-conventions.ts:1245-1246` (`N21_PATTERNS`, `/\bP\d{2,4}[a-z]?\b/`).
- It flags any uppercase `P` plus 2-4 digits in a comment, including percentile and size terms such
  as `P95`, `P99` or `P256`.
- It has no allow marker. Only N17 has a `conventions-allow` escape.
- It misses decision ids (`I2-28`, `T2-5`; see F1).
- It skips `.sql` files (see F5).
- Failure scenario: a latency comment citing "P99" fails pre-commit with no escape; the author
  rewords a correct technical term to pass the guard.

Security (P803): nothing real.

- The jq sandbox holds:
  - `CompileSelect` passes no env, module loader or input iterator.
  - `*` is capped.
  - Runs have a 2 s timeout, a 64 KiB output cap and a heap watchdog.
- run_query `keep` stores plain values. exec `keep` stores secrets.
- The audit records `selectSha256`, `selectBytes` and `keepNames`, never values.
- Dropping the `dbMcp.scripts` switch is a policy change, but owner-approved (Q6). It is not a
  finding.

### Dimension 2: functional correctness

**F2** (Medium): a keep-only run_query held for result review shows an empty "Before" view.

- Where:
  - `apps/kira-space/internal/dbmcp/query_select.go:144-146`: `heldOf` sets `held.Raw = o.Raw` only
    when `held.Select != ""`.
  - `apps/kira-space/internal/dbmcp/approval_item.go:232`: sets
    `Filtered: held.Select != "" || len(held.Keeps) > 0`.
  - `apps/kira-space/frontend/src/studio/approvals/DbResponseBody.vue:48-104`: on `payload.filtered`,
    hides the plain result box and renders `ResultReview`. Its raw tab reads
    `PendingResponse field="raw"`.
- Failure scenario:
  1. The agent calls run_query with `keep` and no `select`, under result review.
  2. Payload has `filtered: true` and `rawBytes: 0`.
  3. The reviewer gets the review layout. Its "Before" (raw) view is empty, and the normal result box
     is hidden.
  4. The reviewer approves or denies without seeing the rows the keep filters read.
- Fix direction (for the fixer): either hold `Raw` whenever any filter ran, or set `Filtered` only
  for `select`. Then fix the `dbmcp.ts:193` comment to match.

Rest of dimension 2, nothing real:

- **SlickGrid 6 rewrite**: no defect found.
  - Reviewed `kiraSlickGrid.ts` in full, including the sticky header strip, the
    `alwaysRenderColumn` gutter and the `getBoundingClientRect` shim.
  - `internalScrollColumnIntoView` math is correct.
  - The `setActiveCellInternal` data-row override covers the only v6 `data-row` reader in use. The
    sticky-transform path is unused because no column sets `sticky`.
  - `CommitGrid.vue` aria cleanup is correct: v6 writes rowcount/rowindex and colindex itself.
  - `ConsoleSlickGrid.vue`: the testid now lands on every row. This is right with one canvas.
    `scrollRenderThrottling: 10` keeps v5 behaviour.
  - `scrollTrace.ts`: reading `translateY` matches v6 row positioning.
  - The `slickTheme.css` hover rule move is cascade-neutral.
- **P800 Tailwind sweep**: `html`/`body`/`#app` rules moved to classes in both `index.html` files. No
  runtime code overwrites those elements' `className`. `LogLines.vue` and `rowSvg.ts` render the
  same.
- **P801 dependency bumps**:
  - goldmark v2: `parser.New` keeps the CommonMark defaults.
  - backoff v5: dropping `MaxElapsedTime = 0` in `configsync/fetch.go` and `gitsession/crsync.go` is
    neutral. Both sites call `NextBackOff()` by hand, and v5's `ExponentialBackOff` has no
    elapsed-time stop.
- **Migration 0122 safety**: `DELETE FROM settings WHERE key = 'dbMcp.scripts'` is idempotent and
  touches one key.
  - `ops.go`/`ops.ts` drop `jsPrepare`/`jsTransform` safely.
  - `opLogRecordSchema` reads `kind` as `z.string()`, so old log rows still parse.
  - `ValidOpKind` gates only live start events.
  - Only naming is wrong (F5).

### Dimension 3: performance and resource efficiency

**F3** (Low): run_query select/keep decodes the rendered result up to three times.

- Where: `apps/kira-space/internal/dbmcp/query_select.go:76-82`. The three decodes:
  - `json.Unmarshal` into `o.Input`, which reads only `rowCount` and `truncated`.
  - `execcmd.SelectInput(raw)`, which runs even when no keep is set.
  - `execcmd.Select(ctx, f.sel, raw, false)`, which parses `raw` again internally.
- Rendered results reach 8 MiB. All three parses run outside the select heap watchdog's window.
- Failure scenario:
  1. An agent issues run_query with select and keep on a large result.
  2. Three full `map[string]any` trees of that result build in sequence.
  3. Peak heap and latency scale about 3x, for no gain over parsing once and passing the value to
     both keep and select.

**F4** (Low): the heap watchdog now trips across concurrent run_query calls.

- Where: `apps/kira-space/internal/execcmd/selectq.go:93-123` (`heapObjects`, `watchHeap`).
- The watchdog reads process-wide heap (`/memory/classes/heap/objects:bytes`). It does not track this
  run's heap.
- The mechanism predates this chapter (exec select). P803 widens its reach to every run_query
  select/keep.
- Failure scenario:
  1. Two agent sessions run run_query filters on large results at once.
  2. Their parses (see F3) plus the other run's allocations push process heap over base + 256 MiB.
  3. A cheap filter fails with "select used too much memory", although its own run allocated little.

## Count

7 findings: F1 Low, F2 Medium, F3 Low, F4 Low, F5 Low, F6 Low, F7 Low.
