# P963 packet C review: required wire fields, completeness check

Base `209ef3cfcb`, commits `c54c6eabe2`, `ccef76a189`, `081b5602c0`, `2b1110c6c7`, merge `5838fa7d82`. Read at chapter
tip `54f58cd29f`. Source read only; nothing built or run.

No critical finding: no field found that Go omits or sends as `null` and Rust now refuses.

## Medium

### C-1. A refused event vanishes without a trace

`apps/kira-space-gpui/crates/kira-query/src/hub.rs:117` (`subscribe`) hands the decode error to the handler. Most
handlers drop it with `if let Ok(..)` or `let Ok(..) else { return }`: `kira-core/src/{runs.rs:59,agents.rs:234,oplog.rs:208,220}`,
`kira-core/src/work/app_metrics.rs:23`, `kira-studio/src/{connections.rs:122,133,tree/mod.rs:509-549}`,
`kira-ops/src/docker/{store.rs:233,logs.rs:74}`, `kira-ade/src/plan.rs:259`, `kira-api/src/grpc/view.rs:150`,
`kira-shell/src/{capture_window.rs:79,notify.rs:79,99,prompts/mod.rs:100}`, `kira-data/src/{grid.rs:230,proof/mod.rs:79}`,
`kira-git-state/src/{graph_view.rs:139,repo_settings.rs:46,repo_heads.rs:38,scope.rs:34}`.
Only `terminals/store.rs:130` logs and `hydrate.rs:120` refetches.

Before `ccef76a189` a missing field read as its default. Now the whole event is lost: a run stays "running", a
connection state or git change never shows, and no log line says why. Plan design 1 leaves this to packet F or a
request; `requests-P963-wire.md` has no such request.

Fix: report once, in the shared owner. `hub::subscribe` logs channel name and error on `Err`, then still calls the
handler. `kira-query` does not depend on `kira-core`, where `log.rs` lives: let core install the reporter in the hub, or
move `log.rs` below both. Log the error text, never the payload. Do not add a log line to each handler. Handlers whose
state only events feed (gRPC call, git change) also need a refetch or failed state.

### C-2. `graph.refresh: {}` still in the shared git mocks

`apps/kira-space/tests/ui/support/gitUiPortFixtures.ts:69` (`BASE_RESULTS`, used by 4 other files),
`repo-graph-rewalk.spec.ts:112`, `repo-graph-paging.spec.ts:90`, `repo-graph-lines.spec.ts:71`.
`GraphRefreshResult.restarted` is required (`generated/gitrpc.rs:155`), Go always sends it. These win over the new default
in `gitStreamMock.ts:266`, which is spread before `extraResults`.

In the GPUI app each refresh in those specs is now `CallError::Decode`, and `run_load` in
`kira-git-state/src/graph_view.rs` calls `walk_failed`: the failure state shows although the walk succeeded. Specs that
only count requests or read rows can stay green over it.

Fix: `{ restarted: false }` in all four places. Then grep the mocks for other empty answers to methods with a required
result.

## Low

### C-3. Mock change goes beyond a missing field

`gitStreamMock.ts:266` answers `graph.refresh` for every spec. An unlisted method never resolves in this mock (line 269,
`!outcome`), so a pending refresh became a finished one for both UIs. The answer is what Go sends, so keep it, but the
commit names it a missing field. Fix with C-2: once the default is right, drop the overrides instead of repeating it.

### C-4. Mock holds a value Go cannot send

`apps/kira-space/tests/ui/studio/settings-apply-on-save.spec.ts:97`: `gitLogLevel: ''`. Go stores only a valid level
(`storage/repos/settings.go:48`), and `logLevelSchema` has no empty one. Fix: `'info'`, the default.

### C-5. A new stream message to the UI silently stays loose

`apps/kira-space/cmd/genwire/main.go:55` (`streamDirection`) answers `toGo` for any type it does not name. A new stream
struct Go sends, added to `streamTypes` only, is never marked sent and keeps container `default`: the exact fault this
packet removes, with no failure. Fix: put the direction in the `streamTypes` rows, so each entry must state it.

### C-6. Measured disk sizes are one all-or-nothing value

`apps/kira-space-gpui/crates/kira-ops/src/docker/store.rs:399,878` persist `HashMap<String, DiskUsage>`, a sent struct.
The next always-sent field added to it makes every stored scope unreadable, and `unwrap_or_default` drops them all. Only
a cache: sizes are measured again. The plan says no persisted body is a sent struct. Fix: read the map as `Json` values
and decode each scope alone, or accept and correct the plan's claim.

## Checked, no finding

- Generator rules: `omitempty` on a struct stays required, `omitzero` gets `default`, embedded pointer fields get
  `default`, nested sent structs are followed through lists, maps and options. A scan of `generated/*.rs` found 600 structs
  without container `default`, and no `Option` field in them that lacks both `default` and `crate::required`.
- Types with own `MarshalJSON` against `shapes.go`: `SortSpec`, `PageCursor`, `MutationRowOp`, `agentcfg.Settings` write
  every field the shape calls required. `outHeader` omits only `chunk` and `error`, both defaulted.
- A pointer result maps to `Option`, so nil is `None`. Channel rows are values; the emits read pass values. Host calls
  pass the typed argument struct.
- Other decoders of stored JSON: tab states, HTTP and gRPC drafts, approval payloads are local types; `FilterBody` and
  `ConsoleBody` are not sent structs. Settings and Docker merges start from complete values.
- The merge resolves only the two generated hash lines. Other mock edits add missing fields only.
- Performance: no new work at run time beyond per-field checks. Generation adds one linear walk.
- Duplication: `primitives.md`, a `families.ts` search and `codegraph_explore` on the generator, hub and contract test
  show no second owner. The merge helpers in `contract.rs` are test-local.
- `primitives.md` row and re-record command are still missing, already requested as P963-4 and P963-5.
