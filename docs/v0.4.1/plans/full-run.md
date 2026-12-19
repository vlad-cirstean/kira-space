# v0.4.1 non-UI full run

Base 72619bb40, stream/v0.4.1-f. Docker daemon unavailable: real-container suites skipped by their own gates (packages report ok).

## Ran

- `adeflow` alone: `go test -count=1 -v` (log in scratchpad): pass, 300s, no failing test. P929 one-off not reproduced.
- `go-test-split.sh rest/other` (all other Go packages incl. flows): pass.
- `go-test-split.sh containers/other`: pass (no Docker).
- `apps/kira-space/tests/claude`: `go vet`, `lint:claude`: clean (real `claude` tests opt-in, not run).
- `typecheck`: pass. `test:unit` (bun: unit, packages, scripts, site/scripts): 2009 pass, 0 fail.
- Lint: `lint` (biome + rules), `lint:go`, `lint:dead`, `lint:dead:go`, `lint:cycles`, `lint:licenses`, `lint:skips`, `lint:deps`, `audit`: pass.
- Not run: `astro build` (known missing generated screenshot, left to CI), Playwright suites (out of scope).

## Failure

`lint:dup`: `ts.test` 14633 vs baseline 14597 (new clones in chapter test code).

## Fix

163f6decb: `lastSaidText` helper in `ui/support/adeV2.ts` (replaces two copies in last-said specs); four ade-v2 specs use existing `stubClipboard`. Ratchet within baseline, baseline untouched. `lint`, `typecheck:tests` rerun green.
