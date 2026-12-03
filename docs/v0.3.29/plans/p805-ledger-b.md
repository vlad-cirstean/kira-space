# P805 ledger, Stream B

Comments kept over 2 lines, one entry each; line = first line at the commit that keeps it.

- apps/kira-space/internal/codeworkspace/textpos.go:5 (6 lines): rule list: line splitting, UTF-16 units, clamping
- apps/kira-space/internal/codeworkspace/textpos_test.go:8 (12 lines): fixture row table, one row per textpos.go rule
- apps/kira-space/internal/gitclient/runner.go:71 (7 lines): configOverrides rationale list, one reason per -c option
- apps/kira-space/internal/gitclient/runner.go:88 (6 lines): hygieneEnv rationale list, one reason per variable
- apps/kira-space/internal/githost/github/runner.go:48 (11 lines): one line per env var, each with its reason
- apps/kira-space/internal/gitops/errors.go:12 (3 lines): multi-step invariant: why the conflict check anchors on line start
- apps/kira-space/internal/gitpath/gitpath.go:1 (8 lines): two-tier normalization rule
- apps/kira-space/internal/gitpreflight/pull.go:107 (7 lines): ordered first-match-wins ladder of six steps
- apps/kira-space/internal/gitprepare/output.go:35 (6 lines): ticket ordering invariant for onBatch delivery
- apps/kira-space/internal/gitprepare/runner.go:138 (3 lines): os/exec ErrWaitDelay behavior
- apps/kira-space/internal/gitreview/resolve.go:114 (8 lines): numbered resolution order, three ordered steps
- apps/kira-space/internal/gitrpc/graph.go:199 (3 lines): resume-through-row invariant across loadMore and stream re-open
- apps/kira-space/internal/gitrpc/handlers.go:54 (3 lines): per-connection fan-out and ordering invariant
- apps/kira-space/internal/gitsession/comments.go:222 (3 lines): tier table: anchorOne's per-tier projection rules.
- apps/kira-space/internal/gitsession/incremental.go:312 (4 lines): tier state table: three delta tiers and when each applies.
- apps/kira-space/internal/gitsession/ops.go:379 (4 lines): RunOp step order: ordered multi-step invariant (lookup, prepare, write, stop on failure, read back).
- apps/kira-space/internal/gitsession/registry.go:1 (3 lines): package doc: gitsession's model and its layering constraint (no bridge import).
- apps/kira-space/internal/gitsession/remote.go:254 (4 lines): RunRemote step order: ordered multi-step invariant (slot, protection, lease, askpass, spawn, readback).
- apps/kira-space/internal/gitsession/walk.go:249 (5 lines): Stream step order: ordered multi-step invariant (ensureFresh, clamp, replay, one git page, emit) plus the emit-under-mu stall rule.
- apps/kira-space/internal/gitsession/worktree.go:209 (3 lines): security model: DirtyToken is the destructive-discard confirmation, so what it covers and omits is load-bearing.
- apps/kira-space/internal/gitstore/store.go:1 (3 lines): package doc

## Cross-stream

