# P963 wire session status

Session 3, stopped. No agents running, no scheduled checks, no subscriptions.

- Landed: P963 packets A, B, C (strict requests, recorded values, required fields, completeness check), both reviews
  fixed. Mocks must carry every always-sent field; a new bound method or channel needs a recorded value.
- `check:phase` (base `bca85ca9`): not green. Green: lint, dead code, cycles, licences, Go tests, clippy, generated
  wire code. Failing, filed as P963-9 to P963-11: duplication, crate rules, three Rust test targets. Nested lint and
  cargo-shear did not run (the script stops before them).
- P963 is not complete: needs that gate green. Not confirmed by hand: a missing field and a removed recorded entry
  each fail (the unknown field case was).
- P961 closing check: same gate, not green.
- Open requests: `requests-P963-wire.md`. P967 planned only, P969 not started.
