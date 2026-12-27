# P969: where each check that left the git hooks runs in CI

`pr.yml` runs on a PR to `main` and on manual dispatch. Locally these run in `bun run check:phase`.
Coverage read in the workflow files and the scripts they call at `ca858d9ee5`, 2026-12-27: web UI gone, one `ui` job. No CI run
has proven it.

| Removed from hooks | Job (`pr.yml`) and step |
|---|---|
| Rule checks, every `lint:rules` member | checks (Linux): `bun run lint` |
| Spec lock append-only, pending list only shrinks | checks (Linux): `conventions`. Compares with the merge base; proves nothing until `main` holds both files |
| GPUI style and share floor | checks (Linux): `bun run lint` (`gpui-style`) |
| Guard unit tests, GPUI spec types | checks (Linux): `test:unit`, `typecheck` |
| Duplication | checks (Linux): `bun run lint:dup` |
| golangci-lint, gofmt | checks (Linux) and (macOS): `bun run lint:go`; Linux covers `linux`-tagged files |
| golangci-lint, nested modules | checks (Linux): loop over `nested_go_mods` |
| Go tests | go shards, go-containers, checks (macOS) |
| Go dead code | checks (Linux): `bun run lint:dead:go` |
| TS dead code, import cycles, licences | checks (Linux): `lint:dead`, `lint:cycles`, `lint:licenses` |
| Rust format, crate rules, cargo-shear, clippy, tests | rust (Linux): `scripts/rust-check.sh` |
| Clippy on macOS-only code | app (macOS): `cargo.sh lint -p kira-app` |
| Generated wire code (flatc, `genwire -check`) | rust (Linux): same script |
| Look compare self-check | checks (Linux): `compare.ts --self-check` |
| Phone specs | ui-extra (Linux) |
| UI specs on the GPUI test host | ui (Linux), one job: `scripts/test-ui-gpui.sh` |
| Committed GPUI look | visual (Linux): `bun run test:visual`. States the run draws only, until Part 2 M1 |
| Site shots: phone in WebKit, app on the test host | site shots (Linux): `bun run screenshots` |
| Real-window GPUI specs, every file in `specs/` (docker, `dbus-daemon`) | gpui-window (Linux) |
| macOS bundle and disk image | app (macOS) |
| Packaged app starts (Linux stage) | app-stage (Linux) |

Left for Part 2 and required checks: `P969-plan.md` sections 3 and 5.
