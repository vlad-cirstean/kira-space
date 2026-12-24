# P963 review: packets A (strict request decode) and B (wire value recorder)

Tip `3511a57204`. A: `602ba7fd`, `93bade91`. B: 11 commits after `bca85ca9` on `apps/kira-space/cmd/wirerecord` and
`kira-wire/testdata/recorded`. All findings state: open.

Counts: critical 0, important 2, minor 5.

Method: Go diffs and recorder read in full, recorded data scanned by script (paths, secrets, ids, numbers). Reuse: `primitives.md`,
`families.ts`, `codegraph_explore`. No test or build run: findings come from reading, except where a command is named.
`$R` is `apps/kira-space-gpui/crates/kira-wire/testdata/recorded`.

## Important

### 1. The Go half of the proof runs in no CI job

`apps/kira-space/cmd/wirerecord/strict_test.go:1` (and every file of the package) has `//go:build server`.

- CI's Go jobs take packages from `go list ./...` without that tag (`scripts/go-test-split.sh`). `go list` leaves the package out:
  "build constraints exclude all Go files". No workflow or script runs `go test -tags server`, and no request or plan row of P969 adds it.
- `TestRecordedRequestsDecodeStrictly` therefore never guards anything after this phase. `.golangci.yml` runs without the tag too, so the
  package is not linted.
- Fix: drop the tag if the package builds and runs without it, as other tests that link `appwire` through `flowharness` do in CI.
  `TestRecord` already does nothing without `KIRA_WIRE_RECORD`. Otherwise add
  `go test -tags server ./apps/kira-space/cmd/wirerecord` to the P969 Rust checks job, through a request if the file is not ours.

### 2. Recorded Docker values describe the recording machine

`apps/kira-space/cmd/wirerecord/write_test.go:162` (`clean`) and `:461` (`checkNoLocalNames`).

- `DockerService.Status`, `.UseContext` and `kira:docker:status` hold this host's kernel (`6.18.44-fc-v5705`), memory (16868499456), CPU
  count, OS and engine version. `.Images` lists the host's images with sizes. `.Volumes` and `.Networks` name containers no flow created
  (`quizzical_leavitt`, `romantic_morse`, `reaper_…`).
- Nothing is secret today. On a developer machine the documented record command would commit the names of that person's private images,
  containers, volumes and networks. `checkNoLocalNames` looks only for home directory, user and host name, so it passes.
- It also breaks "reruns agree": the choice by most filled fields picks a value that depends on what else runs on the daemon.
- Fix: for list results of `DockerService`, keep only entries carrying the flow label or name prefix (`kira-flow-`, `kira.flowtest`), plus
  the built-in networks, and drop foreign names from `usedBy`. Fix engine facts (`kernelVersion`, `operatingSystem`, `memTotal`, `cpus`,
  `version`, counts, image sizes) to constants in `clean`. Or use typed values from `samples_test.go` for these messages.
  Then record `DockerService` and `events.json` again.

## Minor

### 3. Secrets under a `value` field are not masked

`write_test.go:68` (`secretKey`) decides by the field's own name. A secret passed as `{name, value}` stays:
`ApiConfigService.SetSecret` (`tok-9f2c1d7a-plain`), `KeptVarsService` (`tok-e2e-session-7Q2xK`), `ConnectionConfigService`
(`typed-pw-9c1f`). All are flow fixtures, so nothing leaked, but the plan says secrets are masked, and a scanner may flag them.
Fix: mask the arguments of the methods that take a secret in `value` by name (one small set beside `secretKey`).

### 4. A failed check leaves the data half deleted

`write_test.go:408-429`. A full run removes every old file, then writes file by file, and `checkNoLocalNames` ends the test at the first bad
one. Files before it are written, the rest are gone. Fix: encode and check every file first, then remove and write.

### 5. Every control message is parsed twice on the read loop

`internal/sidecar/server.go:244` and `:256`; `internal/sidecar/hostcalls.go:71`. `route` decodes `body` loosely, then again with
`jsonx.Strict`. It runs on the one reader goroutine of all lanes, so a call with megabytes of arguments (a file save, a request body)
holds every lane twice as long. The cost is small for usual calls; not measured.
Fix: decode with `jsonx.Strict` first, and loosely only after it fails, to find `t` and `method` for `refuse`. A window report needs its own
type: let `inbound` hold the window fields as raw values, or try it on failure when `t` is `window`.

### 6. Refusal on the two streams has no test

`apps/kira-space/internal/graphplane/plane.go:178` (`refuse`), `apps/kira-space/internal/adapterhost/dataframe.go:115` (`decodeFrame`).
The plan asks for one test per lane. `TestStrictRequests` covers the control and host lanes. `plane_test.go` serves with `strict` false, and
`strict_test.go` sends only frames that must pass. Ending a live stream from `refuse` races with `run`, so one test earns its place: a bad
`credit` frame on a live stream gives exactly one `end` with `E_BAD_REQUEST`. On the engine stream: an unknown envelope field answers its id.

### 7. Fifth copy of `repoRoot`

`apps/kira-space/cmd/wirerecord/record_test.go:34`. Same walk up to `go.mod` or same purpose as `cmd/genwire/main.go:130`,
`internal/conventiontest/conventions_test.go:117`, `adapters/testsupport/postgres.go:57`, `packages/theme/src/i18n/catalog_test.go:39`.
Fix: one exported helper in a test support package (`internal/flowtest` is already imported here), used at least by the recorder; add its
`primitives.md` row by request.

## Checked, no finding

- Requests the Rust UI sends: `kira-studio/src/data.rs` (all hand-written payloads), `stream.rs`, `kira-git-state/src/graph_stream.rs`,
  `kira-backend/src/message.rs` (every control variant and host answer) match the Go fields. `SortSpec`, `PageCursor` and `MutationRowOp`
  skip the fields of other arms, and `pending.rs` and `grid/tools.rs` fill only their own arm. No request found that strict decode refuses.
- Types with their own `UnmarshalJSON`: the three with fixed keys have `CheckKeys`; the rest have free keys or no object.
- The old web UI stays loose: `internal/appshell/stream.go` passes `false`.
- `jsonx.Reason` keeps values out of bound call and control errors. A refused `closing` report is answered, so the shell does not wait.
- Local paths, ports, dates and digests in the recorded data are normalised. No real credential, account or home path found.
- `jsonx.Strict` duplicates no owner. Rows for it and the recorder are already requested (P963-3, P963-5).
