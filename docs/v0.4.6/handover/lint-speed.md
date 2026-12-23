# lint:all speed, handover

## Done (committed)

- `scripts/lint-all.ts`: runs biome, `lint:rules`, `lint:dead:go`, `lint:licenses`, `lint:cycles`, `lint:go`, `lint:dead`
  concurrently (cap 3, `KIRA_LINT_JOBS`), output per member under a header, summary with durations, non-zero exit if any fails.
- Stamps: sha256 of the member's command, `scripts/lint-all.ts`, `package.json`, its input files' blob ids
  (`git ls-files -c -o --exclude-standard`, minus its `skips` or limited to its `reads`), `node_modules/.bun` mtime and the Go
  version where the member uses Go. Stored in `node_modules/.cache/lint-all/<member>`; written after a green run only.
  Skipped members are printed.
- Full mode: `bun run lint:all:full`, `--full`, `KIRA_LINT_FULL=1`, or `CI`: no stamp read or written.
- `package.json`: `lint:all`, `lint:all:full`. `docs/DEV_ENVIRONMENT.md`: section "`lint:all`: parallel members and stamps".
- `.githooks/pre-push` does not call `lint:all`; it calls members itself. Left unchanged.

## Measured (macOS, 8 cores; load shown because P960 writers ran)

| Run | Wall | Load (1 min) |
|---|---|---|
| Old sequential, per member: biome 3 s (red: untracked file unformatted), rules 60 s, go 3 s, dead 2 s, dead-go 44 s, cycles 6 s, licenses 10 s | 129 s | about 10 |
| New, cold, order go-first | 97 s | high |
| New `--full`, rules first | 100 s | 13 |
| New cold with stamps | 93 s | 10 to 22 |
| New warm, all skipped | 0.0 s | |
| `.go` touched: go, dead-go, rules, biome re-ran; licenses, cycles, dead skipped. The `go` member failed (`// x` appended) and was not stamped | 127 s | 22 |

Parallel gain is small: CPU-bound members slow each other (`rules` 60 s alone, 70 to 127 s together). Peak RSS of the
process tree was about 5 GB (sampled by `ps`, includes unrelated bun/node).

## Left

- Re-time on an idle machine; the numbers above sit under load from other work.
- Not yet shown: a `.ts` content change re-running only TS members (one try was killed at restart); biome now skips
  `.go`/`.rs` changes (`skips: NO_NATIVE`, edited last, untested).
- `rules` reads every file, so any change re-runs it: it is the long pole (60 s). Narrowing its inputs means splitting
  `lint:rules` per script; not done.
- `lint:licenses` stamp ignores the Go module cache and `cargo metadata` state beyond manifests.
- No `primitives.md` row added (no shared seam).

## Decisions

- Conservative inputs: unsure means all files. `go` and `dead-go` skip only `docs/`, `site/`, `apps/kira-space-gpui/`
  (Go embeds files from `packages/` and `frontend/`).
- Stamp never written by CI or full runs.
