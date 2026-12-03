# P804 ledger, Stream F

Comments kept over 2 lines, one entry each; line = first line at the commit that keeps it.

- apps/kira-space/tests/ui/studio/interaction.spec.ts:32 (4 lines): upstream WebKit workaround with trigger (Mac userAgent, clipboard) plus tier gaps.
- apps/kira-space/tests/ui/studio/tree.spec.ts:30 (3 lines): tier limits of the mock runtime (no Events.On, no backing store).
- apps/kira-space/tests/ui/studio/support/measure.ts:78 (7 lines): measurement method, why end-to-end scroll deltas conflate frame scheduling (real-browser trigger).
- apps/kira-space/tests/ui/studio/support/tooltip.ts:10 (7 lines): upstream reka hover workaround, trigger and measured retry window.
- apps/kira-space/tests/ui/support/gitStreamMock.ts:87 (5 lines): module contract, wire-format and install-path constraints (S4)
- apps/kira-space/internal/flowharness/harness.go:1 (14 lines): package doc with the flow-test usage example (S4).
- apps/kira-space/tests/claude/details_bench_revise_test.go:3 (3 lines): benchmark flow definitions F1b and F3b, arms T and R (S4).
- apps/kira-space/tests/unit/ade-v2-board-parity.spec.ts:33 (7 lines): parity contract, the four normalizations and the divergences (S4).
- apps/kira-space/tests/unit/studio/grid-clipboard-formats-safety.spec.ts:1 (3 lines): clipboard formula-injection security rationale (S4).
- apps/kira-space/tests/unit/studio/match-index.spec.ts:19 (3 lines): reactivity and key-shape rationale behind the tests (S4).
- apps/kira-space/tests/unit/studio/tree-state.spec.ts:1 (3 lines): reactivity rationale behind the tests (S4).
- packages/git-ipc/src/blobFrame.ts:1 (5 lines): wire format layout of the blob frame (S4).
- packages/git-ipc/src/graphChunkCodec.ts:1 (8 lines): the four schema drift guards (S4).
- packages/shared/caps.ts:98 (4 lines): catalog seed keys read by check-catalog (machine-read).
- packages/shared/domain/collections.ts:12 (5 lines): what the mirror deliberately is not, and why (S4).
- packages/shared/domain/http.ts:110 (3 lines): body-mode vocabulary and the unimplemented Postman graphql mapping (S4).
- packages/shared/domain/http.ts:224 (3 lines): zod pinned-version workaround for the settings default (S4).
- packages/shared/domain/http.ts:295 (3 lines): why the method token set exists (S4).
- packages/git-ipc/src/contract.ts:1277 (3 lines): wire-contract invariant for the review range diff (anchoring and cache-key reasoning) (S4).
- packages/shared/protocol/events.ts:126 (4 lines): hand-written app-metrics payload semantics (cpuPercent normalization, memoryBytes per OS, totals) (S4).
- apps/kira-space/tests/unit/studio/api-collections-delete-orphans-cache.spec.ts:101 (6 lines): ASCII diagram of the seeded tree the cascade assertions walk (S4).

## Cross-stream
