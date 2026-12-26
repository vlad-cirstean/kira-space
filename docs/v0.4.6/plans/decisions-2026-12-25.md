# Decisions, 2026-12-25

Owner delegated these open questions to the main session ("decide yourself").

- Spec-lock per-commit rule: exempt exactly `03346b8f3`, `96f32e631`, `70f1f5939` after their diffs are
  checked for weakened assertions. Start date unchanged.
- Task title bar `padding-left` check: kept. GPUI app and driver answer it.
- Repo settings form: rebuild it, with the four additive test-support edits. No spec assertion changes.
- Rust duplication check: skips `use` declarations only. Limit stays 30.
- CI builds the macOS app (already in P969).
- P968: after removal the only way back is a recorded commit; site shots come from GPUI renders (not
  committed); browser-only tests may be dropped with a recorded reason after review; look baseline is text
  dumps. The go for the deletion itself stays with the owner.
- Virtualised run log and lists stay virtualised; the driver reads their full text.

Not covered: the session 2 L6 merge is a permission prompt in that session, and GitHub required checks are
an owner-only setting.

## Exemption `e2fc246a9e`

Reported by the coordinator session, recorded from its account: the owner approved exempting `e2fc246a9e` from the
spec-lock per-commit rule on 2026-12-25. The answer was "4 fix" to "an earlier commit mixes a test lock entry with
product code; it needs a one-commit exemption". The explanation of what the exemption does was given the same
evening (2026-12-25, 20:09 UTC). No objection followed. The commit touches no spec.
