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
