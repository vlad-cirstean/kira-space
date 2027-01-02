# Overview

Stack, toolchain and dependency choices, cross-cutting invariants, id scheme.

## Stack

- The desktop app is the GPUI app (`apps/kira-space-gpui`, Rust), targeting macOS 26+ on arm64 only. Its
  backend is Rust and in-process; database tools, the API client and the database MCP server run in the Go data program
  (`apps/kira-space/cmd/kira-data`, [`data-program.md`](data-program.md)) as a child process. Crates, start, slices and
  state: [`gpui-ui.md`](gpui-ui.md). The backend seam: [`gpui-backend.md`](gpui-backend.md).
- The app draws its own title bar under the system's window controls (`appears_transparent`, `kira-app/src/window.rs`).
- On macOS 26 AppKit picks window chrome by the executable's linked-SDK field. The SDK is the building machine's Xcode; CI and release run on `macos-26`, so both link SDK 26.
- The phone app (`apps/kira-space/frontend/mobile`, `mobile.md`) is the only web UI: Vue 3 with `<script setup>`, Vite, Tailwind v4, Pinia, TanStack Query and VueUse. `build:mobile` writes `frontend/dist-mobile`, which `frontend/mobileassets.go` embeds.
- TypeScript is pinned to 6.0.3 (latest 6.x) on purpose: TS 7.0.2 is stable but ships no stable programmatic compiler API (its `exports` expose the API only under `./unstable/*`), and vue-tsc 3.3.14 (typecheck:mobile) still consumes the TS 6 API in-process.
- The tsgo binary from @typescript/native-preview (used by typecheck:tests and typecheck:unit) is a separate tool already at latest upstream; the plan is to converge on one toolchain once TS 7.1 ships and vue-tsc adopts it.
- Bun is package manager, script runner and test runner for tooling only; every adapter is native Go, so nothing at runtime depends on Bun.

## Theme and styling

- `packages/theme/src/tokens.css` is the only colour source. The phone reads it through Tailwind; `kira-ui/build.rs` generates the desktop's token constants from it, so a missing name fails the build.
- Identity colour has one module per UI: `packages/theme/src/colour.ts` (phone) and `kira-core/src/view/hue.rs` (desktop). A colour change is one edit in `tokens.css`. The retired names `olive`, `cyan`, `indigo` still validate and paint as `lime`, `sky`, `blue` (`internal/palette`, `LEGACY`); the next minor deletes them.
- Selection is neutral grey (`--kira-select`, `--kira-select-edge`, `--kira-select-text`); `--kira-focus` is keyboard focus only. N18 guards it on the phone and packages.
- Phone styling is Tailwind v4 CSS-first. Dynamic colours are `Record<Enum,string>` class maps of full literals, never template-built class names, because Tailwind emits only scanned literals.
- Define each `@theme` name once: Tailwind v4 resolves a duplicated name to the last-loaded definition (`base.css` and `shadcn-bridge.css`).
- `check-class-conflicts.ts` and `check-tokens.sh` (`lint:rules`) guard dropped or duplicated classes and tokens.
- A `DialogContent` with no explicit width spans the viewport minus 2rem; every dialog sets its own `w-N`.
- Fetch a new shadcn-vue component set by direct-registry pull, not by `shadcn-vue add` (`docs/DEV_ENVIRONMENT.md`, shadcn-vue section).

## Backend and tooling

- The phone terminal transport uses github.com/coder/websocket (ISC): ordered binary frames both ways, context and close codes; already in the module graph; separate from the SSE hub.
- Rows read back out of SQLite are validated in Go with hand-written model decoders in apps/kira-space/internal/storage/model/.
- Linting uses Biome for TS/Vue and golangci-lint for Go; gocognit and gocyclo run at min-complexity 30 and Biome's noExcessiveCognitiveComplexity at maxAllowedComplexity 30.
- dependency-cruiser enforces TS import boundaries and cycles (`.dependency-cruiser.json`, `bun run lint:deps`, `bun run lint:cycles`); Biome holds no import rules.
- golangci-lint `depguard` keeps DB drivers inside `internal/adapters` and `internal/sqlitex`, and the block's doors leaves.
- knip checks TS/Vue dead files, dependencies, duplicate exports, and unused exports/types/binaries.
- Biome is the single TS/Vue formatter and linter; ESLint and Prettier are not used.
- golangci-lint and knip run in `bun run check:phase` and CI, in no git hook.
- The duplication ratchet (`bun run lint:dup`, `scripts/dedup/ratchet.ts`) measures lines in clones per prod and test side (`ts.*` jscpd, `go.*` dupl `-t 100`) plus `family.<id>` hand-rolled-concern counts, generated and exemption paths excluded, and fails when any metric is above `scripts/dedup/baseline.json`; it runs in `bun run check:phase` and CI `checks (Linux)`, and a dedupe phase lowers the baseline with `bun run lint:dup --update`, which refuses a raise.
- Shared primitives to extend are listed in `docs/architecture/primitives.md`; `site/scripts/check-docs.ts` fails on a row whose owner is gone or a guarded family without a row.
- One SQLite database, ~/.kira-space/kira.db, serves every module. It is accessed from Go via database/sql with modernc.org/sqlite (pure Go, no cgo), WAL, SetMaxOpenConns(1); there is no ORM and Drizzle is gone. Every writer queues on that one connection; hold no transaction across network or process I/O.
- Packaging uses scripts/package-app.sh and cargo-packager (docs/PACKAGING.md); the .app and .dmg are ad-hoc signed (identity -), with no notarization.
- App icon is an Icon Composer `appicon-xmas.icon` with one full-bleed layer; the system applies the mask. actool 26 compiles it to `Assets.car`, named by `CFBundleIconName` `appicon-xmas` (P349).
- The DMG holds the app and an `/Applications` shortcut.
- No DMG carries a .vsix, because Kira Space's VS Code extension was removed in P243 Part 2.
- Real-container DB adapter tests are written in Go with testcontainers-go (apps/kira-space/internal/adapters/testsupport/, run by bun run test:go), not in Bun; Colima is the container runtime.
- packages/db-fixtures/ no longer holds per-engine specs; it is the shared fixture corpus (fixtures/*.sql) seeded by Go's testsupport package (apps/kira-space/internal/adapters/testsupport/).
- Desktop UI specs run on the in-process GPUI test host (`gpui-testing.md`); phone specs run on Playwright (`mobile-ios`, `mobile-insecure`).
- Logging uses Go log/slog to a single daily-rolling file under ~/.kira-space/logs/.
- The outbound HTTP client is plain net/http in apps/kira-space/internal/httpclient/ with no client, retry, URL-parsing or multipart-builder dependency.
- The HTTP client uses one package-level *http.Client with a 30s timeout via context.WithTimeout rather than Client.Timeout, so Stop and timeout abort an in-flight body read the same way; it follows redirects (every hop recorded, up to 10), always verifies TLS, and uses http.ProxyFromEnvironment.
- The outbound HTTP client is reachable only from Go (the 'Go owns the network' invariant).
- The request builder supports body modes none/raw/code/urlencoded/formdata/file (internal/httpclient/body.go); a two-pass mime/multipart writer computes an exact Content-Length from a fixed boundary before streaming, so form-data or binary sends are never chunked.
- Redirect hops are recorded by checkRedirect in internal/httpclient/hops.go; Send installs no httptrace and records no timing beyond total elapsed (P781, P782).
- The outbound gRPC client lives in apps/kira-space/internal/grpcclient/ and uses google.golang.org/grpc, google.golang.org/protobuf (dynamicpb/protojson/protodesc/protoregistry, grpc-go's reflection client) and bufbuild/protocompile, with no generated .pb.go code and no protoc/buf build step.
- The gRPC client is dynamic: a method is discovered via server reflection or a supplied .proto compiled by protocompile (no codegen), then called through dynamicpb/protojson.
- The gRPC client supports only unary and server-streaming calls; client- and bidi-streaming are out of scope.
- gRPC deadlines (P232): connect plus HTTP/2 handshake 5 s, whole reflection 15 s; a unary call follows api.requestTimeoutMs (0 = none, default), overridable by GrpcCallArgs.timeoutMs clamped to 0..3_600_000; each timeout ends in E_TIMEOUT naming target and wait.
- A gRPC server stream has no deadline; Stop ends it.
- gRPC Describe takes an optional opId (a cancellable op, not persisted).
- A gRPC Service carries name (short, for display) and fullName (what Call addresses).
- The gRPC stack is the largest single dependency the app has taken, about 14.2 MB of binary (linux/amd64, no flags), the same order as pgx, mongo-driver/v2, both AWS SDK clients and franz-go combined (about 13.5 MB).
- Every gRPC descriptor source gets its own private *protoregistry.Files, never protoregistry.GlobalFiles, because GlobalFiles panics on a duplicate file path, which is realistic when two users' .proto files declare the same package.
- The MCP server for internal/dbmcp uses github.com/modelcontextprotocol/go-sdk v1.9.0 over the SDK's Streamable HTTP transport, not stdio.
- The official MCP go-sdk was chosen as the protocol org's reference implementation at stable v1; mark3labs/mcp-go (second implementation) and hand-rolled JSON-RPC framing were declined, since docs/WORKING_AGREEMENT.md's library-first rule finds nothing hand-rolling would earn.
- The MCP server uses Streamable HTTP rather than stdio because it is one long-running process serving many concurrent clients and tool calls, not a process spawned per client; the SDK's auth.RequireBearerToken middleware gates every request.
- Both loopback MCP servers (dbmcp, agentmcp) bind through `internal/mcphttp`, which owns the bearer check, 8 MiB body cap, cross-origin guard, timeouts and shutdown grace.
- mcp.AddTool[In, Out] derives each MCP tool's input schema from a Go struct's tags, so every tool's schema has exactly one source. A tool argument the handler needs carries no `omitempty` (schema-required). A string or array that must be non-empty also goes through `llmprompts.RequireNonEmpty`. go-sdk rejects either before the handler runs.
- go-git pulls go-billy and a few indirect dependencies for the single gitignore subpackage used.
- Worktree folder names (wt_) come from the internal/shortid package (github.com/matoous/go-nanoid/v2 v2.1.0, Crockford base32 lowercase); folder ids 10.
- SQL lexing, splitting, linting and completion are in-house (`kira-studio/src/sql`); the console's Format uses the `sqlformat` crate. API dynamic values are generated in `kira-studio/src/api/dynamic.rs`.
- Database drivers are Go-native for all ten kinds as of P58e M9.3: pgx/v5 (postgres), go-sql-driver/mysql (mariadb/mysql via shared mysqlfamily core), modernc.org/sqlite (pure Go), hand-rolled net/http client (clickhouse), mongo-driver/v2, go-redis/v9, aws-sdk-go-v2 sqs/s3 (shared awscfg package), franz-go + kadm (kafka).
- The database/adapter surface is cgo-free, but some darwin-only files use cgo for OS integrations (repo-root `internal/secrets` and `internal/metrics`, `apps/kira-space/internal/localauth`, the `internal/fswatch` FSEvents backend), each behind a `darwin && cgo` build tag with a non-cgo companion.
- `CGO_ENABLED=1` is needed for real darwin builds but never for a Linux dev/test loop.
- Kira Space is the only app (P537). Organisation kirathecat, bundle ID `com.kirathecat.kira-space`, executable `Contents/MacOS/Kira Space` (space included). Studio, Api and Docker are Space modes.
- There is no silent auto-update; a user-initiated update runs `scripts/install.sh` (`docs/PACKAGING.md`).
- Kira Space ships as one DMG (`kira-space-macos-arm64.dmg`); the bundle ID is in `apps/kira-space/build/Packager.toml` and `build/darwin/Info.plist`.

## Invariants

- The desktop app and the phone never import a DB driver and never parse a database wire protocol.
- Grids and long lists (tree, log panel, document view, Docker overview table) are virtualized: no element per off-screen row.
- Every operation exceeding ~150 ms must show progress and a working stop button.
- Every DB read must go through the cache layer; a cache miss is the only thing that produces a query.
- Bulk data is produced and encoded exactly once (P58 D3): the Go adapter builds a result page, it is held in the Go-side L2 cache as native structures, and it is serialized once when the app asks for it.
- Go parses every data-plane request envelope, since it answers them.
- Window → New Window opens a further main window.
- Update check and install are Go-side: `internal/appupdate` fetches GitHub release metadata itself, and `InstallUpdate` stages the update through its own detached installer. The app calls only argument-free methods (Status, Check, InstallUpdate, CancelInstall) and sends or receives no URL. Check bypasses the cache and surfaces a failed check; a poll keeps failure silent.

## Ids

- Keys and machine ids are UUIDv7: `ids.NewID()` (`internal/ids`, google/uuid) in Go, `newUuid()` (`packages/shared/ids.ts`, `uuid`) in TS, `kira-core/src/ids.rs` in Rust. Never `uuid.New*`, `crypto.randomUUID` or `crypto/rand` for an id; guards G6 (Go) and N14 (TS) enforce it.
- A user-touched handle that is not a key (worktree dir, temp dir, flow run, TUI stem, sandbox) is a prefixed Crockford-base32 nanoid: `ids.New(ids.Prefix)` / `newId(prefix)`, body 10 or 12 chars (`exm`: DB MCP limit exemption ids, P528). The registry is `internal/ids/prefixes.go`, equal to `PREFIXES` in `packages/shared/ids.ts` (N13).
- A v7 head is a timestamp: never slice its first characters. `shortId` shows the last 4.
- `ids.IsClientID` (1-64 bytes of `[A-Za-z0-9_:-]`) bounds client-supplied tab and terminal ids. Tab upserts are scoped to the owning window key (`ErrTabOwnedElsewhere`, `ErrInvalidTab`, both `E_CONTRACT`). `TabsService.Move` also returns `ErrTabOwnedElsewhere` (P722).
- Op ids: `adapterhost.Host` refuses a non-UUID id (`E_QUERY`, "The operation ID is not valid."). Read, Count, Mutate and ObjectDownload take an optional `opId`; an empty one is minted in Go. A reused op id fails its history write and cannot overwrite the first row.
- `review_comment.id` and `review_removed.id` are TEXT UUIDv7. Migration 0091 dropped the rows that still carried the old integer-derived ids.

