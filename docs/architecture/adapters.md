# Adapters

Database adapter contract and per-engine facts.

## Adapter contract

- Each database/queue/storage engine is one package under apps/kira-space/internal/adapters/ (postgres, mysqlfamily shared by mariadb/mysql, sqlite, clickhouse, mongo, redis, sqs, s3, kafka) implementing the Adapter interface in adapter.go.
- The Go Caps struct (adapters/caps.go) declares what each engine can do; its field order is kept identical to the TypeScript Caps type in packages/shared/caps.ts so the two can be diffed against each other.
- KeyBrowser cap is true only for redis and s3: their top-level container's key/object space is unbounded and nested, so the project tree treats it as a leaf and the UI reaches it through a dedicated Browse tab.
- The UI must read only Caps, never a connection.kind check, to decide what to show.
- registry.go's loaders map is a plain constructor table where each adapter package registers its constructor from its own init(); it is not a lazy-import map, because Go links every adapter into the binary so no per-engine baseline-memory concern remains.
- The nativeKinds map is gone; every connection kind routes through the loaders registry.
- Console results are capped: adapters.DefaultConsoleCap is 10,000 rows and 56 MiB of held cell text, shared by every statement of a batch via adapters.RemainingCap; an exhausted budget admits one row, then reports truncated. The cap is sized so a full batch fits the data-frame response limit.
- model.ConsoleRequest.Cap (Go callers only, never on the renderer wire) lowers the console cap, and adapters.ConsoleCapFor clamps anything above the default.
- An engine checks the cap after Next() and before appending, so PagePosition.Truncated means at least one more row existed and an exactly-cap result reports false.
- has_more stays false for console pages because no continuation exists; truncation is signaled by the truncated field on PagePosition (wire and TS).
- Console transaction state (decision 8): a console batch reports whether the pinned session holds an open transaction, in `ExecuteResponse.transaction` and, for a failed batch, `details.inTransaction` (`OpCtx.SetTransaction`, set after the batch on success and failure). Postgres reads the protocol `TxStatus`, MariaDB `@@in_transaction`, SQLite probes with `BEGIN` (modernc exposes no `sqlite3_get_autocommit`; a probe that starts one is rolled back at once). MySQL 8.4 reports none, so the renderer (`views/console/transaction.ts`) reads the statements: DDL, `CHECK TABLE`, `RESET`, `LOCK` and the like commit implicitly even when they fail later, but not when the parser rejects them (`details.sqlErrno` 1064); `autocommit=0` is modelled and the close restores `autocommit=1`; XA ends with `XA END` and `XA ROLLBACK`; `CALL` counts as open. A run that finishes after its tab closed is tracked and rolled back too.
- MySQL/MariaDB console `DELIMITER` (P636): the renderer splitter (`sqlSplit.ts`, option `delimiterDirective`) consumes it, as the `mysql` client does; the server never sees it (`DELIMITER //` sent raw is `E_QUERY`). Directive lines yield no statement, so `statementIndex` indexes the split list. Comment-only fragments are not sent (ER_EMPTY_QUERY 1065); executable `/*! */` and `/*M! */` comments are. Format keeps directive lines and each statement's own terminator.
- Early close at the console cap: SQLite and MongoDB stop for real (rows.Close resets the statement, cursor.Close kills the server cursor); ClickHouse streams uncompressed (`DisableCompression`: the server buffers a gzip body, so a late-emitting read would never reach the cap), closes the HTTP body at the cap, sends cancel_http_readonly_queries_on_client_close where allowed, and always sends `KILL QUERY ... SYNC` (the server notices a closed socket only on its next write, so a late-emitting query keeps running).
- PostgreSQL and MySQL/MariaDB drain remaining rows off the wire without allocating them after the cap, so memory is bounded but server and network time are not.
- A CancelRequest after the cap was declined aborts the BEGIN READ ONLY wrap and fails later statements in the batch.
- Redis console rewrites KEYS, HGETALL/HKEYS/HVALS, SMEMBERS, LRANGE, ZRANGE/ZREVRANGE, ZRANGEBYSCORE/ZRANGEBYLEX and XRANGE/XREVRANGE into bounded forms (SCAN/HSCAN/SSCAN loops, clamped ranges, LIMIT/COUNT) in redis/consolebound.go, keeping the reply shape.
- The renderer shows a banner on a truncated console page, and queryplan refuses a truncated page as an incomplete plan; the console shows that as too large to display.
- A Chunk carries an optional sorted binary row list whose cells hold standard base64 of bytes that were not valid UTF-8 (page.BytesCell).
- Kafka keys, values and header values use the binary mechanism instead of a replacement-character string; a non-UTF-8 header value becomes {"base64":"…"} in the headers JSON.
- SQS bodies go through the binary helper but it never fires, because SQS rejects a body outside its Unicode set at SendMessage and binary attributes are already base64 in the headers cell.
- The stream view marks a binary cell with a base64 badge; copy and search use the base64 text.

### Per-database mapping

| DB | Tree levels | Default view | Pagination | Exact count | EXPLAIN form (P18) | Cancel mechanism |
|---|---|---|---|---|---|---|
| PostgreSQL | database → schema → tables (ungrouped), views/matviews/functions/sequences grouped into per-kind folders | tabular | keyset on PK, else `LIMIT/OFFSET` | yes | `EXPLAIN (FORMAT JSON, COSTS TRUE, VERBOSE FALSE, SETTINGS FALSE, BUFFERS FALSE) <sql>` — nested `Plans[]` tree | `pg_cancel_backend(pid)` on a side connection |
| MariaDB | database → tables (ungrouped), views/routines grouped into per-kind folders (routines labelled "Routines") | tabular | keyset on PK, else `LIMIT/OFFSET` | yes | `EXPLAIN FORMAT=JSON <sql>` — `nested_loop[]`/`read_sorted_file`/`filesort` wrappers, scalar `cost` (**a different JSON schema than MySQL's own**, despite the identical statement — F13) | `KILL QUERY <threadId>` on a side connection |
| MySQL | database → tables (ungrouped), views/routines grouped into per-kind folders (routines labelled "Routines"); no sequences (MySQL has no SEQUENCE engine) | tabular | keyset on PK, else `LIMIT/OFFSET` | yes | `EXPLAIN FORMAT=JSON <sql>` — `query_block.table`/`nested_loop`, `cost_info.query_cost` | `KILL QUERY <threadId>` on a side connection |
| SQLite | one `database` node per `PRAGMA database_list` entry (in practice always exactly `main`) → tables (ungrouped), views grouped into a folder; no sequences or routines (SQLite has neither) | tabular | keyset on PK, else a unique index, else the table's own implicit `rowid` (never mutation identity); `LIMIT/OFFSET` only for a view or a text-sorted request | yes (`count(*)` measured at ~9 ms/1M rows) | `EXPLAIN QUERY PLAN <sql>` — N rows × `(id, parent, notused, detail)`, **no cost and no row estimate at all** | `modernc.org/sqlite`'s real `sqlite3_interrupt`, reached by cancelling an adapter-owned per-op `context.Context` on that op's own dedicated `*sql.Conn` (Go-native as of P58b M6.3 — the Node adapter had no such mechanism at all) |
| ClickHouse | one node per `system.databases` row → tables (ungrouped), views/materialized views grouped into per-kind folders; no sequences or routines (ClickHouse has neither); `system` is kept, not hidden | tabular | `LIMIT/OFFSET` only — a MergeTree `PRIMARY KEY` is a sparse index, with no unique row key to build a keyset cursor on | yes (`count()` reads part metadata) | **two statements, one call:** `EXPLAIN PLAN json = 1, indexes = 1, description = 1 <sql>` (index selectivity, no cost) then `EXPLAIN ESTIMATE <sql>` (the only row-count figure) | `KILL QUERY WHERE query_id = '<id>' SYNC` on a second HTTP request (the client's own connection pool already has one free) |
| MongoDB | database → collections (ungrouped, indexes shown in the definition view) | documents | `_id` keyset, `skip/limit` fallback | `countDocuments` (slow) / `estimatedDocumentCount` | — (P18's SPEC row is the five SQL dialects only) | `$currentOp` + `killOp` on the *same* client the adapter already holds (never a side connection) |
| Redis | db index (a leaf — its key namespace is unbounded, browsed in a Browse tab) | key/value | `SCAN` cursor (never `KEYS`) | `DBSIZE` only (approx per-prefix) | — | a permanent, honest `false` — go-redis's blocking commands override the caller's context for the wait itself, so `CheckCancelled` between bounded `SCAN`-family rounds is the entire cancellation surface (`caps.cancel` stays `true`, since that surface is genuinely effective) |
| Kafka | cluster → topics (ungrouped), consumer groups (folder) | stream | offset window per partition | end-offset − begin-offset | — | none server-side — Kafka's protocol has no cancel operation at all, so the op's own `context.Context`, passed directly to every `kadm`/`kgo` call, is the entire mechanism; `caps.cancel` stays `true` since that surface is genuinely effective |
| SQS | region → queues | stream | receive batches | `ApproximateNumberOfMessages` | — | none server-side — the op's own `context.Context`, passed directly to every AWS SDK call (never a detached context), is the entire mechanism; `caps.cancel` stays `true` since that is genuinely effective |
| S3 | account → buckets (a leaf — a bucket's prefix/object space is unbounded, browsed in a Browse tab) | key/value (object browser) | `ListObjectsV2` continuation token | **per-object** exact field-row count via `HeadObject` (not a bucket-wide key count — S3 has no cheap exact answer to "how many keys total") | — | none server-side — same as SQS, the op's own `context.Context` on every SDK call; also load-bearing for `DownloadObject`'s temp-file cleanup ordering |

- SQS reads are never automatic: the stream view has an explicit Poll button with a visible warning, and nothing is fetched on tab open, on refresh, or on a timer.
- SQS has no peek API: every ReceiveMessage raises ApproximateReceiveCount and makes messages invisible to real consumers for the visibility timeout, and a message past the redrive policy's maxReceiveCount moves to its dead-letter queue.
- A read-only SQS connection hides messages for a user-set time (1 s to 12 h, default 1 s) instead of the queue's timeout; 1 s is the smallest because the SDK omits VisibilityTimeout: 0 from the request.
- The SQS hide time is per tab (StreamTabState.sqsVisibilityTimeoutSeconds), set in the toolbar, and sent as {"visibilityTimeoutSeconds":N} in the read request's filter with no wire change.
- The SQS adapter rejects a malformed or out-of-range filter before touching the connection, and the ops log command shows the applied value as ReceiveMessage <url> VisibilityTimeout=N.
- Stop cannot unhide messages early on a read-only SQS poll, because it keeps no receipt handles and ChangeMessageVisibility is a write call a least-privilege principal may lack.
- A read-only SQS poll dedupes by MessageId across the receives of one poll and stores no receipt handles.
- The warning on a read-only SQS connection states the hide trade-off (longer avoids a repeat in one poll but keeps messages from consumers that long; shorter can end a poll early) and that each poll raises the receive count.
- The first SQS Poll per tab and per hide time asks for confirmation naming the hide time and the dead-letter threshold (StreamPage.max_receive_count, else the queue's RedrivePolicy) or its absence; acknowledgement is in-memory (rt.receiveAcknowledged).
- Writable SQS connections ignore the filter value, keep the queue's own visibility timeout, and keep receipt handles for Delete.
- SQS authentication is by named AWS profile; static keys are accepted only in URI mode.
- Cancellation is always forwarded to the server, never just "stop showing the result"; if a driver cannot cancel, the capability is absent and the stop button says so.
- Every adapter maps its driver's errors to the closed ErrorCode set via New/CodeOf in apps/kira-space/internal/adapters/errors.go, preserving the driver's message verbatim (Adapter rule 4).
- errors.go holds shared adapter guards: Unsupported/NoQueryConsole (E_UNSUPPORTED stubs), AssertWritable (read-only refusal opening Mutate), CheckNotStarted/CheckCancelled (cancellation checks against the op's context), and RequireConnected[T] (guard that Connect ran).
- sqltext.go holds shared driver-agnostic SQL text/planning glue for SQL adapters' read.go: projection resolution, keyset-eligibility rule with per-dialect tiebreaker, page-token encode/decode, WhereClause/ParseCountValue, and the keyset pipeline (AssertKeysetSupported, ResolveFetchColumns, BuildScanOrderBy, BuildKeysetPosition) used by postgres/mysqlfamily/sqlite.
- sqlmutate.go holds shared mutation guards (OrderedOps, AssertColumnsKnown, AssertAffectedExactlyOne, AssertKeyIsPrimaryKey) and a generic row-op-to-SQL renderer (ValueRenderer, LiteralRenderer/NewParamRenderer, RenderRowOp) shared by postgres/mysqlfamily/sqlite apart from dialect placeholder and qualified-name format.
- abort.go's RunWithAbortRace[T] is the single abort/settle race used by every adapter with a callback-style or detached-context driver (postgres, mysqlfamily).

## Per-engine adapter facts

### PostgreSQL / MariaDB / MySQL

- PostgreSQL, MariaDB and MySQL adapters are full read/write SQL adapters using keyset pagination on the primary key (falling back to LIMIT/OFFSET) and cancellation on a side connection (pg_cancel_backend for Postgres, KILL QUERY for MySQL family).
- PostgreSQL is Go-native (apps/kira-space/internal/adapters/postgres/, pgx/v5) and served in-process by adapterhost.Router through the loaders registry; no Node engine child exists any more (deleted P58f).
- The Go Postgres port keeps keyset-on-PK pagination and pg_cancel_backend on a side connection using the tracked backend pid; only the hosting process and query-context handling changed.
- In the Postgres adapter, never pass the caller-side op cancellation context.Context to pgx's Query/Exec, because pgx honours context cancellation and races its own cancel request against the explicit pg_cancel_backend call; use adapters.RunWithAbortRace (internal/adapters/abort.go).
- Postgres declarative partitions list as children of their partitioned parent (`pg_inherits`, `relispartition`), not at schema level. A partition path uses its own schema.
- MariaDB and MySQL are Go-native (apps/kira-space/internal/adapters/mysqlfamily/, github.com/go-sql-driver/mysql); mysqlfamily/ holds the single Adapter implementation, while mariadb/ and mysql/ each hold only their own Profile (server label, ApplyEngineOptions).
- In mysqlfamily, never pass the op's own context to the driver, because cancelling the context passed to QueryContext/ExecContext closes the underlying connection outright (driver: bad connection on the next statement); use adapters.RunWithAbortRace with a background context and an explicit KILL QUERY <threadId> on a side connection (query.go).
- The Go MySQL-family adapter lost the query console's "N row(s) affected" status text (a generic "OK" shows instead), because go-sql-driver/mysql's QueryContext path, which the console's multi-statement runner needs, has no RowsAffected().
- allowPublicKeyRetrieval has no equivalent in the Go MySQL-family adapter: go-sql-driver/mysql unconditionally requests the server's RSA public key over plaintext when caching_sha2_password needs one and TLS is off, with no option to refuse.

### SQLite (P35; Go-native as of P58b M6.3)

- The SQLite adapter is Go-native as of P58b M6.3, at apps/kira-space/internal/adapters/sqlite/, using modernc.org/sqlite (pure Go, cgo-free), the same driver that backs the app's own storage.
- The Go SQLite adapter reports caps.cancel true; the old Node adapter reported false because node:sqlite (Bun 1.4+/Node 22.5+ builtin) had no sqlite3_interrupt and a synchronous API that blocked the event loop so an abort could not be delivered.
- Go SQLite cancels by cancelling an adapter-owned per-op context.Context on that op's own dedicated *sql.Conn (one connection per op, not a pinned shared one), reaching sqlite3_interrupt; Postgres/MariaDB/MySQL instead cancel through a side connection.
- SQLite keyset pagination falls back through primary key, then unique index, then the table's implicit rowid (never surfaced as mutation identity), before degrading to LIMIT/OFFSET; unchanged from the Node design.
- The modernc.org/sqlite driver's rows.Next() unconditionally re-parses TEXT into a Go time.Time when the column's declared type is DATE/DATETIME/TIMESTAMP and the text parses as a recognised time layout; no DSN option disables it.
- The SQLite adapter's readPage (data grid path) avoids the time coercion by wrapping every selected column in CASE WHEN typeof(col) = 'text' THEN col || '' ELSE col END, since SQLite reports no declared type for a CASE expression; other storage classes are untouched.
- The SQLite query console cannot apply the CASE rewrite because it runs the user's raw SQL, so a console SELECT of a DATE/DATETIME/TIMESTAMP column reformats the value to strftime('%Y-%m-%d %H:%M:%f') text instead of passing the original bytes through; this is a documented capability trade.

### ClickHouse (P36; Go-native as of P58b M6.4)

- The ClickHouse adapter is Go-native (since P58b M6.4), at apps/kira-space/internal/adapters/clickhouse/, using plain net/http; it was the last of the five SQL-family kinds migrated to Go.
- The Go ClickHouse adapter has no driver dependency: a hand-rolled HTTP client POSTs the statement text and reads the JSONCompactStringsEachRowWithNamesAndTypes format line by line (names row, types row, then one JSON array of strings or the ᴺᵁᴸᴸ sentinel per data row).
- No Go-side type system is needed for ClickHouse because its own text rendering already covers exotic types (Decimal128, UUID, Array/Tuple/Map, Enum8, big UInt64/Int64) the way the cell editor needs.
- ClickHouse catalog `FORMAT JSON` decode (`RunCatalogQuery`) re-quotes bare numbers, since 64-bit ints arrive unquoted (exact digits kept); the adapter sends no output settings that a restricted profile must allow.
- ClickHouse adapter settings travel as URL query parameters on every request, besides database=<db> (no persistent client-level session over stateless HTTP). Connect reads `getSetting('readonly')` and `buildURL` follows it: `0` sends settings and per-request `readonly=2` on read-only handles; `2` sends settings but never `readonly`; `1` sends no settings at all (no engine timeout, no cancel-on-close; the adapter's app timer, a ctx deadline plus `KILL QUERY ... SYNC`, enforces the statement timeout; date format and UUID display follow the profile).
- Every ClickHouse statement is fully qualified with `db`.`table` because ClickHouse's HTTP interface has no per-request database override.
- For ClickHouse, canUpdate and canDelete are permanently false (caps.go) because a MergeTree PRIMARY KEY is a sparse index over parts, not a unique row key, so no addressable row exists for UPDATE/DELETE.
- The grid's '− row' button and inline cell editing are disabled for ClickHouse connections, with a tooltip naming the reason.
- ClickHouse query cancellation uses KILL QUERY WHERE query_id = '<id>' SYNC on a second HTTP request (net/http's connection pool, sized to always have one free), because the server keeps executing a query after the original socket closes.

### Kafka (Go-native as of P58e M9.3)

- The Kafka adapter is Go-native (apps/kira-space/internal/adapters/kafka/), built on github.com/twmb/franz-go and franz-go/pkg/kadm; it was the tenth and last of ten kinds to go Go-native (P58e M9.3).
- Checkpoint C2 (P58 zero-traffic proof) was recorded with the Kafka flip: a full manual pass across all ten kinds plus cancel/settings-save/cache-clear left the Node engine child's connection-count metric at zero.
- franz-go replaces the old TypeScript driver's ABI-specific compiled binding with a pure-Go client, so there is no compiled binding, ABI, rebuild step, or packaged-bundle native-module gap.
- The Kafka adapter never joins a consumer group for a read-only browse; it uses kgo.ConsumePartitions to assign partitions directly at explicit start offsets, never subscribe() or kgo.ConsumerGroup.
- The browse client is fresh and ephemeral per read, never the adapter's long-lived admin-and-produce client, because start offsets are a construction-time option.
- End-of-log detection in Kafka browse is a per-fetch HighWatermark comparison captured from the fetch that delivered the last record (not a follow-up peek poll), with a fixed-count empty-poll counter as a second independent terminator.
- Kafka key, value and header bytes that are not valid UTF-8 are base64-encoded and flagged in the chunk's binary row list, never passed through strings.ToValidUTF8.
- A topic's Configuration section has real rows via kadm.DescribeTopicConfigs, and ConnectInfo.details.cluster reports a real cluster id via kadm.Metadata.
- The group definition's CLASSIC-vs-KIP-848 type row was dropped because kadm has no source for it; partitionAssignor merges into a protocol row that already carries the same value.
- Idempotent producing is explicitly disabled with kgo.DisableIdempotentWrite() to match the old driver's default and avoid an InitProducerId hang on a single-broker cluster whose transaction-log replication factor is Kafka's default of 3.
- The Kafka produce command-preview reads 'ProduceSync <topic> key=<key>' (key=<none> when the key is null), matching the real kgo.ProduceSync call (produce.go's preview).
- Kafka cancellation has no server-side kill because the protocol has none, so the op's own context.Context on every kadm/kgo call is the entire mechanism.
- kgo.Client.PollRecords returns Fetches, not an error; a cancelled context surfaces as an injected fake fetch carrying ctx.Err() (Fetches.Err()), so the browse loop must check that explicitly.
- For Kafka, canDelete is permanently false because a topic's log is immutable, so no per-message delete or update exists at the protocol level, only retention/compaction.

### SQS (Go-native as of P58d M8.2)

- The SQS adapter is Go-native as of P58d M8.2, in apps/kira-space/internal/adapters/sqs/, using aws-sdk-go-v2/service/sqs; it is the eighth of ten kinds P58 migrates to Go.
- The SQS adapter sets caps.pagination = 'batch': every poll is an independent, non-resumable ReceiveMessage call with no addressable position, so the stream view never auto-loads and only an explicit Poll button polls.
- In the SQS adapter, canDelete is a real per-item removal via the message's receipt handle, kept adapter-local and in-memory and never round-tripped over the wire, because a receipt handle is only valid for the message it names, on the session that received it.
- The Go SQS port needs an explicit mutex plus a FIFO eviction queue for receipt handles, because the JavaScript original relied on single-threadedness and Map insertion order.
- The SQS adapter has no canUpdate, because a delivered message can't be edited in place, only replaced by delete + resend.
- A read-only SQS connection's poll hides messages only for its chosen time and keeps no receipt handles.
- fetchQueueAttributes reads VisibilityTimeout and RedrivePolicy in one GetQueueAttributes call; maxReceiveCount comes from the redrive JSON.
- Neither the SQS nor the S3 adapter has a server-side kill mechanism; both pass the op's own context.Context directly to every AWS SDK call instead of using adapters.RunWithAbortRace, since a cancelled context aborts an in-flight request through the SDK, confirmed against LocalStack.
- Never use the shared adapters.RunWithAbortRace helper in the SQS and S3 adapters, because a cancelled ReceiveMessage would still complete and hide messages via VisibilityTimeout, and a cancelled DownloadObject would keep writing its temp file after the caller's cleanup ran.
- Build the SQS headers cell with a hand-written encoder over MessageAttributeValue, never a plain json.Marshal of the SDK struct, because that emits every absent field (BinaryValue, StringListValues, ...) as explicit null, which the JavaScript original's JSON.stringify(message.MessageAttributes ?? {}) never produced.
- A nonexistent named AWS profile now fails at connect time, because config.LoadDefaultConfig returns config.SharedConfigProfileNotExistError directly, rather than at first use; the Test button thus reports it sooner.

### S3 (Go-native as of P58d M8.3)

- The S3 adapter is Go-native (apps/kira-space/internal/adapters/s3/, aws-sdk-go-v2/service/s3).
- S3 is the only engine with caps.fileTransfer: items are whole files streamed to/from a local path via a native OS dialog (downloadObject), not a value the mutation-preview model can show inline.
- fileTransfer is orthogonal to the three write flags: Download reads regardless of a connection's read-only flag, while Upload is gated on fileTransfer && canInsert together.
- S3 sets caps.keyBrowser = true (P41) because a bucket's prefix/object space has no fixed size and can nest arbitrarily deep; the bucket node in s3/catalog.go is hasChildren: false, and /-delimited prefix/object navigation happens in a Browse tab (SPEC.md §8.18).
- S3 object node paths carry the full bucket-relative key on their own object segment, nested under every ancestor prefix segment (e.g. bucket:b/prefix:reports/object:reports%2Fnote.txt), not a bare local filename.
- DownloadObject writes through the file service: a hidden sibling temp file, renamed on success and discarded on any failure or cancellation. Missing destination parents are created.
- DownloadObject's temp-file cleanup is safe only because the copy runs on the caller's own goroutine, with the op's own context passed directly into io.Copy via the SDK call (no detached context, as SQS does), so cancelled-download cleanup never races a background writer left by RunWithAbortRace.
- PutObject's insert path detects a collision structurally on *types.NotFound rather than a mapped error code, a narrowing from the original TypeScript which treated any query-level error as probably not found and proceeded.
- S3 object metadata keys come back lowercased from HeadObject/GetObject regardless of the case sent (real S3/LocalStack x-amz-meta-* behavior), not a casing bug in the adapter.
- RabbitMQ was dropped from v1's scope (P58 findings) before being ported to Go, because it was Node-served-only via an HTTP-management-API adapter with no AMQP client; connectionKindSchema/nodeKindSchema no longer carry rabbitmq/exchange.

### MongoDB / Redis (P9/P41; Go-native as of P58c M7.3/M7.4)

- The MongoDB and Redis adapters are Go-native as of P58c, located in apps/kira-space/internal/adapters/mongo/ and .../redis/.
- The MongoDB adapter paginates by _id keyset, falling back to skip/limit.
- MongoDB cancellation uses $currentOp plus killOp on the same client the adapter already holds, never a side connection, because $currentOp's default allUsers: false only matches the polling connection's own authenticated user.
- The Redis adapter paginates with SCAN cursors (never KEYS) and gets exact per-key counts via O(1) type-length commands.
- Redis Cancel is permanently false because go-redis's blocking commands override the caller's context for the wait; CheckCancelled between bounded SCAN-family rounds is the whole cancellation surface, and caps.cancel stays true since that is effective.
- mongo/literal.go, the JSON5-lite tokenizer/BSON-constructor parser used by every Mongo filter/document/console surface, was written and unit-tested alone first (P58 D11), without driver or container.
- IDText (a document's _id as canonical extended JSON text, used for the ids column, Copy _id and page tokens) and literal.go's parser must form a closed loop: whatever IDText emits, the parser must accept back via mutate.go's parseIdKey (bare value) and a filter box (wrapped as {_id: ...}).
- bson.MarshalExtJSON/UnmarshalExtJSON cannot encode or decode a bare top-level scalar, only a document, so both directions need the value wrapped in a one-field document first.
- Redis is a caps.keyBrowser = true engine (P41, alongside S3); redis/catalog.go's database node is hasChildren: false because a db index's key namespace is unbounded, and :-split namespace/key navigation happens in a Browse tab (SPEC.md §8.18).
- Redis's DbConnectionSet is a mysql-family-style LRU with an 8-entry cap, keyed by db index rather than database name.
- go-redis Protocol: 2 is pinned explicitly because the RESP3 default changes HGETALL/CONFIG GET and console generic dispatch replies from a flat array to a map.
- The Redis console runs bounded forms only of commands that can return unbounded replies; other commands (SUNION, SINTER, SDIFF, EVAL/FCALL, module commands, GET of a huge string) are read whole by go-redis before the page cap applies.

### `sslmode` semantics per engine (P21 round 1)

- Options["sslmode"] is the app's own vocabulary layered over five different native TLS conventions, so the same string means different things depending on the engine.
- Postgres and MySQL/MariaDB follow their native client convention (libpq / MySQL --ssl-mode): require/prefer encrypt without verifying the server certificate, verify-full verifies; this asymmetry is kept on purpose.
- For Redis, MongoDB and Kafka, sslmode is the app's own invented option with no native precedent, so require/prefer/verify-full all verify the server certificate; verify-none (or insecure) is the escape hatch for a non-verifying connection.
- sslmode disable and an absent sslmode option mean plaintext for every engine.
- A rediss:// URI implies verify-full even with no sslmode option set, matching the standard meaning of that scheme.
- For mysql:// and mariadb:// URIs only the sslmode query parameter is parsed; any other query parameter is dropped with a warn log instead of being forwarded, because go-sql-driver's Params field executes as a literal SET k = v statement at connect time.
- adapters.ParseSSLMode reads Options["sslmode"], applies the empty/disable convention, and fails loudly on a value outside the adapter's accepted set; each adapter keeps its own tls.Config construction.
- Kafka accepts verify-none and insecure, using kgo.DialTLSConfig with InsecureSkipVerify set from those values, matching Redis; previously it rejected them, making brokers with self-signed or internal-CA certificates unreachable.
- ClickHouse's resolveTarget maps sslmode prefer to https, same as require/verify-full, because ClickHouse has no plaintext-with-opportunistic-upgrade transport.
- Postgres verify-ca maps to InsecureSkipVerify true plus a VerifyPeerCertificate that chains against the system roots without checking the hostname; it was previously rejected even in URI mode.
- libpq's sslmode allow is intentionally unimplemented, because the app resolves TLS config once before any connection attempt with no retry-on-refusal path; real support would need a connection-flow change.

