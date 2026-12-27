# v0.4.7: faster PR CI

Owner, 2026-12-27: "start the next chapter optimising the ci". The owner wants the work itself
faster, not more job splitting or more runners. First phase is `P978`. Branch: `chapter/v0.4.7`.

Baseline (v0.4.6, commit `e9d19ded32`): 32 min wall. `app (macOS)` 32 min, `gpui-window` 22 min,
`ui` 20 min, `app-stage` and `visual` 15 min. No job caches compiled Rust output. Cache entries seen
in that one run already total 8.6 GB against GitHub's 10 GB default, so compiled output does not fit
beside them unchanged.

| Phase | Scope | Status |
|---|---|---|
| P978: Light compile profile for the PR macOS bundle | A `ci` profile (no optimisation, more codegen units) for `app (macOS)` in `pr.yml` only. `release.yml` and the shipped app keep the release profile. | Open |
| P979: Cache compiled Rust dependencies | Stable mtimes for the patched crates, save even when a job fails, keys without the commit SHA, a warm-up that builds on main and also runs on a schedule. Settle storage first: measured sizes, then fit within 10 GB or use an external store (owner has an S3-compatible MEGA account; secrets are added by the owner only). Include the missing Go build cache in `app-stage`. | Open |
| P980: Chapter close | Review, fixes, close record, PR. | Open |
