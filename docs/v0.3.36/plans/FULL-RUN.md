# Full run

Chapter-end non-UI run on `chapter/v0.3.36`, 4-core box, `go test -race -count=1`, heavy runs serialised.

## Ran

- `go build ./...`, `go vet ./...`, `go build -tags server` and `go vet -tags server` over `./apps/kira-space/...`: root module and `apps/kira-space/tests/claude`. Clean. `apps/kira-space` is not a separate module.
- `sh scripts/go-test-split.sh rest -race`: every non-container Go package, including `flows/...`, `flowharness/...`, `internal/runner/...`, `scripts/...`.
- `sh scripts/go-test-split.sh containers -race` with `KIRA_FLOW_DOCKER=require` and a hand-started `dockerd`: adapters, `ipcfixture`, `dockerflow`, `dbflow`, `dbmcpflow` (general suites, images already cached). Green.
- `bun run typecheck`, `bun run lint`, `lint:go`, `lint:dead`, `lint:dup`, `lint:dead:go`, `lint:skips`, `lint:cycles`, `lint:deps`, `lint:licenses`, `audit:go`, `audit:js`, `bun run test:unit` (covers site scripts and package tests).

## Failures and fixes

- Stale generated bindings (gitignored): `typecheck` and `mock-runtime-bindings.spec.ts` failed on methods the engine removal dropped. Regenerated with `scripts/setup.sh`; no tracked change.
- `lint:go`: `gocognit`/`gocyclo` on `timelineState`, `gofmt` on `adehandover.go`. Split `timelineState` per action; dropped the empty import.
- `TestReviewForwardComments` failed every run: contract `ade-review-forward.json` carried `anchor: stale`, regenerated wrongly in the engine-removal commit. The comment is anchored at the unchanged tip, so `exact` is right. Fixture restored.
- `TestSetupSurvivesUpdate/stop_all` (flaked once, "ended by a signal"): `agentrunner.Run.follow` selects between the session's exit record and `ctx.Done`; with both ready the pick is random, so a child killed after the quit cancel settled as a failed signal exit instead of a cancel. A signal death after ctx ended now reports `Cancelled`. A first, broader version (any exit after ctx ended) broke `TestScriptSurvivesUpdate/keep_running`; the signal-only guard passes it.
- `TestQuitStopAll` (the `TestQuitStopAllRun` suspect; that name no longer exists, the test is `TestQuitStopAll`): passed alone, failed 3 of 6 under load at the "daemon lock free" wait. The daemon log showed `runner stop all exit=true`, then `runner started` 13 ms later. After the daemon closed its link on purpose, the client loop redialed with a start hook before `Client.Close` landed and spawned a fresh daemon that kept the lock. `Client.StopAll` with exit now sets `leaving` first and the loop closes instead of redialing. 10 of 10 pass under the same load.

## Not run

- Playwright `ui`, `visual`, `ui-timing`, `screenshots`, `ipc-frontend`: PR CI.
- Real `claude` rows (`apps/kira-space/tests/claude`): opt-in, costs tokens; built and vetted only.
- Complete container suite (`KIRA_FLOW_COMPLETE=1`), `test:e2e-real`, `test:compat`, `test:matrix`: on demand and in CI.
