# Storage

On-disk state: data home, SQLite schema and migrations, secrets, metadata cache, file service, file watching.

## Storage

- ~/.kira-space/ (mode 0700) is the one data home. It holds config/ (every config folder, see Config files), kira.db (every module), logs/ and the DB MCP server's token mcp-db-token.json (one per KIRA_SPACE_HOME, no slug).
- As of P100, the home holds no git state in the Studio modules; review.db lives in the same home.

### Schema conventions (P552)

- Every table is `STRICT`. Migration lint N7 fails a `CREATE TABLE` without it from 0083. `schema_version` stays plain.
- Instants are INTEGER unix ms, named `*_at`, `CHECK (x >= 0)`. Exceptions keep their shared-store names: `op_log.started_ms`, `ade_db_audit.started_ms/ended_ms`, `secret_values.updated_ms`. Repos bind `kiratime.NowMs()` and scan ms into ISO strings (`msISO`, `kiratime.MsToISO`) for the wire. Never bind `time.Time` (modernc stores TEXT; STRICT INTEGER rejects).
- Booleans are INTEGER 0/1 with a CHECK. Enum columns carry a CHECK of the Go constant set. JSON columns carry `json_valid`; `''` stays the "absent" sentinel where a column has one.
- Every FK names `ON DELETE`. A FK column leads an index (`TestSchemaInvariants`). The deferred status FKs (`ade_tasks`, `ade_task_status_defaults`) are exempt: `AdeStatusRepo.Save` rewrites them in one transaction.
- `testdata/schema.sql` is the golden schema; `go test ./apps/kira-space/internal/storage -update` regenerates it. P553 reads it.
- Renames: `custom_scripts` to `scripts`, `custom_script_collections` to `script_collections`, `saved_queries`, `filter_history`, `metadata_cache` to `connection_*`, `grpc_call_history` to `api_grpc_history`, `windows.order` and `tabs.order` to `sort_order`.
- Runner: a migration whose first line is `-- kira:foreign-keys off` (`Migration.ForeignKeysOff`) runs on a pinned connection with `PRAGMA foreign_keys = OFF` (a no-op inside a transaction), then `PRAGMA foreign_key_check`; any row rolls the step back. Migrations are SQL only.
- Migration 0107 (P751) deletes `hostview-*` window rows. Migration 0108 (P751) rebuilds `ade_tracked_items` without kind `issue`, deletes the `tracking.issue` setting and the `tracker` op log rows.
- Migration 0146 (P932) drops branch items and the seen, `observed_at`, `changed_at` and `kind` columns of `ade_tracked_items`, and the `tracking.*` settings.
- Dropped: `ade_workflow_last_valid` (merged into `config_last_valid`, folder `workflows`).

### Query builder (P553)

- Every runtime SQL statement on `kira.db` comes from `github.com/huandu/go-sqlbuilder` v1.44.1 (MIT; deps `go-clone`, `xstrings`, also MIT), pinned in `go.mod`. Chosen over jet, bob, goqu, squirrel, sqlc, ent: runtime dialect choice (one repo code serves a later Postgres), pure Go, steady releases, builds SQL only. Repos keep `database/sql` scanning and domain types.
- `internal/sqlb` wraps it. `sqlb.Dialect` zero value is SQLite; every repo struct carries a `Dialect` field, so `&repos.X{DB: db}` literals keep working. `Exec`/`Query`/`QueryRow` take a builder and a `sqlb.Querier` (`*sql.DB` or `*sql.Tx`). `Upsert`/`UpsertSet`/`UpsertNothing` append the `ON CONFLICT` tail (go-sqlbuilder has none). `OffsetOnly` renders `LIMIT -1 OFFSET ?`: go-sqlbuilder drops a bare `OFFSET` on SQLite, which would make a prune subquery select every row. `Args` widens a slice for `In`; an empty `In` renders `0 = 1`. `Cached` builds a fixed statement once (`OpLogRepo.Upsert`, `AdeTaskRepo.ListLive`: builder cost was 6.6% and 10.5% of call time, over the 5% bar). Sort-order and leaf-table helpers (`NextSortOrder`, `ReindexSortOrder`, `ReorderSortOrder`, `ReplaceKeyed`, `UpsertLeafList`, `UpdateLeaves`, `QueryLeaves`) live here.
- Subqueries: go-sqlbuilder renders a builder passed to `Var`/`Equal` without parentheses. Inside a hand-written fragment add them. Never call `Interpolate`; values always bind.
- Binding: Go `bool` for 0/1 columns, JSON as `string` (modernc binds `[]byte` as BLOB; STRICT TEXT rejects), instants as `int64` ms.
- `internal/kiraschema` holds table and column names as Go identifiers (`kiraschema.OpLog.StartedMs`), generated from the steps of `data.db` and the golden schema of `kira.db` (`kira-svc-store/tests/testdata/schema.sql`). `TestKiraSchemaGenerated` (`apps/kira-space/internal/datastore`) fails when the file drifts from them. A column removed and regenerated breaks the build at every repo using it. No row structs: every scan converts (ms to ISO, 0/1 to bool, JSON).
- Raw SQL stays only in migrations and the runner (`internal/sqlitex`), `storage/db.go` (open, `schema_version`), separate databases (`agentcfg`, `review.db`, DB adapters), and one spot in the converted files: `repos/maintenance.go`. Lint N16 fails any string-literal SQL passed to `Exec`/`Query`/`QueryRow`/`Prepare` in the converted files, and any `Interpolate(`; that spot is its allowlist.
- Hot plans: `repos/hotplans_test.go` runs `EXPLAIN QUERY PLAN` on the statements repos build (unexported `xQuery` builders the method and test share) for `op_log` recent and prune, `ade_sessions` running TUI, `script_runs` recent, saved queries list, change requests by head and open. By head sorts only the last term (`number`; the index lacks it); the `op_log`, `script_runs` and saved queries pins have no temp B-tree.
- Repo boundary: concrete repo types from `repos.New(db)`; consumers declare their own narrow interfaces. No second interface layer; a Postgres backend passes another `sqlb.Dialect`.
- Postgres readiness (design only, not built): add `sqlb.Postgres` beside `sqlb.SQLite`; placeholders, quoting, `RETURNING`, insert-ignore, null-safe compare come from the flavor; `Upsert` text is valid in both. Types: ms to `BIGINT`, 0/1 to `boolean`, JSON TEXT to `jsonb`, BLOB to `bytea`. Still SQLite-only, named in `internal/sqlb/sqlite.go`: `rowid` ordering (needs a real column), `LIMIT -1`, pragmas, `VACUUM INTO`, `WITHOUT ROWID`, VIRTUAL generated `scope_key` (Postgres `STORED`), `COLLATE NOCASE`, `lower(...)` expression index, FK-off rebuild runner. Today's correctness leans on one connection: read-modify-write such as `NextSortOrder` then insert needs row locks or serializable transactions on a pool. Migrations need a per-dialect set and runner.

### Databases and secrets

- Per-DB verdict: `kira.db` is the one database. `review.db` stays apart (bulk blobs with TTL and purges would bloat `kira.db` backups and WAL). Sealed agent credentials are `secret_values` rows.
- One baseline per database (kira 0140, the v0.3.40 schema; review 0008); forward steps start at kira 0141. `sqlitex.Migrate` treats the lowest migration as the baseline: an older database fails with `SchemaTooOldError` (startup alert asks to open it with Kira Space v0.3.40 first), a newer one with `SchemaTooNewError`.
- The Rust backend upgrades `review.db` at start with `kira.db` (`kira-svc-store/src/home.rs`), not at the first review request. A `review.db` that cannot be upgraded is logged and left, and the start goes on. Steps are the Go files, counted in the same `schema_version`.
- Backups (Rust backend): before a pending step it copies `kira.db`, `review.db` and, once `kira.db` is at 156, `data.db` (under `data.lock`; a pending step of it triggers a copy too) to `<home>/backups/<old kira version>-<UTC time>/` with `backup.json` (app version, time, versions before and after); files 0600, folders 0700. `backups/new` is a copy being made, `backups/open` one whose upgrade has not finished: the next start goes on from it, or copies again when no step ran. The two newest closed copies are kept. A copy made only for a step of `data.db` replaces the earlier copy of the same versions, so a step that fails at every start does not push the older copies out. `dataNotCopied` in `backup.json` says the `data.db` there could not be copied (allowed only without a step of it to come). A failed copy stops the start before any step.
- Restore by hand: quit the app; copy `kira.db` and `review.db` from one backup folder into the home; delete `kira.db-wal`, `kira.db-shm`, `review.db-wal` and `review.db-shm`. A backup folder with a `data.db` gets it copied too; without one, delete or move the home's `data.db`. Either way delete `data.db-wal` and `data.db-shm`. Where `backup.json` says `dataNotCopied`, the folder lacks a `data.db` that existed: leave the home's `data.db` and its two files where they are. Then start the older version.
- The block's rows live in `data.db`, which `kira-data` owns. Step 156 of `kira.db` moves them there at upgrade (`kira-svc-datamove`): 15 tables and `ade_db_audit` whole, and of `secret_values`, `config_last_valid` and `runner_grants` only the database-tool and API-client rows. No row leaves `kira.db` before its copy is on disk and compared; the step refuses to drop a table that still holds a row.
- The version of `kira.db` says who owns the rows. Below 156 a `data.db` already there is never overwritten: one without a row is deleted, and one that does not equal the rows of `kira.db` moves to `backups/data-<UTC time>/`, which no pruning touches. A deleted `kira.db` counts as below 156 too: a healthy `data.db` next to it is then set aside, so the app starts without connections until the file is put back by hand (quit; move it from `backups/data-<UTC time>/`).
- Upgrades are tested on a home written by each released version (`internal/flows/upgradeflow`); a new schema step or start job that rewrites data needs its expected change in `flowharness/oldhome` (`steps.go`, `starts.go`).

- Credentials in the connections table's password column are encrypted at rest (P25) from Go, using a single symmetric key in the OS keychain for all values, with ciphertext in the app's own database.
- A single keychain key was kept because one keychain item means one authorization decision rather than a prompt per connection, item-count and item-size limits become irrelevant, and SecretStore.copy() stays a raw column copy that never needs the OS key.
- The encryption key is 32 random bytes stored as one generic-password keychain item via github.com/keybase/go-keychain (service 'Kira Space Secrets', account 'Kira Space'); values are sealed with AES-256-GCM in a kira:v3:<base64> envelope.
- The keychain item uses kSecAttrAccessibleWhenUnlockedThisDeviceOnly so the key is never restorable from a backup onto another machine, and is non-synchronizable so it never reaches iCloud Keychain.
- secrets/keyring_darwin.go is the only file that touches the keychain library and secrets/cipher.go is the only file that encrypts or decrypts, keeping a future re-key or cross-platform secret store a contained change.
- The envelope bumped from kira:v1: to kira:v2: because the cipher changed (AES-256-GCM under the app's own key versus Chromium's AES-128-CBC under safeStorage); reusing v1 would hand a v1 value to a v2 decrypt and fail confusingly.
- The pre-P25 plaintext passthrough was dropped: Decrypt of a non-enveloped value returns an E_SECRET_STORE error naming the problem instead of returning it verbatim; upgradeLegacySecrets was deleted because it only upgraded pre-P25 rows.
- AES-GCM's authentication tag makes a tampered or truncated ciphertext fail to authenticate rather than decrypt to garbage; the user-facing decrypt-failure message ('may have been written on a different machine or after a keychain reset — re-enter it to fix this connection') stays verbatim.
- Encrypt/Decrypt take a secrets.Scope ("connection", "connection-uri", "variable", "variable-history", "mask-key" or "script-param", one per ciphertext column) used as AES-GCM additional authenticated data, so a ciphertext sealed for one column refuses to authenticate in another (P29).
- The AAD scope is bound to kind, not to a row, because duplication paths (ConnectionsRepo.InsertDuplicateWithSecret, VariablesRepo.DuplicateEnvironment) copy raw ciphertext into a new row of the same kind without using the cipher, which row-scoped AAD would break.
- VariablesRepo.recordHistory re-encrypts a live variable's value under ScopeVariableHistory using the plaintext it already holds, rather than raw-copying ciphertext, because a raw copy would put a live-variable ciphertext in a history row (cross-kind movement the AAD refuses).
- The envelope bumped from kira:v2: to kira:v3: with no migration and no dual-read path (app has not shipped); every kira:v2: and kira:v1: value is refused on first read and the user re-enters it once.
- P447: internal/secrets lives at repo root, shared by Studio and Space. Both apps use one keychain item ('Kira Space Secrets'), so one authorization prompt and one key. Space needs `KIRA_INSECURE_SECRETS=1` on Linux, like Studio.
- secrets.Store seals values in table secret_values(scope, owner, name, value, updated_ms), PK (scope, owner, name), in both apps' DB. Callers pass their own Execer so a seal joins their tx. Only secrets.Store reads or writes the table.
- secrets.Masker (stdlib strings.Replacer, longest first) replaces a value, each line of a multi-line value and its JSON-escaped form with the mask. It over-masks rather than under-masks. A nil Masker masks nothing.
- The whole connection URI is ciphertext (P181): connections.uri holds a kira:v3: envelope under scope "connection-uri"; query secrets (password, sslpassword, tlsCertificateKeyFilePassword, proxyPassword) stay inside the blob with no separate slot.
- SecretsRepo owns both ciphertext columns (Get, GetURI); ConnectionsRepo never selects uri, so summaries, List results, connections:list-changed events and IPC fixtures carry uri: null, and connectionSummarySchema types it z.null().
- In URI mode the URI is the single source of truth: Create/Update fold the draft password into the URI's userinfo unless the URI has its own, seal the result and clear the password column; Update with uri: null means unchanged.
- Options derive from the URI query in Go (uriQueryOptions) and are stored as {}; Fields mode refuses an Options key that holds a secret (secretOptionKeys); the dialog shows the URI fully masked and nothing derives display from it.
- There is no migration for P181: a pre-P181 plaintext uri fails to decrypt with the envelope error on Connect, Test and Reveal, stays listed, loses no data, and is fixed by Edit then typing a new URI.
- URI mode needs secret storage even for a URI with no secret (Linux dev: KIRA_INSECURE_SECRETS=1); the URI eye and Copy URI go through the P14 reveal gate.
- The secret-storage status {available, backend, insecureFallback, reason} is probed once at startup and never changes for the process life; the connection dialog's credential note reflects it.
- On Linux (dev/CI only; v1 targets macOS only) there is no real keychain: with KIRA_INSECURE_SECRETS=1 it falls back to obfuscation under a hardcoded compile-time key (like Chromium's basic_text); without it secret storage is unavailable and a write carrying a password is refused rather than stored in the clear.
- Decrypting a stored credential for display (password field, or URI field in URI mode) is gated (P14): pressing the eye on the password or URI field triggers the reveal, and internal/localauth confirms the device owner via macOS LAContext.evaluatePolicy(.deviceOwnerAuthentication) before decrypting.
- A successful reveal confirmation grants a 5-minute, process-wide, non-persisted grace window, but each edit dialog still requires its own explicit eye press.
- Where OS authentication is unavailable (Linux, or a Mac with neither biometry nor a login password), the reveal falls back to the in-app confirmDialog(), which grants that one reveal without recording a grace window.
- Connect, Test, and Duplicate use the stored secret unprompted; the reveal gate only covers turning a secret into visible text.
- The connection dialog (fields mode, non-file kinds) and the tree menu's Update credentials… (saved fields-mode network connection) accept a pasted block of labelled text such as user/pass pairs, PGPASSWORD=…, Key=value; DSN pairs or psql/mysql flags.
- `kira-studio/src/connections/paste.rs` parses pasted credentials in the app only: the blob never crosses to the backend and never reaches a store, the op log or the console; only the resulting fields go through the existing create/update secret path.
- The credential paste panel shows a review (masked password, guessed badge, candidate picker) and applies nothing until Apply; it clears its text and result on apply, cancel and unmount, which drops references but does not zero memory since JS strings are immutable.
- Credential paste does not parse URIs, URLs, JDBC, JSON, YAML or percent-decoding; URIs stay in the Connection URI field.
- Update credentials… writes username and password only, keeps every other field, and reconnects a live connection on a password-only change (Go already reconnects on a username change).
- A collection/environment variable's secret value reveal goes through the same internal/localauth.Authorizer as connection passwords; main.go constructs exactly one and passes it via appwire.Options to both connections.Service and internal/environments.Service, making the 5-minute grace process-wide.
- Revealing a connection password and then a variable's value within the grace window prompts only once.
- environments.RevealResult is redeclared rather than imported from connections.RevealResult, because importing Studio's internal/connections from internal/environments would violate the SPEC's module boundary; the four-outcome shape (revealed | cancelled | confirmation-required | error) is redeclared on both Go and TypeScript sides.
- Sending a request that substitutes a secret never prompts, because the reveal gate is about display, not use (D9).
- Route any surface that renders a secret variable's substituted value as visible text through the revealVariable/localauth gate, because it counts as a reveal.
- Copy as curl is masked by default (showing {{name}} literally), goes through the revealVariable/localauth gate when un-masked, and never persists what it shows.
- Copy as curl is masked-by-default rather than prompting on open, because prompting would tax requests that reference no secret or users wanting the shareable {{token}} form, the friction (P14) that gets security features switched off.
- Copy as curl is not a new Go entry point: it uses the same bound VariablesService.Reveal call as the variables dialog, and the command string is built renderer-only and never reaches Go, so there is no op_log.command ordering concern.


```
schema_version(version)
settings(key, value)                                   -- fonts, sizes, budgets, toggles
connections(id, name, kind, color, mode, read_only, host, port, database, username, password,
            uri, options_json, preconnect, preconnect_sidecar, preconnect_delay_sec, auto_explain,
            throttle_per_sec,
            created_at, updated_at, sort_order, mcp_enabled, mcp_description, mcp_read_mode,
            mcp_write_mode, mcp_ddl_mode, mcp_auto_explain, mask_correlation_key)
                                                       -- v1.7: mcp_enabled (0/1, default 0, 0020);
                                                       -- mcp_description ('', 0021); mcp_read_mode
                                                       -- ('allow', 0021), mcp_write_mode ('prompt',
                                                       -- 0021), mcp_ddl_mode ('deny', 0021) — the
                                                       -- three independent MCP permission modes;
                                                       -- mcp_auto_explain (1, 0022); mask_correlation_key
                                                       -- ('', 0023) is a kira:v3 envelope under the
                                                       -- mask-key secret scope, read/written only by
                                                       -- MaskKeysRepo, deliberately absent from
                                                       -- ConnectionFields (0023's own header comment);
                                                       -- uri is a kira:v3 envelope, connection-uri
                                                       -- scope (P181), read only by SecretsRepo
connection_tree_filters(connection_id, scope, value)    -- hide/show rules; a set, no id/ordering
                                                       -- (P28 D12) — no per-row size cap: a person
                                                       -- picks these from the tree, doesn't type them
connection_ddl(connection_id, ddl, updated_at)          -- pasted DDL for the SQL language service
connection_mask_rules(id, connection_id, table_name, column_name, mask_kind, keep_hint,
                       correlate, created_at, updated_at)
                                                       -- M5/0023; connection_id ON DELETE CASCADE;
                                                       -- table_name '*' matches any table, matching
                                                       -- itself is by column_name alone; mask_kind is
                                                       -- name|email|text|number|date|redact;
                                                       -- uniqueness is case-insensitive
                                                       -- (lower(table_name), lower(column_name));
                                                       -- correlate is forced 0 for number, enforced in
                                                       -- internal/mask.Apply regardless of the stored
                                                       -- flag. A table, not an options_json key,
                                                       -- because options round-trips through the
                                                       -- connection URI and the Copy URI menu item, so
                                                       -- a privacy rule must not be settable or
                                                       -- clearable by pasting a URI
connection_saved_queries(id, connection_id, path, name, kind, body, pinned, created_at, used_at)
                                                       -- saved filters/queries per table + console
connection_filter_history(id, connection_id, path, where_text, order_by_json, used_at)
                                                       -- history list of past filters/sorts; capped
                                                       -- 20/path, 4,000/connection, 4 KiB/row (P23)
connection_metadata_cache(connection_id, path, kind, payload_json, fetched_at, etag)
op_log(id, connection_id, tab_id, started_at, duration_ms, kind, status, rows,
       command, error, stored_bytes, command_truncated, path, source)
                                                       -- rotated, capped (P23: stored_bytes/
                                                       -- command_truncated added by migration 15);
                                                       -- path (TEXT, migration 0027, P108 Part 11
                                                       -- F5) is the console database/schema an
                                                       -- op actually ran against, NULL for every
                                                       -- non-console-execute op kind and for every
                                                       -- pre-existing row;
                                                       -- source (TEXT, migration 0043, P328) is
                                                       -- 'user' or 'mcp', default 'user'
scripts(id, name, command, working_dir, dir_mode, color, collection, sort_order, created_at, updated_at,
               kind, params_json, smart_json, use_ade_dir, schedule_json, schedule_task_id,
               schedule_branch_id, config_json)
                                                       -- P472 (Studio 0054 / Space 0064): the projection
                                                       -- of <home>/config/runs/<id>.yaml; the file is config.
                                                       -- id is the file stem; collection is a name
                                                       -- ('' = ungrouped); config_json is the last good
                                                       -- File JSON and is the source of every run.
                                                       -- State the file never holds: sort_order (dense
                                                       -- per collection), schedule_task_id and
                                                       -- schedule_branch_id (Space), and the saved
                                                       -- secrets in secret_values. dir_mode 'kira'|
                                                       -- 'fixed'. Record never writes the state columns.
script_runs(id, script_id, script_name, color, kind, trigger_kind, state, terminal_id, cwd, command,
            outcome_json, created_at, started_at, finished_at, model, session_id, prompt, params_json,
            tools_json, task_id, task_title, branch_id, branch_label)
                                                       -- P242 (Studio 0034 / Space 0026, extended by
                                                       -- 0035-0037 / 0028-0030); one row per
                                                       -- Script run, newest 500 kept (finished
                                                       -- rows only are purged). state waiting|running|
                                                       -- done|failed|cancelled|blocked|skipped;
                                                       -- outcome_json is a runoutcome.Outcome.
                                                       -- trigger_kind terminal|manual|ade|scheduled.
                                                       -- model..tools_json describe a smart run (a
                                                       -- secret param is stored masked; saved secrets live
                                                       -- in secret_values, scope script-param); task_*,
                                                       -- branch_* name the ADE context (Space only).
script_run_logs(run_id, seq, stream, text)              -- P242 Part 2; smart-run log lines, stream
                                                       -- stdout|stderr|event
script_collections(name, sort_order)           -- P472; WITHOUT ROWID. One row per collection
                                                       -- name a run file names, order is sort_order.
                                                       -- Pruned when no run names it.
secret_values(scope, owner, name, value, updated_ms)     -- P447; sealed kira:v3 values, PK (scope, owner, name),
                                                       -- both apps. script-param rows: owner = scripts.id.
ui_layout(key, value)                                   -- panel visibility (app-wide), panel sizes per module (modes.<mode>.*)
windows(key, sort_order, bounds_json)                      -- one row per workbench (P8)
tabs(id, connection_id, path, kind, state_json, sort_order, active, window_key, workspace_id)
                                                       -- session restore, window_key ON DELETE
                                                       -- CASCADE into windows. workspace_id (C5,
                                                       -- migration 0018) used to carry
                                                       -- 'repo:<code_repos.id>' for a tab scoped to
                                                       -- a repository's own workspace; as of P100's
                                                       -- git-module extraction and its
                                                       -- 0026_p100_drop_git_tables.sql, code_repos
                                                       -- is gone from this DB and every remaining
                                                       -- row parses as workspace_id IS NULL -- the
                                                       -- column itself was kept rather than dropped
                                                       -- (no behavioural gain from rewriting the
                                                       -- whole table, and NormalizeMode already
                                                       -- degrades an unrecognised value the same
                                                       -- way), so a pre-P100 DB needs no migration
                                                       -- of its own here
api_collections(id, name, sort_order, origin_json, variables_promoted,
                 created_at, updated_at)                -- P4; variables_promoted added P5;
                                                       -- sort_order is the user's order, set by
                                                       -- ReorderCollections (P524)
api_items(id, collection_id, parent_id, kind, name, sort_order, method, url, protocol,
           request_json, origin_json, created_at, updated_at)
                                                       -- the folder/request tree; parent_id and
                                                       -- collection_id both ON DELETE CASCADE.
                                                       -- protocol ('http'|'grpc', default 'http',
                                                       -- P11) added by ALTER TABLE, not a new
                                                       -- migration's table — see below
environments(id, name, description, color, stem, sort_order, is_active, ...)  -- P862; global,
                                                       -- at most one is_active; see environments.md
environment_variables, environment_variable_history     -- P862; same shape as the api pair
api_variables(id, collection_id, name, value, is_secret, secret_ref,
               sort_order, created_at, updated_at)      -- P5; collection variables only (P862 dropped
                                                       -- environment_id and secret_value)
api_variable_history(id, variable_id, value, is_secret, secret_value, recorded_at)
                                                       -- P5; per-entry, capped at 20, variable_id
                                                       -- ON DELETE CASCADE
api_response_history(id, item_id, tab_id, scope_key, sent_at, method, url, environment,
                       status, status_text, elapsed_ms, body_bytes, stored_bytes, snapshot_json)
                                                       -- P8; one row per response actually
                                                       -- received. scope_key is GENERATED ALWAYS
                                                       -- AS (COALESCE(item_id, 'tab:'||tab_id))
                                                       -- VIRTUAL. item_id ON DELETE CASCADE
                                                       -- (real FK into api_items); tab_id is
                                                       -- deliberately NOT a foreign key into
                                                       -- tabs (below)
api_grpc_history(id, item_id, tab_id, scope_key, called_at, target, method, streaming,
                   code, code_name, status_message, elapsed_ms, message_count, message_bytes,
                   stored_bytes, snapshot_json)
                                                       -- P11; api_response_history's own shape,
                                                       -- reused verbatim down to the generated
                                                       -- scope_key and the ON DELETE CASCADE /
                                                       -- deliberately-not-a-foreign-key split
                                                       -- between item_id and tab_id (below). One
                                                       -- row per *completed* call — unary or
                                                       -- streaming, cancelled-with-partial-
                                                       -- messages counts as completed (D11)
```

- P100 dropped git_clients, git_repo_settings and code_repos from Studio's kira.db (0026_p100_drop_git_tables.sql) when the git module was extracted into Kira Space, a separate app with its own kira.db and its own copies of these tables.
- Op source rides the RunOp ctx (`adapterhost.WithOpSource`), set by dbmcp's tool wrapper; connection lifecycle ops are always `user`, since MCP's connect is a shared, deduplicated attempt with its own ctx.
- Migrations are forward-only numbered SQL files in apps/kira-space/internal/storage/migrations/, applied on startup.
- Table access is hand-written database/sql in apps/kira-space/internal/storage/repos/; there is no ORM (the Drizzle dependency went out with the Electron shell).
- Every row read from settings, ui_layout and connections is decoded through the model types in internal/storage/model/ before use, so a hand-edited or stale-shape row fails loudly instead of propagating zero values into the UI.
- Postman collections are imported into `<id>.collection.yaml` files (P473) and projected into the normalized api_collections/api_items tree; sort_order is data and is rewritten dense within a parent on any insert or delete (collections and environments: see Api config files).
- api_items.parent_id is a self-reference with ON DELETE CASCADE, enforced because the DSN sets _foreign_keys=1 on every pooled connection, so deleting a folder deletes its subtree at any depth in one statement with no recursive Go delete.
- Each api row stores origin_json, the original Postman object verbatim minus its recursive item array, because encoding/json drops undeclared struct members and no typed model could round-trip unmodelled members.
- Postman export starts from origin_json and rewrites only url, header and body, and only when re-importing the origin's member no longer yields what is stored; method is always written from request_json; other members are re-emitted byte-identically.
- CollectionsRepo.SaveRequest sheds each rewritten member from origin_json so an edited request does not carry a stale duplicate of its body.
- Member order within a JSON object is not preserved on Postman export, because map[string]json.RawMessage re-marshals sorted.
- Postman scripts and auth are preserved inert at every level (never executed or applied), so a request relying on collection-level Bearer auth will 401 when sent until an auth surface is built.
- A collection's top-level variable[] is promoted out of origin_json into api_variables rows, because P5 requires that level to be resolvable; folder-, item- and url.variable-level variables stay inert.
- A variable row belongs to one table: `api_variables` for a collection, `environment_variables` for an environment (P862); each has its own history table.
- Environments are global (see `environments.md`): a scratch request tab belongs to no collection and still reads one.
- At send time a variable reference resolves against the environment the collection's binding names, then the collection, then nothing (`environments.Effective`).
- A secret's plaintext never leaves api_variables except through a gated reveal; this is guaranteed by schema: value and secret_value are separate columns (value = '' whenever is_secret = 1, secret_value set only then), so the editor's list query cannot return plaintext or ciphertext.
- internal/environments.Service.Reveal and RevealHistory are the only paths to a secret variable's value, gated by the same *internal/localauth.Authorizer instance that connections' reveal uses, so a 5-minute grace granted by either kind of reveal covers the other.
- Variable history is stored in api_variable_history, one row per prior value, capped at 20 per variable with the same dedupe-then-trim discipline as connection_filter_history.
- Variable history is recorded only when a value actually changes; a secret's change is detected by decrypting the stored value and comparing plaintext, because GCM nonces make ciphertext comparison meaningless.
- A history restore writes through the ordinary update path, so the restore is itself recorded in history.
- A pre-P5 collection (variables_promoted = 0) has its variables promoted once, lazily, the first time they are listed.
- Export re-emits variable from api_variables rows rather than origin_json, and a secret's value is always "" in the export, because exported files get shared or committed and writing a decrypted credential would defeat masking.

- Response history is recorded in Go inside the existing send op: bridge/http.go's Send closure calls ResponseHistoryRepo.Record after the response is known and before it returns, writing one api_response_history row per response received.
- Response history recording is best-effort: a failed insert logs and the send still returns its response, because a history feature must never be the reason a user loses the answer.
- Response history stores the stage-1 request args, not ResolveRequest's output, so a secret name stays spelled {{name}} and never its decrypted value; this adds no secret exposure beyond what tabs.state_json already had.
- Response bodies (e.g. a login endpoint's token) are persisted in the clear in response history, a stated decision matching comparable tools.
- Response history storage is bounded by three independent caps: a 256 KiB per-entry cap, a per-scope count cap of 20, and a global byte budget of 128 MiB.
- The 256 KiB per-entry cap applies separately to the request body and the response body, truncating the stored copy independently of internal/httpclient's 10 MiB transfer cap, with two independent truncation booleans so an entry can report both, either, or neither.
- A binary response body (bodyEncoding base64) is not stored in response history; the entry keeps every other field including the true bodyBytes, and the raw inspector likewise elides binary bodies with a '[… N bytes of binary data …]' marker.
- The per-scope count cap of 20 uses the same insert-then-trim SQL shape as connection_filter_history and api_variable_history.
- The 128 MiB global byte budget evicts oldest-first across every scope via one window-function DELETE (SUM(stored_bytes) OVER) inside Record's transaction on every insert; the budget is the same order of magnitude as cache.l2BudgetMb.
- The per-entry cap guarantees no single row exceeds the byte budget, so the row just inserted is never evicted by the global budget.
- Response history has no time-based expiry, because a response row is a result the user asked for and a two-month-old response is not noise, unlike op_log.
- Response.Wire is nilled before Record marshals the snapshot; snapshots written before P781 still carry a timeline key, ignored on decode.
- scope_key is the single axis List/trim/Clear key on (the saved request item_id, else 'tab:'+tab_id), implemented as a GENERATED ALWAYS AS (COALESCE(item_id, 'tab:' || tab_id)) VIRTUAL column, to avoid two writers (Record and Adopt) needing to agree and to keep the index usable without per-call-shape SQL.
- api_response_history.item_id cascades on delete (the DSN sets _foreign_keys=1 on every connection), so deleting a saved request, or its folder or collection, removes its history in one statement.
- api_response_history.tab_id is deliberately not a foreign key into tabs, because TabsRepo.Save deletes and re-inserts a window's whole tab set on a 1-second debounce firing on every URL keystroke, so ON DELETE CASCADE would erase scratch-tab history.
- Scratch-tab history of both kinds goes when the core removes the tab (`Removed.Tabs`). A lost message is caught at the next launch: after the first start of `kira-data` in a run the core hands the live tab and task ids to `Life.Reconcile`, which deletes rows with item_id NULL whose tab_id is not among them, of the tabs listed at Start only.
- Save as… adopts a scratch tab's history onto the new saved request via ResponseHistoryRepo.Adopt (UPDATE api_response_history SET item_id = ? WHERE item_id IS NULL AND tab_id = ?); scope_key follows because it is generated.
- There is no reverse of Adopt: deleting a saved request cascades its history away and does not orphan it back to the tab, since deletion is already an explicit destructive action.
- An existing installation may carry an inert advanced.engineMemoryCapMb settings row left from before P58f M10 removed the setting; nothing reads it and no migration deletes it, to avoid migration-ordering risk.
- ui_layout's window.bounds leaf is left in place as an inert row after P8's 0002_p8_windows.sql seeds the first windows row from it.
- The git module's incremental-review state lives in a separate SQLite file, review.db, under ${KIRA_SPACE_HOME} (Kira Space's file since P100), because of bulk blob content and TTL purges that should reclaim space without locking the main database.
- review.db is neither created nor opened until the first request needing it, so an instance that never serves a review request never creates the file or starts its reaper.
- review.db has eight tables: review_session (one per repo_id+branch, last_used_at indexed for the reaper), review_file, review_range (1-based inclusive line ranges in the snapshot's coordinates), review_comment (anchored by commit sha and path blob oid), and review_working_file and review_working_range (the uncommitted review, gitreview 0005), review_removed (gitreview 0006), and review_comment_reply (gitreview 0009, cascades with its comment). Sent and resolved comments stay until removed, cleared or purged with their session.
- review_removed keeps reviewed lines that left the current content: a file reverted or deleted, lines deleted, or a snapshot a re-mark replaced. Rows hold the block's text, flate-compressed, in snapshot coordinates, for committed and uncommitted origins. Capture runs before a re-mark overwrites a snapshot (committed `markFileAt`, uncommitted `markWorkingLocked`) and at `review.removed.list` and `ReviewWorking` for records whose current side changed since `removal_checked`. Capture is idempotent. `review.removed.dismiss` clears a row's text and keeps the row, so a dismissed block never returns. Rows cascade with their session.
- review_file has one row per reviewed path with reviewed-at sha, git blob oid, content_kind (text/binary/tooLarge/absent), uncompressed length, and for text the content stored flate-compressed as a BLOB.
- Review sessions are purged after 14 days idle; returning after that starts clean by design, not as an error.
- Incremental review diffs with plain git diff when the last reviewed sha is an ancestor of HEAD (checked via git merge-base --is-ancestor), and then never reads the stored blob.
- After a rebase, squash or amend (last reviewed sha not an ancestor or gone), review writes the stored content to a temp file, resolves current content via cat-file and diffs with git diff --no-index, reusing gitclient's spawn discipline instead of a Go diff algorithm.

- A gRPC request is stored as a protocol value on the existing api_items row, not as a third kind value (P11).
- kind stays structural ('folder' vs. a leaf); protocol says which document shape request_json holds for a leaf: 'http' → model.SavedRequest, 'grpc' → model.SavedGrpcRequest.
- A kind: 'grpc-request' value was rejected because every existing kind === 'request' check across tree/collections/export code would need re-auditing for a third value; with protocol those checks stay as narrow as before.
- api_grpc_history is its own table rather than a widened api_response_history, because the rows differ (gRPC code/code_name/streaming vs HTTP status/redirects) and a nullable-column union would make HTTP-only queries and cap computations reason about rows they never see.
- api_grpc_history shares column names with api_response_history by convention, not via a shared struct or shared repo.
- api_grpc_history uses the same four storage bounds as api_response_history: per-message truncation at 64 KiB (half HTTP's single-payload cap), a 100-stored-message-per-entry elision with a true message_count kept, a 30-per-scope trim, and a global byte budget of 32 MiB (a quarter of HTTP's 128 MiB).
- The 100-message count cap exists because a streaming call's messages have no natural single-payload bound to truncate to, so a count cap does the job a byte cap did for HTTP (D11).
- The gRPC history 32 MiB budget (a quarter of HTTP's) reflects gRPC being a newer, narrower-audience protocol, not that a gRPC call matters less.
- Adopt, the scratch sweep and the generated scope_key for gRPC history are ports of ResponseHistoryRepo's mechanism, unchanged in shape.
- gRPC's response pane has three segments (Messages, Metadata, History) and deliberately has no Raw pane (P11 decision resolving P9 OQ-9).
- No Raw pane for gRPC because its raw view would be HTTP/2 DATA frames of length-prefixed protobuf, a transport debugging tool, while the Messages segment (protojson, exactly what was sent and received) is already the faithful view.
- S3 connections reuse the connections columns like SQS fields mode: host/port unused, database holds the AWS region, username holds the AWS named profile.
- S3 static keys are accepted only in URI mode and stored encrypted in the uri column (P181).
- S3 connection options_json holds two independent overrides: endpoint (non-AWS S3-compatible target such as LocalStack or MinIO) and bucket (scopes the tree to one bucket via HeadBucketCommand instead of ListBucketsCommand, for IAM credentials that cannot s3:ListAllMyBuckets).
- SQLite connections reuse the connections columns: database holds the absolute file path, and host/port/username/password are unused since there is no server or credential.
- Every table in kira.db, and the file itself, is growth-bounded (P23): an audit of the nineteen tables then existing found seventeen already bounded, and two unbounded, each with a count cap but no byte cap, where a column holding arbitrary user text had no ceiling.

| Table | Grows with | Bound |
|---|---|---|
| `schema_version` | nothing | one row |
| `settings`, `ui_layout` | nothing | closed key set; every writer is a hand-listed leaf |
| `connections`, `connection_ddl`, `connection_tree_filters`, `connection_saved_queries`, `connection_mask_rules` | user action | user action; all cascade on connection delete |
| `scripts`, `script_collections` | run file written or edited | file deleted (the row and its saved secrets go; run history stays); a collection row goes when no run names it |
| `secret_values` | save of a secret script param | user clear, param removal, script or collection delete (same tx); one row per saved value |
| `api_collections`, `api_items`, `environments`, `environment_variables`, `api_variables` | user action / import | user action; import capped at 64 MiB upstream |
| `tabs` | open tabs | rewritten per window per save; cascades on window close |
| `windows` | live windows | one row per live window (+1 for session restore) |
| `connection_metadata_cache` | browsing | 4 MiB/row, 200 rows/connection, dropped whole on every reconnect |
| `api_variable_history` | value edits | 20 per variable |
| `connection_filter_history` | filter/sort use | 20 per path, **4,000 per connection**, **4 KiB per row** |
| `api_response_history` | sends | 256 KiB/body, 30/scope, 128 MiB table, orphan sweep at start |
| `api_grpc_history` | calls | 64 KiB/msg, 100 msgs/entry, 30/scope, 32 MiB table, orphan sweep |
| `op_log` | every DB operation | 30 days, 20,000 rows, **64 KiB command + 8 KiB error**, **32 MiB table** |
| the file itself | — | **`auto_vacuum=INCREMENTAL` on new databases + a startup `incremental_vacuum` above 16 MiB of freelist** |
| `kira.db-wal` | one transaction | **`journal_size_limit` = 4 MiB** |
| `logs/` | one file per day | 30 days by mtime (`logging.Sweep`) |

- A new table whose rows are written by machinery needs both a count bound and a byte bound; a table whose rows are written by a person needs a cascade to whatever they created.
- git_clients, git_repo_settings and code_repos were dropped from kira.db by P100's 0026_p100_drop_git_tables.sql; Kira Space's own kira.db carries equivalent tables under its own growth-bound rules.
- OpsRepo.Finish truncates op_log command to 64 KiB and error to 8 KiB, because they were unbounded TEXT and a pasted batch script was stored whole on every re-run.
- op_log Prune has a third pass: a 32 MiB table-wide byte sweep, oldest-first, gated behind an indexed SUM(stored_bytes), in addition to the 20,000-row cap and 30-day retention.
- op_log command truncation is flagged (command_truncated) and disables the Operations panel's Re-run for that row, because Re-run replays command verbatim; error truncation is silent since nothing acts on error.
- connection_filter_history is capped at 20 rows per (connection_id, path) and at historyPerConnectionLimit of 4,000 rows per connection (200 cached paths times 20 rows, matching connection_metadata_cache), evicting by used_at across the whole connection.
- connection_filter_history where_text/order_by_json are silently truncated to 4 KiB per row, because selecting a history entry only populates the filter box for the user to review and never executes it blindly.
- db.go buildDSN sets _auto_vacuum=INCREMENTAL, which takes effect only on a brand-new database and is inert on an existing one, so it needs no version gate; the previous default NONE meant kira.db never shrank after deletes. INCREMENTAL was chosen over FULL because FULL reorganises pages on every commit, a constant cost for a single-writer store that commits on every debounced save.
- repos.Maintenance.Reclaim runs once at startup and runs PRAGMA incremental_vacuum only when the freelist exceeds 16 MiB (half of op_log's table budget).
- Converting an existing kira.db to incremental auto_vacuum is out of scope because there is no installed base; a developer who wants it runs one VACUUM by hand after setting the pragma.
- buildDSN sets journal_size_limit(4194304) so kira.db-wal truncates back to 4 MiB after a commit; 4 MiB equals the default WAL auto-checkpoint interval (1,000 pages at 4 KiB), so a normal WAL is never truncated.
- DataGrip import (internal/datagrip) reads a DataGrip project folder and creates connections only through internal/connections.Service.Create, never using its own or a parallel secret store.
- DataGrip's dataSources.xml and dataSources.local.xml never contain a password, except that a configured-by-url source's JDBC URL can carry user:password@ in its userinfo; the real password lives in IntelliJ PasswordSafe under the service name 'IntelliJ Platform DB — <uuid>' (U+2014 EM DASH).
- DataGrip import supports only the macOS Keychain backend; file-based KEEPASS support was removed.
- DataGrip import refuses by name rather than guessing: Linux (needs libsecret over cgo, which this repo's Go avoids), Windows (app not shipped there), and projects with security.xml PROVIDER=KEEPASS, reported as credential-store-unsupported.
- internal/datagrip.Scan never touches a credential store: it parses both XML files, maps engine (DataGrip's detected DBMS, then driver-ref family, then JDBC URL scheme, first hit wins), and classifies password outlook from file reads, including security.xml PROVIDER.
- Only Apply, run at the user's explicit confirmation, queries the keychain, because macOS raises an authorization prompt per item; scanning first and fetching once at apply time avoids an eight-connection import costing eight avoidable prompts.
- The decrypted DataGrip password exists only inside Apply's call stack, never in the preview, import report, logs or bridge payload; bridge.DataGripService sends only the project path across the bridge.

## Caching

- L1 metadata cache is persisted in `connection_metadata_cache`, survives restart, and has no TTL; staleness is defined by connection epoch (`ConnectionState.Since`), not a clock (P24).
- An L1 payload is fresh if written after the connection was most recently established, otherwise stale; a stale payload is bypassed and re-fetched on its first read per kind, and not re-fetched again for the rest of that connection session.
- The L1 epoch is compared against a per-kind timestamp stored in `payload_json` under the reserved key `fetchedAt`; the `fetched_at` column only orders the 200-row eviction.
- While a connection is not connected no epoch exists, so the L1 cache serves at any age, making the panel instant on launch and letting a SQL console over a cached container offer completion without a live connection.
- Connecting no longer deletes the connection's L1 rows (it did through P23); it moves the epoch so rows are re-read lazily, once each, only for paths a user opens.
- An explicit Refresh still deletes L1 rows: a node's Refresh drops that node's whole row (all four kinds), and a connection's Refresh or Refresh all drops every row for that connection.
- A fourth L1 kind, `columns` (SchemaColumns: every relation in a container with its columns, one round trip), shares the L1 row, keyed on the container (database/schema node); `connection_metadata_cache`'s unique index is (connection_id, path), not including kind.
- `columns` is merged into one row per container rather than one row per relation, because per-relation rows would compete with the tree's `children` rows for the 200-row-per-connection budget on a large schema.
- `columns` follows the same connection-epoch freshness rule as other kinds, is refreshed on explicit Invalidate, and is readable with no live connection because a cache hit is served before the connection is checked.
- The `columns` cache backs SQL console schema-aware completion/diagnostics/hover  automatically when a console or data tab opens over a cached container; the completion layer never opens a connection or fetches on its own.
- L1 freshness is tracked per kind inside the shared row (P24 D3): refreshing a container's `children` does not freshen its `columns`, and vice versa, which is why the per-kind `fetchedAt` map exists.
- L2 result-page cache is an in-memory LRU in the engine, byte-budgeted (default 64 MB, configurable), keyed by hash of {connectionId, path, filter, projection, sort, pageSize, pageToken}, never persisted.
- L2 is invalidated by manual refresh, any local mutation on the same target, and disconnect.
- L3 counts cache maps {connectionId, path, filter} to {count, at} with a 5 min TTL, and is marked stale (shown greyed with a refresh affordance) immediately after any local mutation.
- Counts compute only on explicit user request, never automatically, because they are the most expensive read in the app.
- No speculative fetching: a page loads only in response to a user action (Next/Previous, filter/sort/projection change, Refresh, Count button); background prefetch and automatic count-on-open were removed by user request as unwanted background work, not kept as an opt-out setting.
- The settings Cache pane shows usage, hit rate and a Clear caches action.
- The app keeps a fourth, deliberately unbudgeted cache tier: the page each tab shows, held outside its view (`kira-studio/src/page_store.rs`), released on tab close.
- That tier has no byte budget by decision: evicting a cold tab's page was declined twice, trading RAM for the cached-tab-switch interaction budget (docs/PERF.md §4); ten tabs of large pages means uncapped app memory.
- The follow-up for renderer memory (docs/HISTORY.md v1.1 P5 §8 OQ-2) is surfacing the figure next to the Cache pane's usage, not eviction, and is handed to P7.
- The app caches backend-fetched server state in `kira-query` (never stale by time, no retry, no focus or reconnect fetch).
- API client data (collections tree, saved HTTP/gRPC requests, variables, environments, active environment) is never refetched on a timer, only invalidated.
- Go broadcasts `kira:api:dataChanged` on every API-data mutation (`emitApiData` in bridge/apidata.go) with a batch of {kind, ...scope} changes; the app invalidates the matching queries so every window refetches.
- An answer nothing reads is dropped after 5 minutes (`Keep::Idle`). `Keep::WhileOpen` is only for keys with few values, whose use removes them.
- Kira-owned data is invalidated by the write that changes it. Data Kira does not own and cannot observe (CLI tool and agent usage, docker, git branch and rebase previews, stream partition list) is read again by its view.
- The shared cookie jar is stdlib `net/http/cookiejar` with `golang.org/x/net/publicsuffix.List`; in-memory, process-wide, never persisted. Clear swaps in a fresh jar (stdlib has no Clear); incognito sends use a throwaway jar. Kira never lists or deletes single cookies.

## File service (P700)

- `internal/fileservice` (module root, leaf: stdlib, renameio, fswatch) is the one file seam. A `Service` is a `Policy{Root, Symlinks: Contain|Refuse, PlainOnly, Private, MaxRead, Existing}` plus the resolved root; it holds no fd (a rooted call opens `os.Root` and closes it before return).
- Rooted Services take clean relative slash names; `Host()` and `HostPrivate()` (0600/0700) are host-wide and take absolute names, symlinks followed. Untrusted names (agent, UI, import archive, shared config repo) go through a rooted Service; user-picked paths, repo roots, `.git` internals and Kira's own files use host-wide.
- Rules (the package doc comment is the source): names; `Contain` (EvalSymlinks inside the root, then `os.Root` so a swapped link cannot escape); `Refuse` (Lstat walk, a symlink is `ErrUnsafe`, `O_NOFOLLOW|O_NONBLOCK` open with `SameFile`); `PlainOnly` (hard links and special files refused); atomic write (renameio temp in the target dir, file fsync, rename, parent dir fsync; `Exclusive` hard-links the temp to the name instead, so create-if-absent has no race and backup names never clobber); perms (0644/0755, `Private` 0600/0700, `Perm`, `Static`, `KeepPerm`); read and walk caps; errors are `*fs.PathError` with a `*PolicyError` sentinel (`ErrInvalidPath`, `ErrEscapes`, `ErrUnsafe`, `ErrTooLarge`, `ErrTooManyFiles`, `ErrConflict`); `Rename` (same Service, `NoReplace`); verified `Copy`; `Watch` over fswatch.
- Cost: one extra dir fsync per write, one `openat` per rooted call. Roots are not cached.
- `internal/pathsafe`, `internal/fsmove`, `configfs.WriteAtomic` and `ReadCapped`, `codeworkspace/paths.go` are folded into the service and deleted.
- Guard G8 (`internal/conventiontest`, folds G4): non-test files under `apps/` and `internal/` may not call the `os` file functions, `filepath.Walk`, `WalkDir`, `EvalSymlinks` or `Glob`, nor import `io/ioutil`, `renameio` or `internal/fswatch`. Allowlist, each entry with a reason, stale entries fail: the service and fswatch, agent harnesses and sandboxes, app-home bootstrap (`logging`, `filelock`), the updater, build-time tools, test tooling, and host probes (kubeconfig, editors, shells, docker endpoint, `/proc`).
- Behaviour notes: host-wide Services refuse relative names. Modes match the pre-service code: a write replaces the mode with `Perm` (as `renameio.WriteFile` did); `KeepPerm` only where the old code kept it (codeworkspace edit, collection export). Dirs that were 0700 use `HostPrivate`; the rest keep 0755.

## File watching (P699)

- `apps/kira-space/internal/filesearch` is the one file-search seam: `Search(ctx, *fileservice.Service, Request, onFile)` (content, RE2, `errgroup` workers, streamed unordered per file) and `Find(ctx, *fileservice.Service, query)` (base names, NFC and case folded). Contract in task-files.md "File search service".
- `internal/fswatch` (module root, leaf package) is the one watch seam; only it imports fsnotify or fsevents (guard G7, test files included). Consumers watch through `fileservice.Service.Watch` (aliases `Event`, `Op`, `Watcher`, `Debouncer`); only `fileservice` imports fswatch (G8). Consumers: gitclient repo watcher, ade folder watch, ade task watch, configfs `WatchDir`.
- Backends: FSEvents (darwin with cgo, one stream per `Watcher`, `FileEvents | WatchRoot`, device 0) and fsnotify (everywhere else and cgo off). The fsnotify backend compiles on every platform so a macOS test binary runs the contract suite on both.
- `Watch(Options{Roots, MaxDepth, SkipDir, Latency})`. Roots must be existing dirs; they resolve symlinks for the backend, events keep the caller's spelling (Clean, NFC; case-insensitive root match on darwin). Nested roots attribute to the deepest.
- A dir is decided once (depth within MaxDepth, ancestors watched, SkipDir false) at the initial walk, on a dir Create or Rename, and lazily for unknown ancestors; the verdict lasts until Create, Remove, Rename or Rescan on it. An event is delivered iff its path is a root or its parent is a root or watched dir.
- Event: `Path`, `Op` (hint: Create, Write, Remove, Rename, Meta; FSEvents coalesces), `Dir`, `Rescan`. A new dir delivers one event for itself; files made before the backend watched it may raise none, so consumers walk it.
- Dropped events (fsnotify overflow; FSEvents MustScanSubDirs, KernelDropped, UserDropped, RootChanged, Mount, Unmount; a full output buffer of 1024) become one `Rescan`, sent after the scope forgets verdicts and re-walks. The watcher goroutine never blocks on output.
- One goroutine per watcher reads the backend. `Close` is idempotent and safe from any goroutine; FSEvents keeps the drain-then-stop-then-join order so the C callback cannot park on a stopped reader.
- One stream per watcher, no sharing: expected load is about 50 streams (repos, folders, tasks with a live grant, config modules); macOS refuses only over 4096 paths per stream and field reports of stream failure start at hundreds to thousands. Revisit on a Mac-observed `Start` failure.
- `fswatch.Debouncer` (trailing quiet, optional max wait, `Stop` waits for the in-flight call) backs the folder watch (500 ms), task watch (300 ms, 2 s max) and configfs (200 ms). The git watcher keeps its own leading 200 ms window.
- The folder watch uses FSEvents latency 1 s. The kqueue fd cost (one fd per file) applies only to the non-cgo darwin fallback.

