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
