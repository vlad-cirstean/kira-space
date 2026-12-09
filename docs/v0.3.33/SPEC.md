# v0.3.33

Chapter v0.3.33, branch `chapter/v0.3.33`, tag `v0.3.33`. First phase `P850` (highest phase: `P849`,
chapter v0.3.32 close). Starts from `main` at v0.3.32 (`061c41790`).

Owner request 2026-12-09: run the real `claude` tests after v0.3.32 and open a PR for what they find.
Run on v0.3.32 and v0.3.31: `TestAdeReviewLost` fails on both, so it predates the chapter. `TestAdeManualSession`,
`TestAdeRestoreSessionContinue` and `TestAdeReviewStep` failed once at 90 to 180 s and passed on rerun
(model latency, not a regression).

| # | Phase | Status |
|---|-------|--------|
| P850: `TestAdeReviewLost` fails on real claude | Root-cause and fix: `review_test.go:195` "condition not met within 3m0s" on v0.3.31 and v0.3.32. Fix the product bug, or the test if the test is wrong. Rerun `TestAdeReviewStep|TestAdeReviewLost` with `-count=1` after the fix. | Todo |
