# P959 H1 results

Run from `a4c11bd8e` on macOS arm64, 8 cores. Baseline for "not ours": `9e536dbda` (plan commit, before step 0).

## Step 1: lint, typecheck, rust-check

`bun run lint:all` stops at the first red (knip). Remaining members run alone.

| Command | Result | Decisive line |
|---|---|---|
| `lint` (biome, lint:rules, skips, deps) | pass | 3181 files, check-docs 0 violations |
| `lint:go` | pass | `0 issues.` |
| `lint:dead` (knip) | red | `HostKind type apps/kira-space-gpui/specs/driver.ts:14:13` unused exported type |
| `lint:dead:go` | red, environment (darwin) | `internal/metrics/sampler.go:gopsutilProbe is 1, baseline 0`, unreachable at sampler.go:363 |
| `lint:cycles` | pass | within baseline |
| `lint:licenses` | red, environment (darwin optional deps) | `js:@img/sharp-libvips-darwin-arm64@1.3.5:review is 1, baseline 0` (LGPL-3.0-or-later); `js:lightningcss-darwin-arm64@1.33.0:review is 1, baseline 0` (MPL-2.0) |
| `lint:dup` | red | `family.cache 109 vs 106`; `family.debounce 69 vs 62`; `family.id-gen 24 vs 22`; `rs.prod 13650 vs 75` |
| `typecheck` | pass | 0 errors, 60 s |
| `rust-check.sh` | pass (exit 0) | cargo-shear warns: empty files in kira-app (`src/window.rs`), kira-core (21), kira-query (3) |

Notes:
- `lint:dup` hits come mostly from `apps/kira-space-gpui/vendor/gpui-component` (carried in 57271ee5e) and files changed against origin/main. Ours in kira-testhost: `views/probe.rs:91,365` (debounce); `kira-backend/src/fake.rs:105` (id-gen); `kira-ui/src/mark/element.rs` (rs.prod duplicates). `rs.prod` 13650 is the vendored crate being scanned.
- Durations: lint:all 2m17 (to knip), typecheck 1m00, rust-check 2m13.

## Step 2: Tier A driver smoke

| Run | Result |
|---|---|
| `test:ui:gpui driver-contract` x20 (testhost) | 20 of 20 pass, 42 cases each, 1.9 to 2.0 s per run, 45 s total. No flake. |
| `test:ui:gpui grid-copy` (UI specs of `tests/ui/studio` on GPUI) | 4 red, expected: the GPUI pending list does not exist yet (first one is written in step 3.5). `grid-copy-insert.spec.ts:60`, `grid-copy-menu.spec.ts:66`, `grid-copy-menu.spec.ts:181`, `grid-copy-truncated.spec.ts:52`. Not repeated. |
| `KIRA_POC_HOST=direct bun test specs/grid-copy.spec.ts specs/parity.spec.ts` | Not run to a result. Environment: macOS session screen is locked (`CGSSessionScreenIsLocked = true`), so the example's window never draws a frame; the `frame` request gets no reply and `beforeAll` hangs (killed after 7 min). `grid` starts and prints `gpu: unknown driver=`, then nothing. Needs an unlocked screen. |

Window specs cannot be repeated 20 times here until the screen is unlocked.

## Step 2 retry: window scenarios

Screen unlocked afterwards (`CGSSessionScreenIsLocked` absent). `KIRA_POC_HOST=direct bun test specs/grid-copy.spec.ts specs/parity.spec.ts`: 20 of 20 runs, 3 pass 0 fail each (parity compares 29 states), 141 s total. No flake.

## Step 3: web

First `test:ui` run found no WebKit build (`webkit-2370` missing): 2548 failed, environment. Ran `playwright install webkit chromium` (webkit-2370, chromium-1248), reran.

`KIRA_UI_TRACE=<dir> bun run test:ui` (projects ui, ui-clipboard, ui-heap; 2551 tests): 2522 passed, 28 failed, 1 skipped, 24.8 m (1489 s with build). Trace: 2570 files, 12 MB, in `$TMPDIR/h1/trace-web` (not committed).
`bun run test:ui:timing` alone: 13 passed, 82 s.

Each red re-run on `9e536dbda` in a throwaway worktree (its 22 spec files, projects ui and ui-clipboard; 22 red there):

Not ours, red on both commits (22). All are keyboard focus or Tab order, clipboard or similar on macOS WebKit/Chromium; none was triaged further:
- ade-v2-review-open.spec.ts:52, ade-v2-review.spec.ts:1346 (composer keystrokes), automationsSmart.ts:388 (scenario of automations-smart), focus-ring.spec.ts:32, prompts-typing.spec.ts:57, selection-colour.spec.ts:185, shortcut-hints.spec.ts:345 (Mac UA and Linux UA, "Tab focus does"), stopWork.ts:39 (scenario of stop-work), api-ui-consistency.spec.ts:613, control-sizing.spec.ts:302 and :312, dbmcp-preview.spec.ts:147, :220, :235, grid-copy-menu.spec.ts:66 (ui and ui-clipboard, 2 rows), interaction.spec.ts:507, slick-grid.spec.ts:277, sql-schema.spec.ts:388, ui-leftovers.spec.ts:321, grid-commit-in-flight.spec.ts:109.
- Typical lines: `expect(locator).toBeFocused() failed` (7), `Test timeout of 60000ms exceeded` (7).

Ours, regression (1): `studio/autocomplete.spec.ts:192` "Mongo filter row — an idle blur is a no-op, Escape reverts". `Expected: 3 Received: 4` at line 215 (`expect.poll(stream.ops().length).toBe(opsBeforeBlur.length)`). `--repeat-each=5` alone: current 5 of 5 red, `9e536dbda` 10 of 10 pass (the repeat matches two tests).

Flaky under the full parallel run, not reproduced (5): `grid-commit-in-flight.spec.ts:89`, `grid-commit-roundtrip.spec.ts:101`, `grid-connection-drop.spec.ts:27`, `grid-stale-row.spec.ts:125`, `mutations.spec.ts:157`. Failures were `locator.fill: Target page, context or browser has been closed` (6) and 60 s timeouts, red only at 8 workers. All pass when their files run alone on current (23 passed), and on `9e536dbda`.

## Step 4

- `test:ui:mobile`: 122 passed, 28 s.
- `test:ipc:fe`: 7 passed, 10 s.
- `--list`: visual 74 tests in 30 files; screenshots 56 in 14; e2e-real 11 in 8; no `perf` project exists (its tests sit in ui-timing).

## Step 5: skipped by the orchestrator

`git diff --name-only 582342973 HEAD | grep -c '\.go$'` prints 0: no Go file changed since the last green Go run. `test:go` not run.
