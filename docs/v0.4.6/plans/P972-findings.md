# Owner decision (2026-12-26), overrides the options below

- Option A, changed: keep table restrictions and data masking for the five SQL engines and MongoDB only.
- Restrictions and masks apply to browsing only. Query modes keep their allow, ask or deny setting; custom queries are not checked or masked. All four SQL parser libraries and their glue go. Owner: "No if i have only brows mode enabled then yes it can t ask custom queries. But if i allow even woth ask other mode then it can write whatever".
- MongoDB needs browse mode added, and document field masking (nested fields too): today any mask rule on MongoDB blocks reads.
- Redis, S3, Kafka, SQS: no masking. A connection that had mask rules gets MCP turned off with a notice.
- Upgrade never opens hidden data silently.

Redis masking has a field-name leak (`HGET`, `HMGET` take the key for a field name). Owner, 2026-12-26: "Don t fix redis masking. It will be dropped". This phase drops it.

---

# MCP restrictions: parsers, table allow list, masking, browse mode

Tree: `/home/user/kira-space`, `chapter/v0.4.6`, commit `09858c8f91`. Read-only research: nothing built, no test run. Paths below are relative to `apps/kira-space/internal/` unless they start with another root. "est." marks an estimate; every other count is `wc -l`.

## 1. Short answers

- Four SQL parser libraries exist. All four serve one feature, the MCP table allow list, plus one helper use inside masking's column review. **Nothing else in the app uses them.** They can go with no loss to the editor, completion, formatting, statement splitting or read/write checks.
- Browse mode can enforce both the list and masking without parsing, because the agent sends no SQL. It does so more strongly than `run_query` does today. Limits: five engines only (no MongoDB, no Redis), and no joins or aggregates.
- Today a masked connection still allows free `run_query`, and masked values can be guessed through it: `SELECT email FROM customers WHERE email = 'x'` is accepted (`dbmcp/render_test.go:400` asserts it). The Privacy tab text admits this.
- Size: Option A removes about 3,500 lines, Option B about 17,600.
- Recommendation: Option A. Its deletions are also needed for B, so B stays open as a second step.

## 2. The parsers

| Engine | Library | Where | Lines |
|---|---|---|---|
| Postgres | `wasilibs/go-pgquery` (Postgres's own parser as WebAssembly, run by `wazero`) | `adapters/postgres/tablerefs.go` | 446 |
| MySQL, MariaDB | `pingcap/tidb/pkg/parser` | `adapters/mysqlfamily/tablerefs.go` | 244 |
| ClickHouse | `AfterShip/clickhouse-sql-parser` | `adapters/clickhouse/tablerefs.go` | 306 |
| SQLite | `rqlite/sql` | `adapters/sqlite/tablerefs.go` | 223 |
| MongoDB | no library; reuses the console's own statement decoder | `adapters/mongo/tablerefs.go` | 152 |

Shared glue: `adapters/tablerefs.go` 34, `adapterhost/tablerefs.go` 51. Total 1,456. Redis, Kafka, S3 and SQS have none.

Cost of the libraries:

- About 14.8 MB of the 146.6 MB `kira-backend` binary, near 10%: TiDB 10.4, pgquery 2.5, wazero 1.2, AfterShip 0.45, rqlite 0.25 (symbol sizes from `go tool nm`).
- 13 modules leave the binary: the four libraries, `wazero`, `wazero-helpers`, `pingcap/errors`, `pingcap/failpoint`, `pingcap/log`, `go-semver`, `zap`, `multierr`, `lumberjack`.
- The macOS permission the owner asked about, `allow-unsigned-executable-memory`, exists only for wazero (`apps/kira-space/build/darwin/entitlements.plist:6-7`). It goes too, with its check in `scripts/verify-packaging.sh:325-328`, `docs/PACKAGING.md:67`, `NOTICES.md` and `scripts/checks/licensePolicy.json` entries.
- First Postgres parse compiles the WebAssembly, about 2 s under load.
- Valid MariaDB or ClickHouse syntax the parser does not know is refused under a list.

## 3. Who else uses the parsers

**Nobody.** Proof:

1. Imports: only the four `tablerefs.go` files import them. `go list -test ./...` shows no other package.
2. `go mod why`: each library, and each helper module it pulls in, is reached only through its one adapter package.
3. Wrappers: the only way in is `Router.StatementTables` (`adapterhost/tablerefs.go`). Only `dbmcp` calls it:

| Caller | Purpose | Feature |
|---|---|---|
| `dbmcp/tables_gate.go:45`, from `tools.go:481`, `:609`, `:730` | refuse a statement that names an unlisted table (at call, after approval, for explain) | Table allow list |
| `dbmcp/review_gate.go:43` | learn which tables a statement read, to tell a new column from an alias | Masking, "Hide new columns until I decide" |

   The second use already has a no-parser fallback: it compares with all known column names of the connection. Loss: a new column that shares a name with another table's known column is missed until the next check. Under Option A this use disappears, because browse knows its table.
4. Rust and TypeScript: no use. `apps/kira-space/tests/claude/go.mod` lists them as indirect only.

Features that look parser-based but are not. **All survive unchanged:**

| User-visible feature | What powers it |
|---|---|
| Read / write / DDL check on `run_query` | `adapters/classify.go`, own keyword check |
| Blocking hidden second statements and leaving read-only mode | `adapters/errors.go`, own comment and quote scanner |
| Statement parameters | `adapters/sqlparams.go`, own scanner |
| Literals hidden in the operation log | `adapters/sqlmask.go`, own scanner |
| Row estimate limit, EXPLAIN | the database itself |
| Splitting a console into statements | `packages/shared/domain/sqlSplit.ts`; Rust `kira-studio/src/sql/split.rs` |
| Completion, hover, diagnostics | `views/console/sqlRefs.ts`, `sqlDiagnostics.ts`; Rust `sql/{refs,nodes,diagnostics}.rs` |
| SQL formatting | npm `sql-formatter`; Rust `sqlformat` |
| Syntax colours | Monaco; tree-sitter |
| MongoDB console | own decoder, stays even if `mongo/tablerefs.go` goes |

Masking of `run_query` results also uses no library. It has its own text scanner, about 390 lines in `dbmcp/render.go`.

## 4. Browse mode today

One tool, `browse_table` (`dbmcp/browse.go`). It works on Postgres, MySQL, MariaDB, SQLite and ClickHouse, with one shared feature set. It does not exist for MongoDB, Redis, Kafka, S3 or SQS.

**Can express:** one table or view; up to 200 real columns; up to 20 filters joined by AND, each one column against a constant (`eq ne lt lte gt gte like in isNull notNull`); up to 5 sort columns; 1 to 100 rows (default 50); offset to 100,000; an exact count with filters.

**Cannot express:** joins, OR or NOT groups, column against column, functions, DISTINCT, GROUP BY, sum/avg/min/max, subqueries, CTEs, writes, raw SQL of any kind.

**Allow list without parsing: yes.** The call names the table, so the check is a name compare (`allowedPath`), made before connecting and again after approval.

**Masking without parsing: yes,** by structure. Kira builds the SQL, binds values, and matches column names against the catalog.

| Leak path | State in browse |
|---|---|
| Filter on a masked column | Only is-empty / is-not-empty allowed. Reveals how many are empty |
| Sort on a masked column | Refused |
| Raw WHERE or sort text | Does not exist |
| Functions, renames | Cannot be expressed |
| Counts | Same filter rules apply |
| Views | Refused when the connection has any masking. With only a list, a listed view shows whatever it selects |
| Error text | Withheld on masked connections. Raw without masking |

Remaining gaps, all small:

- Masking matches by column name. A copy under another name (generated column, trigger copy) is not masked unless column review is on.
- JSON and array columns are not refused in browse, unlike `run_query`, so a value inside one can pass.
- The adapters' own tiebreaker sorts by primary key even when it is masked, revealing order (`docs/architecture/known-open-items.md:58`).
- `describe` on a listed table names unlisted tables through foreign keys (names only).
- Equal masked values share a tag by design.

**Neither feature covers `run_script`, `exec` or the agent's own shell.** That is true today and in both options. The only hard boundary is a database user with limited rights.

## 5. Option A: scope to browse mode

Rule: a connection with a table list, a mask rule or column review refuses `run_query` in every mode, explain included, and points the agent to `browse_table`. Write and DDL must be refused too, since `INSERT … SELECT` or `RETURNING` can read other tables.

**Agent loses, on restricted connections only:** joins, aggregates, OR filters, custom SQL, writes and DDL. Unrestricted connections do not change.

**Stays:** list and masking UI, PII preview in the grid, Privacy tab, column review, `list` and `describe` filtering, approvals and limits.

**Goes:** the four libraries, all `tablerefs.go` glue, `StatementTables`, the statement gate, the column-review rescans, the text scanner in `render.go`, `SQLQuotingHazard`, the macOS entitlement.

**Must change:**

- One refusal in the `run_query` gate, plus the same fact in `list`.
- Tool descriptions, UI texts and docs that describe checks on `run_query`.
- Three small fixes worth doing with it: filter foreign keys in `describe`, no tiebreaker on a masked key, refuse JSON and array columns on masked connections.

**Decision needed: MongoDB and Redis.** They have no browse tool, so a restricted connection there gets no read tool.

- MongoDB: the list works today through its own decoder. Simplest: stop offering the list there. Keeping it costs 152 lines and no library, but leaves one statement gate alive.
- Redis: masking of hash fields works today through `run_query`. Simplest: stop offering masking there.
- Existing MongoDB lists and Redis masks must then turn MCP access off, not open it.

## 6. Option B: remove all three

**Goes:** list, masking, column review, correlation keys, `browse_table`, and everything Option A removes.

**Survives, with no parser library:** read/write/DDL check, read-only session, deny / allow / ask per mode, approvals, result review, row estimate limit, timeout, exemptions, redaction in the operation log. None depends on the removed code. `prompts` loses its `masking` kind.

**Agents lose:** the structured read tool, which is also the only read path when read is denied but masked read is allowed.

**Users lose:** limiting an agent to some tables; hiding PII from an agent; "Mark column as PII"; the masked grid preview and masked copy; the Privacy tab; new-column prompts. Replacement: a separate database user with limited grants or views. It is stronger, but the user must set it up in the database, and SQLite has no users.

## 7. Lines of code

### Measured, dedicated files

| | Table list | Masking | Browse | Parser glue |
|---|---:|---:|---:|---:|
| Go production | 605 | 2,168 | 965 | 1,456 |
| Go tests | 426 | 1,565 | 1,212 | 752 |
| Rust (GPUI) | 385 | 2,315 | 0 | 0 |
| Vue / TS | 208 | 1,574 | 75 | 0 |
| UI and unit specs | 86 | 981 | 117 | 0 |
| Contract JSON | 0 | 135 | 81 | 0 |
| Generated bindings | 0 | 130 | 0 | 0 |
| **Total** | **1,710** | **8,868** | **2,450** | **2,208** |

Sum 15,236. Also about 132 small JSON fixtures and some visual snapshots, not counted. The phone app has no UI for these features.

### Shares of mixed files (est.)

| Area | Lines |
|---|---:|
| `dbmcp/render.go` (958): text scanner 390, other masking 110, browse 60 | 560 |
| Other Go: `dbmcp/{tools,server,permissions,list_tool,limits*}`, `connfiles`, `connections`, `storage`, `appwire` | 585 |
| `dbmcp/render_test.go` (724) | 400 |
| Rust: `mcp_tab.rs`, `approvals/kinds.rs`, grid files, `file_dialog.rs` | 280 |
| Vue / TS: `SlickGridHost.vue`, `DataToolbar.vue`, `menu.ts`, `PendingResponse.vue`, `bridge/index.ts`, shared types, `en.json` | 600 |

### Removable totals (est., dedicated files measured)

| | A | B |
|---|---:|---:|
| Go production | 2,150 | 6,350 |
| Go tests | 1,350 | 4,350 |
| Rust | 0 | 3,000 |
| Vue / TS | 0 | 2,550 |
| Specs and contracts | 0 | 1,400 |
| **Total** | **about 3,500** | **about 17,600** |

A adds back perhaps 100 to 200 lines for the refusal, the three fixes and tests. Excluded as unrelated despite the name: `BrowseView.vue`, `kira-data/src/browse.rs`, `SchemaBrowser.vue` (S3, Kafka, gRPC), and `e2e-mask-echo` (secret redaction for `exec`).

## 8. Saved user data

| Where | What | A | B |
|---|---|---|---|
| Connection file | `mcp.tables` | stays (drops for MongoDB) | drop |
| Connection file | `masks`, `mask_review` | stay (`masks` drops for Redis) | drop |
| Connection file | `mcp.masked`, `mcp.review.masked` | stay | drop |
| SQLite `connections` | `mcp_tables_json`, `mcp_masked_mode`, `mcp_review_masked`, `mask_review_on`, `mask_correlation_key` (encrypted) | stay | drop, new migration |
| SQLite tables | `connection_mask_rules`, `connection_mask_reviewed` | stay | drop |

Two traps:

1. **Silent exposure (B, and MongoDB / Redis in A).** Dropping the settings would open every table and every PII column to an agent that was limited before. The update must turn MCP off for each connection that had any of these keys, and tell the user why.
2. **Files stop loading (B).** The schema refuses unknown keys, so a file that still holds `masks` or `mcp.tables` fails validation. One upgrade step must strip them. By the minor-bump rule that step stays for all patches of the minor it ships in and goes at the next minor.

## 9. Recommendation

**Do Option A.** It meets the goal, parsers gone and features simpler, and is the only option that makes protection better than today.

| | In plain words |
|---|---|
| Today | A list blocks unlisted tables in most cases, but not through triggers, functions behind operators, or `search_path`. Masking stops accidents, not an agent that guesses values |
| A | On a restricted connection the agent can only pick a table, columns and simple filters. It cannot write a query that dodges the list or the mask. Price: no joins, totals or writes there |
| B | An agent with read access can read every table and every column its database user can. Kira no longer hides anything. Approvals and result review remain, so a person can still check each result |
| Either | Scripts, `exec` and the agent's own shell stay outside this protection |

**Choose B instead** if nobody uses masking or lists, or if limited database users are an acceptable answer. B removes five times more code.

**Do not** remove only the parsers and leave `run_query` open on restricted connections. The list would then look active and enforce nothing.

Decisions for the owner:

1. A or B.
2. In A: is losing joins, totals and writes on restricted connections acceptable?
3. In A: drop the list for MongoDB and masking for Redis (recommended), or keep MongoDB's own check?
