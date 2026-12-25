# P969: where each check that left the git hooks runs in CI

`pr.yml` runs on a PR to `main` and on manual dispatch. Locally these run in `bun run check:phase`.
Coverage read in the workflow files and the scripts they call, 2026-12-25. No CI run has proven it.

| Removed from hooks | Job (`pr.yml`) and step |
|---|---|
| Rule checks, every `lint:rules` member | checks (Linux): `bun run lint` |
| "Commit harness changes alone" (staged list) | checks (Linux): `conventions` reads each commit since the check base |
| Duplication | checks (Linux): `bun run lint:dup` |
| golangci-lint, gofmt | checks (Linux) and (macOS): `bun run lint:go`; Linux covers `linux`-tagged files |
| golangci-lint, nested modules | checks (Linux): loop over `nested_go_mods` |
| Go tests | go shards, go-containers, checks (macOS) |
| Go dead code | checks (Linux): `bun run lint:dead:go` |
| TS dead code, import cycles, licences | checks (Linux): `lint:dead`, `lint:cycles`, `lint:licenses` |
| Rust format, crate rules, cargo-shear, clippy, tests | rust (Linux): `scripts/rust-check.sh` |
| Generated wire code (flatc, `genwire -check`) | rust (Linux): same script |
| Look compare self-check | ui-extra (Linux) |
| Real-window GPUI specs | gpui-window (Linux) |

## After the old UI goes (P968)

The old UI is still in the tree, so its jobs stay. P968 changes these in `pr.yml` and `cache-warm.yml`:

- Go: `ui-shard`, `ui`, `visual`, and in `ui-extra` the desktop projects (`ipc-frontend`, `ui-clipboard`,
  `ui-heap`, `ui-timing`) and `build:test`.
- Stay: `ui-extra`'s phone specs and `build:mobile`, `ui-gpui`, `gpui-window`, `rust`, `app (macOS)`.
- Wails: the `bindings` input of the setup action, `checks (macOS)`'s frontend build, `verify:packaging`'s
  web checks.
- `ui` and `visual` leave the required checks (`docs/PACKAGING.md` §7).
