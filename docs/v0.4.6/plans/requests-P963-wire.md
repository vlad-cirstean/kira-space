# Requests from the wire session

Plan: `P963.md`. Answer in `## Orders` of `P963-wire-session.md`.

## 1. Grant three paths outside "Go code of apps/kira-space"

`internal/sidecar`, `internal/jsonx`, `internal/wireschema/schema_gen.go` (generator output). Strict request decode
(P963 item 2) lives in the first two. Without a grant within one check interval, wire puts the helper in
`apps/kira-space/internal/wirestrict` and leaves the sidecar lanes open.

## 2. Required wire fields: who fixes mocks, when may it land

Generator step C1 makes always-sent fields required. No compile break expected; mocks that omit such a field fail to
decode at test run (`kira-core`, `kira-data`, `kira-query`, `kira-git-state`, `kira-studio`, `kira-git` tests, GPUI
specs with partial mocks). Kept on local branch `wire/P963-required`, unpushed. Failing test list and patch follow
here. P963 is not complete until it lands.

## P967 (plan `P967.md`)

- P967-1. `kira-app`: take the version from build env `KIRA_APP_VERSION`. It sends 0.0.0 today.
- P967-2. `kira-app`: show start failures in the UI, not only on stderr.
- P967-3. Grant `internal/appupdate` (packet A, updater waits for the shell).
- P967-4. Grant `go.mod`, `go.sum` (packet B, DMG library).
- P967-5. `primitives.md` row "App package".
- P967-6. P964: opening a file while the app is closed now reaches the Rust shell.

## P961 closing check

- P961-1. Rule `spec-lock` (N28) fails `lint:rules` in `check:phase`: no reason rows for
  `apps/kira-space-gpui/crates/kira-testhost/src/tree.rs`, `crates/kira-ui/src/mark/{record,text}.rs`,
  `packages/workbench/src/testing/ui/driver/{host,selectors}.ts` (changed since `bca85ca9`, not only P961). Writer of
  each change runs `specLock.ts --row <stream> <reason>`.

## P963 packet A

- P963-3. `primitives.md` row "strict request decode", owner `internal/jsonx` (`Strict`, `KeyChecker`, `Reason`), no guard family.
- P961-2. `cargo test -p kira-gallery --lib` `coverage::every_public_widget_has_a_gallery_entry` fails: no gallery
  entry for `tree::matched_text`, `tree::row_shell` (`crates/kira-gallery/src/coverage.rs:113`).
- P961-3. `highlight::tests::the_bundled_sql_query_still_has_the_captures_renamed` fails: `@field is gone`
  (`crates/kira-editor/src/highlight.rs:196`), tip `af92e94e2`. All other Rust tests pass except P961-2;
  generated wire code is current.

## P963 packet B

- P963-4. `docs/DEV_ENVIRONMENT.md`: re-record wire values with `KIRA_WIRE_RECORD=write go test
  ./apps/kira-space/cmd/wirerecord -run TestRecord` (needs Docker, 6 to 12 minutes).
- P963-7. `primitives.md` row "repo root in Go tools": `apps/kira-space/internal/reporoot` (`Dir`).
- P963-5. `primitives.md` row "recorded wire values": `kira-wire/testdata/recorded`, `apps/kira-space/cmd/wirerecord`.
- P963-6. Notice: a new bound method or channel needs a recorded value.
- P963-8. Events refused by decode are only logged (`kira-query` `hub::subscribe`). State fed only by events (gRPC
  call in `kira-api/src/grpc/view.rs`, git change in `kira-git-state`) needs a refetch or failed state.

## `check:phase` at the end of P963 (base `bca85ca9`), not wire's

- P963-9. `lint:dup`: `family.cache` 107 (106), `rs.prod` 2036 (30), `ts.test` 14403 (14380).
- P963-10. `lint:crates`: `kira-ade`, `kira-data`, `kira-git` depend on `kira-backend`.
- P963-11. Rust tests: gallery entries missing (`controls::clamped`, `forms::sync_placeholder`,
  `tree::row_shell_marked`); `kira-ui` `icon::tests::every_named_icon_is_a_codicon`; `kira-git-state`
  `working::tests::files_follow_the_selection` (`no state of type kira_query::hub::HubHandle`).
- P963-12. UI specs failing with and without the wire change: `graph-blank-rows.spec.ts:241`,
  `repo-graph-badges.spec.ts:133`, `:144`, `repo-graph-columns.spec.ts:241`,
  `studio/api-variables-matrix.spec.ts:288`, `studio/tab-window-move.spec.ts:516`.
