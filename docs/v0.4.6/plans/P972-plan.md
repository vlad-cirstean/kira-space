# P972 plan: agent restrictions without SQL parsers

Row: `docs/v0.4.6/SPEC.md`. Facts and owner decision: `P972-findings.md` (its top section wins). Source read at
`660127b784`. Runs after P968 (old UI gone) and P971. Go side started early: step 0 and streams A and B may run
before the old UI is removed; only the UI stream (C) waits. Line numbers will drift; symbol names are the anchor.

Paths below are relative to `apps/kira-space/internal/` unless they start with `apps/`, `internal/`, `docs/`,
`packages/`, `scripts/` or `site/`. "Repo `internal/`" marks the shared module.

## 1. Goal

- Table restrictions and masking stay for postgres, mysql, mariadb, sqlite, clickhouse and mongodb.
- Restricted connection: agent reads with `browse_table` only. No `run_query`, `explain` included.
- MongoDB gets `browse_table` and field masking, nested fields included.
- Four SQL parser libraries, their glue, wazero and the macOS entitlement go.
- redis, s3, kafka and sqs lose masking. One that has mask rules has MCP off, with a notice.
- No upgrade path opens hidden data without a user action.

Not in scope: Redis masking leak (owner: not fixed, masking there is dropped). Column review for MongoDB. Mask preview
in the MongoDB document view.

## 2. Findings checked in source

| Claim | Result |
|---|---|
| Parsers used only by table gate and result settling | True. Only `adapters/*/tablerefs.go` import them; only `dbmcp` calls `StatementTables` |
| wazero reached only through go-pgquery | True. `go mod why -m github.com/tetratelabs/wazero` gives `adapters/postgres` only |
| Entitlement needed only by wazero | True. It is the only key in `apps/kira-space/build/darwin/entitlements.plist` |
| Browse needs no parser | True. It uses exact catalog names and bound values |
| `describe` leaks unlisted table names | True. `describe` (`dbmcp/tools.go`) returns `ForeignKeys` and `ReferencedBy` unfiltered |
| Adapter sorts by a masked key | True. `browseRules.stabilize` adds nothing, then `PlanRelationalPage` adds its own tiebreaker; ClickHouse falls back to sorting key or every column |
| JSON and array columns pass browse | True. Only `run_query` has the type check (`riskyResultTypeClasses`, `dbmcp/render.go`) |
| Mask rule on MongoDB blocks reads | True. `DocumentPage` is refused as a whole |

Facts the findings do not state:

1. MongoDB cannot browse by a table entry alone. Its adapter refuses structured conditions (`RejectConditions`), its
   `Describe` returns no columns, and `executeBrowse` accepts only `page.TabularPage`.
2. MongoDB is already in `laneKinds`, so the read lane works.
3. A MongoDB view is a node of kind `collection` with `Detail` `view`. The SQL view refusal would miss it.
4. MongoDB is an upgrade trap too. With masks, all reads are blocked today. Once browse exists, `masked: inherit`
   follows `read: allow` and documents open.
5. A long document body is cut at `MaxCellBytes`. Cut EJSON cannot be masked safely.
6. Connection files also arrive by config sync and by hand. A one-time rewrite at upgrade would miss them.
7. `checkMasks` (`connfiles/validate.go`) accepts masks on every kind, so affected files are valid today.

## 3. Reuse search

Read `docs/architecture/primitives.md` and `scripts/dedup/families.ts`; ran `codegraph_explore` per need.

| Need | Owner found | Decision |
|---|---|---|
| Per-mode access | `accessOf` (`dbmcp/permissions.go`), "the one place"; read by list and every gate | Extend. No second gate |
| Mask state of a call | `maskStateFor`, `maskedConnection` (`dbmcp/review_gate.go`) | Extend |
| Value masking | `mask.Masker`, `mask.Set.RuleFor`, `Stricter` (`mask/mask.go`) | Extend with a document walker in the same package |
| EJSON parse and print | `bson.UnmarshalExtJSON`, `bson.MarshalExtJSON` (driver, already used in `adapters/mongo/read.go`) | Use. Keeps field order, repeated keys and type wrappers |
| MongoDB literals | `adapters/mongo/literal.go`, `ResolveEJSONWrappers` | Use for ids |
| Condition validation | `adapters/conditions.go` (`BuildConditionsSQL`, `conditionValue`) emits SQL text | Share its operator and value checks; MongoDB emits `bson.D`. Requirement not met by the owner: output is not SQL |
| Sort suppression | `PlanRelationalPage`, `selectTiebreaker` (`adapters/relationalpage.go`) covers four engines | Extend with one request flag; ClickHouse's `computeOrderBySql` and MongoDB's sort plan read the same flag |
| Table list on paths | `allowListOf`, `allowedPath`, `tableref.FromPath`, `tableref.Levels` | Use as is. MongoDB has 2 levels already |
| Notice to the user | Routed prompts: repo `internal/prompts` (`KindMasking`), GPUI `kira-shell/src/prompts/mod.rs`, `kira-connect/src/masking_prompt.rs` | Extend with one kind. Same shape as the masking prompt |
| Edit of a YAML file | `Loader.Patch`, `configfs.EditYAML` (families `yaml-edit`, `config-edit`) | Use |
| GPUI access words | `kira-studio/src/connections/mcp.rs` (primitives row "MCP access rules of a connection") | Extend: `browsable`, new `maskable`, new `restricted` |
| Privacy tab, review model | `kira-connect/src/privacy_tab.rs`, `kira-studio/src/mask/review.rs` | Extend |

Guards: no family covers masking or access rules. No new guard: each rule here has one owner and one Go to Rust mirror,
and a text pattern cannot tell a copied kind list from other kind lists. `lint:dup` stays the net.

New primitives rows: `mask.Applies`, `mask.Set.Document`, the held-MCP notice (extend the prompt row).

## 4. Design

### 4.1 Restricted gate

- Restricted means any of: `McpTables != nil` (empty list too), `MaskReviewOn`, at least one mask rule.
- New `gated` value in `dbmcp/permissions.go`: `ConnectionSummary` plus `restricted` and `masked`. One `Server` method
  builds it. A failed rule read counts as restricted and masked.
- `accessOf`, `modesOf`, `modeVerdict`, `gateMode` and `checkMode` take `gated`. A plain summary no longer compiles
  there, so no caller can forget the check.
- Restricted: `read`, `write` and `ddl` are not allowed. Reason: `restricted connection; read rows with browse_table`.
  This holds for every kind, so a wrongly exposed Redis connection refuses too.
- Gate runs before connect in `resolveVerdict` and `explainPreflight`. It repeats after approval
  (`recheckAfterApproval`, explain re-check) and right before `Execute`.
- A held result (`recheckHeld`) is withheld when the connection became restricted while the call waited.
- `describe` and `list` stay. `describe` drops `foreignKeys` and `referencedBy` entries outside the list.
- `list` drops `explain`, `params` and the query modes for a restricted connection and says `browse only`.
- Texts that point to `run_query` change: view refusal, `browseMaxOffset` note.
- Mode words in the file stay as they are. Removing the restriction brings them back.

### 4.2 SQL browse gaps

- **Nested columns.** New `model.ColumnMeta.Nested` (`nested,omitempty`), set by each SQL adapter's Describe: type
  class JSON or Other. Postgres adds `hstore`, `xml`, composite types and domains over any of these, read from
  `pg_type`; its `typeClassFor` calls them text today.
- On a connection with masking, browse without `columns` leaves nested columns out and names them in a note. Naming one
  in `columns`, or in a filter other than `isNull` and `notNull`, or in `order`, is refused. No column left: refused.
- **Masked key order.** New `ReadRequest.NoImplicitOrder`, passed through `adapterhost.BrowseRequest`. Set when the key
  is masked or withheld. Adapters then add no tiebreaker and no default sort. `maskedKeyPagingNote` stays.
- Honest limit: with no sort an engine often returns rows in stored order, which can be key order. Goes to known open
  items.
- Masking by name misses a copy under another name, and equal values share a tag. Both stay by design; column review is
  the answer to the first. One line each in `docs/architecture/studio-mcp.md`.

### 4.3 MongoDB browse

- Add `mongodb` to `browseKinds` and to GPUI `browsable`. Works on unrestricted connections too.
- Browse rules split by kind behind one interface: SQL keeps catalog columns, MongoDB gets path rules.
- **Paths.** Dotted field paths. Refused: empty segment, segment starting with `$`, NUL, two paths where one contains the
  other.
- **Conditions** (`adapters/mongo/conditions.go`), joined to `Filter` with `$and`, used by `Read` and `Count`:

| Operator | MongoDB |
|---|---|
| `eq`, `in` | `$in` over every type a value can mean |
| `ne` | `$nin` over the same values plus null, so missing fields do not match, as in SQL |
| `lt`, `lte`, `gt`, `gte` | `$or` over the value's types |
| `like` | `$regex`: anchored, text escaped, `%` and `_` translated, option `s`, case sensitive |
| `isNull`, `notNull` | `{f: null}`, `{f: {$ne: null}}`; a missing field counts as null |

- A string value means string, ObjectId if 24 hex digits, date if RFC 3339. A number binds as int64, double or
  Decimal128 by its text. Values are always bound as BSON, never parsed as operators.
- **Order.** Default `_id`. Offset paging, as SQL. The reader's page tokens hold a plain `_id`: never rendered.
- **Preview** for approval and history: `db.<collection>.find({...}).sort({...}).skip(n).limit(n)`. Display only.
- No row estimate, so no plan check. Statement timeout and row limits apply as they do to `run_query` there.
- **Result.** `browseDocumentsResult`: documents plus the paging fields `browseResult` has. Move those fields to one
  shared struct.
- **Views.** Refused while masked, by `Detail` `view`, as SQL views are.
- A new sampled-field list is not built. An unknown path simply matches nothing.

### 4.4 MongoDB masking

`mask.Set.Document(body)` in new `mask/document.go`: parse EJSON to `bson.D`, walk, print canonical EJSON.

- A rule without a dot matches a field of that name at any depth, any case. A rule with dots matches that path from the
  root; array indexes do not count. A key that itself holds dots is split for matching. Strictest rule wins (`Stricter`).
- Matched scalar: masked text as a JSON string. Null stays null. Binary, regex, code and other special types: redacted.
- Matched array of scalars: each element masked. Matched object, or array holding objects or arrays: redacted whole.
- `_id` is masked like any field, in the body and in the separate `IDs` chunk.
- Cut body or parse failure: whole document withheld with a note. Never the raw text.
- Filter on a masked path: `isNull` and `notNull` only. Below a masked path: refused.
- Order on a masked connection: `_id` only, and only when `_id` is not masked. Sorting by an object field would show the
  order of masked fields inside it, and no schema tells which fields are objects.
- `_id` masked: `NoImplicitOrder`.
- Driver errors stay value-free (`maskedConnection`), since MongoDB errors can quote values.

### 4.5 Kinds without masking

- One predicate, `mask.Applies(kind)`: six kinds. `maskreview.Applies` stays the five SQL kinds.
- `MaskRulesService` refuses writes on other kinds.
- Remove masking from the key-value and stream renderers, `Set.ApplyColumn`, `KeyValuePage.FieldsAreColumns`
  and its setter calls in the redis adapter. The gate in 4.1 already refuses such a connection.
- GPUI: Privacy tab only for `mask.Applies` kinds, or when the file still holds masks.

### 4.6 Upgrade rule

v0.4.6 is a patch of minor 0.4. Installs reach it from v0.3.40 or from v0.4.0 to v0.4.5. The rule below covers both,
stays in every later 0.4 patch, and is dropped at v0.5.0. Files are never rewritten at upgrade.

**redis, s3, kafka, sqs with masks and `mcp.enabled: true`: held.**

- `File.Fields()` returns `McpEnabled=false` and new `McpHeld=true`. This is the one place a file becomes a row, so
  sync, hand edits and a second window are covered. It never depends on a marker.
- Migration `0152`: column `mcp_held`, and an update that turns `mcp_enabled` off for existing rows of these kinds with
  a mask rule. Needed because a file that no longer parses keeps its last row. Mask rules leave the redis and other rows
  only when the user removes them.
- Validation still accepts the file. Refusing it would keep the last good row in force.
- New prompt kind `mcp-held`, one per connection, routed at start and on file change. Text: MCP is off because masking
  is no longer available for this kind. Buttons: Open connection, Keep MCP off.
- Keep MCP off writes `mcp.enabled: false` with `Loader.Patch`. The prompt then never returns. Closing it only hides it
  until next start.
- Removing the rules in the dialog also sets `mcp.enabled: false` in the draft. MCP comes back only when the user turns
  it on.

**mongodb with masks.** `inherit` does not follow `read` while mask rules exist: it means deny. The user sets
`mcp.masked` once. No marker, no file change. Reads were fully blocked there before, so nothing that worked stops. The
rule is permanent, not upgrade code. The MCP tab explains it.

**Six kinds, other restricted connections.** Stricter only: `run_query` stops. No hold and no prompt; the refusal names
`browse_table`, and the MCP tab says browse only.

**At v0.5.0:** drop `McpHeld`, its column, the prompt kind and the tolerance; validation refuses `masks` on these kinds.
A row still held keeps `mcp_enabled=0`. Leave a `v0.5 minor bump` comment at each spot, as
`storage/repos/adetaskevent.go` does.

### 4.7 Removals

- `adapters/tablerefs.go`, `adapterhost/tablerefs.go`, `adapters/{postgres,mysqlfamily,clickhouse,sqlite,mongo}/tablerefs*.go`
  with tests. `mongo/console.go` and `literal.go` stay.
- `dbmcp/tables_gate.go`: `statementTabler`, `checkStatementTables`, `tablesRefusal`.
- `dbmcp/review_gate.go`: `stmtTables`, `statementRefs`, `ranReviewRefusal`, `settleResult`'s statement part. Keep its
  mode and exemption handling if any other caller needs it.
- `dbmcp/render.go`: alias, set-operation, projection, tokenizer and risky-syntax code with its errors. Keep tabular,
  browse and withheld rendering.
- `adapters/errors.go`: `SQLQuotingHazard`. `StripSQLComments` stays; it shares `lexSQLComments`.
- `maskreview`: `Recheck`, `rescan`, `usable`, `withAliases`, `known.go` parts used only by them, `ColumnReview.Recheck`.
  `dbmcp`'s `MarkStale` call and interface method go too: MCP writes end on such connections. The service keeps it.
- `maskPlanForMaskedConnection`: keep only what the browse plan summary needs.
- `go.mod`, `go.sum`: AfterShip ClickHouse parser, tidb parser, rqlite/sql, go-pgquery, and indirect pingcap, wazero,
  wazero-helpers. Same in `apps/kira-space/tests/claude/go.mod`. Use `go mod tidy`; expect 13 modules gone.
- `NOTICES.md`, `scripts/checks/licensePolicy.json`: their entries.
- Entitlement: `entitlements.plist`, its line in `apps/kira-space/build/Packager.toml`, the copy in
  `scripts/package-app.sh`, the check in `scripts/verify-packaging.sh`, the text in `docs/PACKAGING.md`. Replace the check:
  no signed file may carry `allow-unsigned-executable-memory`. Before removal, search the backend's dependencies for
  other run-time code generation. The owner's Mac check from P967 must start the signed app once without it.

### 4.8 GPUI

- `kira-studio/src/connections/mcp.rs`: `browsable` gains mongodb; `maskable(kind)`; `restricted(form)`.
- MCP tab: restricted connection shows read, write and DDL as unavailable with one line of why. Values stay in the file.
  Auto explain is disabled there except for browse on kinds with an estimate. MongoDB with masks shows `inherit` as deny.
- Privacy tab for MongoDB: rules take a field or dotted path; the hint explains both. No column review section.
- Held connection: banner in the MCP and Privacy tabs, rules shown read-only with Remove all. MCP settings list
  (`mcp_settings/connections.rs`) shows a held state.
- `held_prompt.rs`, modelled on `masking_prompt.rs`. If more than the words and buttons repeat, share one body.
- Approval card: check that `db.query` and `db.response` draw a MongoDB browse. Its preview is not SQL, so no SQL colours.
- All strings through the i18n catalog.

**Only if the old UI still exists** (P968 slipped): `BROWSE_KINDS` in `packages/shared/domain/dbmcp.ts`,
`ConnectionMcpMasked.vue`, `ConnectionMcpReview.vue`, `ConnectionPrivacyTab.vue`, `MaskRuleList.vue`,
`StudioMcpConnectionsPane.vue`, `state/maskRules.ts`. Give them the kind list and hide masking on the four kinds; add no
new screens. Otherwise skip. Shared TypeScript that the phone or specs still use changes either way.

### 4.9 Agent texts and docs

- Repo `internal/llmprompts/registry.go`: `run_query`, `browse_table`, `describe`, `list` and server instructions. Say
  that a restricted connection has `browse_table` only and that MongoDB paths are dotted. Keep within
  `toollist_budget_test.go`. Regenerate goldens.
- `connfiles/schema.go`: `masks`, `mcp.masked`, `mcp.tables` text; regenerate `connection.schema.json` and AGENTS.md text.
- `docs/architecture/studio-mcp.md`, `storage.md`, `kira-db-state-audit.md`, `docs/PACKAGING.md`, `README.md`,
  `site/src/content/docs/docs/reference/mcp-tools.md`.
- `known-open-items.md`. Delete: table list parser gaps (line 57), alias recheck in column review (59), view rename (221),
  tag provenance (230) as far as it is about aliases, JSON over-refusal (243). Update line 58. Add: stored order with a
  masked key; JSON kept in a plain text column cannot be seen, on any engine.

## 5. Tests

Feature tests run the same scenario on both sides of the bridge, with a shared contract in
`apps/kira-space/tests/contract/`.

| Scenario | Flow test (`flows/dbmcpflow` unless named) | UI spec (`apps/kira-space/tests/ui/studio`, GPUI driver) |
|---|---|---|
| Restricted connection is browse only | `restricted_test.go`: list, mask, review each refuse read, write, ddl, explain; restriction added during approval; held result withheld | `connection-mcp-access.spec.ts` |
| SQL browse gaps | `browse_test.go`: nested column dropped and refused, masked key order, foreign key names | Backend only; no screen |
| MongoDB browse and masking | `engine_mongo_browse_test.go`, real container: filters, paging, count, table list, nested, arrays, `_id`, cut body, view | `connection-privacy.spec.ts`, `connection-mcp-masked.spec.ts`: rule by path, inherit shown as deny |
| Held connection | `held_test.go`: old file, invalid file with old row, synced file, keep off, remove rules | `connection-mcp-held.spec.ts`: prompt, banner, both buttons |

- Unit tests, complex logic only: `mask/document_test.go` (depth, paths, arrays, wrappers, repeated keys, cut body);
  `adapters/mongo/conditions_test.go` (value typing, `like` escaping, operator injection).
- Adapter conformance: extend `adapters/testsupport/conditions.go` to MongoDB. General suite: one condition read.
  Complete suite: every operator, through the `Scenario`/`Requires` seam. Add `NoImplicitOrder` per relational engine
  and ClickHouse.
- Rewrite `mask_journey_test.go`, `maskreview_test.go`, `tables_test.go`, `engine_masking_test.go`,
  `engine_select_test.go`: their masked reads move to browse; statement spelling cases become one refusal case.
- Delete tests of removed code with it.
- `wirerecord`: record the new field, method and prompt kind in both directions (P963 check).
- Opt-in, local, tokens: `bun run test:claude:db`, since tool texts change. Restate `TestDbMcpBrowsePreferredThroughClaude`:
  a masked connection now has no other way to read, so its known flakiness may end; if so delete its open item.

## 6. Work order and streams

Step 0, one writer, small, lands first: fields `ColumnMeta.Nested`, `ReadRequest.NoImplicitOrder`,
`ConnectionSummary.McpHeld`, `mask.Applies`, migration `0152`, generated wire types. Nothing sets them yet.

Then three streams with no order between them:

| Files | A: gate and parser removal | B: engines and document masking | C: upgrade hold and GPUI |
|---|---|---|---|
| `dbmcp/**` | owner | | |
| `maskreview/**`, `adapterhost/**` | owner | | |
| `adapters/tablerefs.go`, `adapters/errors.go`, `adapters/*/tablerefs*` | owner (deletes) | | |
| `go.mod`, `go.sum`, `tests/claude/go.*`, NOTICES, license policy, packaging files | owner | | |
| `adapters/conditions.go`, `relationalpage.go`, `adapters/*/{read,catalog,adapter}.go`, `adapters/testsupport/**` | | owner | |
| `mask/**` | | owner | |
| `connfiles/**`, `connections/**`, `maskrules/**`, `storage/**`, `bridge/**`, `appwire/**`, repo `internal/prompts/**` | | | owner |
| `apps/kira-space-gpui/**`, `tests/ui/**`, `tests/contract/**` | | | owner |
| Shared, additive: `docs/architecture/primitives.md`, i18n catalog, `ipcfixture` | own rows | own rows | own rows |

`StatementTables` methods sit in the deleted `tablerefs.go` files, so A and B do not meet in the adapters.

Last step, one writer, after the join: MongoDB browse in `dbmcp` (4.3 path rules, preview, document result, 4.4 use),
`FieldsAreColumns` removal (`page/builder.go`, `adapters/redis`), tool texts, flow tests of section 5, docs of 4.9. It needs A's `gated` and B's conditions and
walker.

Commits stay releasable: A's gate lands before its deletions, and MongoDB joins `browseKinds` only in the commit that
applies `mask.Set.Document`.

Checks: per working agreement. Extra wave-gate items: `go mod tidy` leaves no diff in both modules; a grep shows none of
the four parser modules or wazero; `scripts/verify-packaging.sh` on a macOS runner in CI. Phase end:
`bun run check:phase <phase start commit>`. Then one Opus review of the whole phase diff, one Sonnet fixer (more by the
usual count), since P971 ran before. Then the chapter's PR continues.

## 7. Size

| Part | Lines, estimate |
|---|---|
| Removed Go code | about 2,150 |
| Removed Go tests | about 1,350 |
| New Go code: gate 150, SQL gaps 180, MongoDB conditions and browse 450, document masking 220, hold 200 | about 1,200 |
| New Rust | about 350 |
| New and rewritten tests | about 1,400 |

Net near minus 500 lines. Backend binary about 14.8 MB smaller (findings' measurement, not repeated here).

## 8. Open questions

Work proceeds on the default unless the owner says otherwise.

1. **MongoDB rule meaning.** Default: a plain name matches at any depth; a dotted rule matches one path.
2. **Matched object.** Default: redact it whole. Other: mask every value inside, which shows its field names.
3. **MongoDB with masks after upgrade.** Default: stays closed until the user sets the browse permission; no prompt.
   Other: MCP off with the same notice as Redis.
4. **MongoDB order on a masked connection.** Default: `_id` only. Other: allow other fields but leave out documents where
   that field is an object or array.
5. **JSON and array columns on a masked SQL connection.** Default: left out with a note, refused when named. Other: refuse
   the whole table.
6. **Old mask rules on Redis, S3, Kafka and SQS.** Default: stay in the file until the user removes them. Other: delete
   them at upgrade.
7. **Restricted SQL connection losing `run_query`.** Default: release note, MCP tab line and refusal text only. Other: a
   one-time prompt per connection.
8. **MongoDB `like`.** Default: supported, case sensitive. An unanchored pattern scans the collection; only the statement
   timeout stops it.
