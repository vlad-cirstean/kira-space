# Review round 1

Base: `8c49f1f343` (v0.4.6 final review findings). Tip: `543e0a7a18`. The base covers v0.4.6 fixer commits, never
reviewed. Tree of `a39e0dd9c0` equals squash `b11c4941e8`.

Read, not run: diff, workflows, scripts and callers. `actionlint` without shellcheck: clean. No build, lint, test or
workflow run. GitHub cache list is not readable from here. Timings come from past runs through `gh api`.

Counts: 0 high, 3 medium, 4 low, 1 note.

## Medium

### R1. Deleting `check-theme-classes.sh` dropped live style rules

- Where: `scripts/check-theme-classes.sh` at `b11c4941e8`, lines 381-456; its member in `scripts/lint-rules.ts`;
  `docs/v0.4.7/plans/P981.md:45`.
- Plan row E gave the owner one loss: an old class name could return in the phone app. The script held more, over live
  code: shadcn colour names (`bg-background`, `text-destructive`), stock radius and shadow, `var(--radius*)`, focus
  ring and outline width, `data-horizontal:` / `data-vertical:`, font scale, chip copy, kv layer.
- Remaining cover: U34, U35, U36 and U38 in `scripts/check-ui-primitives.sh` catch part of it. Line 268 skips
  `packages/theme/src/components/ui/`, where shadcn components live.
- Failure: `shadcn-vue add` re-pulls a component with `bg-background`, `rounded-md` or `data-horizontal:`. The class has
  no token or never matches, the phone control renders wrong, every lint passes.
- Direction: restore lines 381-456 only, without the retired-name list, or put the full loss to the owner again. The
  drop was approved on the narrower description.

### R2. `db-compat (Linux)` can hit its 12 min limit and hide the result

- Where: `.github/workflows/pr.yml:397-423`, `scripts/db-compat.sh:149`.
- Two former jobs now run in series. Run 52111199945 took 258 s (min) and 262 s (max), setup included. Together about
  8 to 9 min, plus prune, minus 4 skipped max rows.
- Those runs had a warm Go cache. PR jobs no longer save one, and the new key does not exist on `main` before the first
  cache warm. So each push of this PR compiles cold.
- Each row has `go test -timeout 10m`. One hung server in the min half uses the whole job limit.
- Failure: a slow mirror or one hang cancels the job. The newest servers never run and no summary prints, so the log
  does not name the bad row. `test-matrix.sh` avoids this with `MATRIX_DEADLINE`.
- Direction: raise the job limit to about 20 min and lower the per-row timeout.

### R3. Linux: a chord taken back right after release is refused

- Where: `apps/kira-space-gpui/crates/kira-app/src/shortcut.rs:61-65` and `:84-86`.
- Release is dropping the manager. In `global-hotkey` 0.11 on X11 the drop only sends `DropThread`. The thread polls
  every 50 ms and closes its connection after that.
- Failure: user switches the shortcut off and on, or K to J to K, within about 50 ms. The new connection asks for the
  chord while the old one still holds it, so `register` returns `AlreadyRegistered`. Capture status stays `failed` until
  the next change. Before the fix one connection held both, so it could take its own chord back.
- Likelihood is low by hand, higher from a test or a settings write that toggles twice.
- The deleted `windows.spec.ts` case covered take-back by the same app. The new `shell.spec.ts` case has another app take
  the chord, so nothing covers this now.
- Direction: retry briefly on `AlreadyRegistered` on Linux, plus a same-app take-back case.

## Low

### R4. Compiled-set cache key misses `scripts/cargo.sh`

- Where: `.github/actions/rust/action.yml:56`.
- `cargo.sh` sets target dir, wrapper and `MACOSX_DEPLOYMENT_TARGET`. `scripts/patched-crates.sh` is missing too.
- Failure: a change there keeps the key. Every job gets an exact hit whose crates cargo rebuilds, and no new entry is
  saved until a manifest or lockfile changes. Slow, never wrong.
- Direction: add both files to `hashFiles`.

### R5. Dead `history: true` in `scripts/lint-all.ts`

- Where: `scripts/lint-all.ts`, member `rules`. `Member.history` left `scripts/lintStamp.ts`.
- No tsconfig includes the file, so no typecheck reports the excess property. No runtime effect.

### R6. `docs/PACKAGING.md:172-173` claims a dropped check

- Section 5 says a stage tree is checked for "size". The size check is gone.

### R7. Prune between compat halves may free less than planned

- Where: `.github/workflows/pr.yml`, step "Drop the oldest images".
- Ryuk is off. `docker image prune -af` keeps an image any container still uses, stopped ones included.
- Failure (not observed): a timed-out min row leaves its container, its image stays, the max half has less disk. Only
  after a row already failed.
- Direction: remove containers before the prune.

## Note

- A second push of one PR no longer reuses Go build and test results of the first. `P980.md` accepts this.

## By dimension

- Architecture, maintainability, security: R1, R5, R6. Security: nothing found.
- Correctness: R2, R3, R7.
- Performance: R4 and the note.
- Duplication: nothing found. `scripts/rust-deps.sh` has its `primitives.md` row; `pr.yml`, `cache-warm.yml` and
  `pages.yml` share the two composite actions.

## Read, no problem found

- `retired` stand-ins: `always()` with both needed results tested, so a failed or skipped job is not masked.
- Merged jobs: later steps use `!cancelled()` plus setup outcome; a failed step still fails the job.
- Cache warm: keys and paths match what PR jobs restore (compiled sets, cargo downloads, Go, tsbuildinfo, Playwright).
- `release-on-merge.sh` title lookup matches the cache-warm `run-name`.
- Adapter split: `--check` compares the shard with `test-matrix.sh --print-packages`.
- `verify-packaging.sh --bundle` fails with no bundle.
- `install-smoke` logic. The alert process name it looks for matches `internal/startupfail/alert.go`; behaviour on a real
  macOS runner stays unproven.
- v0.4.6 fixer commits.

Only a CI run proves: composite-step status scoping, `ImageOS` on each runner, the macOS steps, disk and real times.
