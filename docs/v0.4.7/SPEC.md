# v0.4.7: faster PR CI

Owner, 2026-12-27: "start the next chapter optimising the ci". The owner wants the work itself
faster, not more job splitting or more runners. First phase is `P978`. Branch: `chapter/v0.4.7`.

Baseline (v0.4.6, commit `e9d19ded32`): 32 min wall. `app (macOS)` 32 min, `gpui-window` 22 min,
`ui` 20 min, `app-stage` and `visual` 15 min. No job caches compiled Rust output. Cache entries seen
in that one run already total 8.6 GB against GitHub's 10 GB default, so compiled output does not fit
beside them unchanged.

| Phase | Scope | Status |
|---|---|---|
| P978: Light compile profile for the PR macOS bundle | A `ci` profile (no optimisation, more codegen units) for `app (macOS)` in `pr.yml` only. `release.yml` and the shipped app keep the release profile. Result: `ci` profile (no optimisation) for the PR macOS bundle and clippy. Linux stage build, smoke and lint green locally. Not run in CI: macOS job time (was 1949 s) is unmeasured; the draft PR measures it. | Done |
| P979: Merge and trim CI jobs | Audit of every job of every workflow: 24 PR jobs become 12 real ones and 2 stand-ins for retired check names, one Mac request instead of two. Go shards, matrix groups, db-compat halves, site shots and macOS checks merge; repeated adapter runs and image caches go. Nothing that loses coverage: those options wait for the owner's yes in the plan. Result: 12 real PR jobs and 2 stand-ins, one Mac request. By owner decision the 300 MB bundle size check is gone. All 14 required check names are kept in `pr.yml`. Not run in CI: job times, the merged jobs and the macOS steps are unmeasured; the draft PR measures them. | Done |
| P980: Cache compiled Rust dependencies | Stable mtimes for the patched crates, save even when a job fails, keys without the commit SHA, a warm-up that builds on main and also runs on a schedule. Settle storage first: measured sizes, then fit within 10 GB or use an external store (owner has an S3-compatible MEGA account; secrets are added by the owner only). Include the missing Go build cache in `app-stage`. Result: GitHub's own cache, three compiled dependency sets (386, 388, 534 MB on Linux); local restores compile no dependency. Not run in CI: cache hits, job times and the macOS cache size are unmeasured; the draft PR measures them. | Done |
| P981: Trim checks inside the jobs | Owner, 2026-12-27: find duplicated or mostly useless checks inside the steps and scripts the jobs run (packaging verification, lint, dead-code, docs and guard checks, test suites), not only whole jobs. Drop what another check already proves; anything that loses coverage waits for the owner. Result: dropped duplicate checks and the owner-approved ones (spec lock, retired class guard, two-window prompt spec, example apps, macOS `go build`). The new shortcut test found Linux never released a replaced capture chord; fixed in `kira-app/src/shortcut.rs`, macOS unchanged. Not run in CI: time saved is unmeasured. | Done |
| P982: Chapter close | Review, fixes, close record, PR. Result: review round 1 found 0 high, 3 medium, 4 low, 1 note, all fixed (theme token rules restored; `db-compat` limit and per-row timeout; Linux take-back of a just released chord; cache key, dead flag, stale doc line). The `install smoke (macOS)` fix is on the branch. Nothing has run in CI: job times, cache hits, macOS cache size and the macOS steps are unmeasured; the draft PR measures them. The install-smoke fix runs only in a release. | Done |

The chapter also carries an approved fix of the `install smoke (macOS)` step of `release.yml` (branch `fix/install-smoke`). It has no phase of
its own; its commit lands on the chapter branch.

Owner, after the merge: remove `checks (macOS)` and `site shots (Linux)` from the ruleset "Protected branches" (`plans/P979.md`).
