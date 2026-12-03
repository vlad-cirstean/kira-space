# P804 iter2 ledger, Stream B

- apps/kira-space/internal/gitclient/runner.go:1 (29 words): package doc.
- apps/kira-space/internal/gitclient/runner.go:73 (57 words): grammar table, one entry per forced `-c` option.
- apps/kira-space/internal/gitclient/runner.go:91 (44 words): grammar table, one entry per forced env var.
- apps/kira-space/internal/gitpreflight/operation.go:83 (30 words): precedence table, rebase before merge before cherry-pick.
- apps/kira-space/internal/gitpreflight/pull.go:107 (30 words): grammar table, the pull strategy ladder.
- apps/kira-space/internal/gitreview/resolve.go:116 (31 words): multi-step invariant, base resolution order.
- apps/kira-space/internal/gitsession/incremental.go:310 (38 words): grammar table, the FileDelta tiers 0 to 2.

- apps/kira-space/internal/codeworkspace/textpos.go:5 (82 words): grammar or state table, numbered position rules
- apps/kira-space/internal/gitsession/comments.go:221 (35 words): grammar or state table, anchor tiers

- apps/kira-space/internal/codeworkspace/textpos_test.go:8 (53 words): grammar or state table, fixture rows per rule
- apps/kira-space/internal/gitprepare/doc.go:1 (137 words): package doc, guard list and caller guards
- apps/kira-space/internal/graphplane/plane.go:1 (46 words): package doc, wire frame table

- apps/kira-space/internal/gitpath/gitpath.go:1 (62 words): package doc, tier table

- apps/kira-space/internal/githost/github/doc.go:1 (62 words): package doc, multi-point

- apps/kira-space/internal/githost/azure/remote.go:15 (40 words): list of remote forms

- apps/kira-space/internal/gitsearch/doc.go:1 (70 words): package doc, regex divergence

- apps/kira-space/internal/gitrpc/contract.go:1 (45 words): package doc, two sentences

- apps/kira-space/internal/githost/azure/doc.go:1 (35 words): package doc, repo shape

## Cross-stream

## False positives

- apps/kira-space/internal/ade/board.go:232 state.yaml
- apps/kira-space/internal/ade/statefile.go:25 state.yaml
- apps/kira-space/internal/ade/statefile.go:285 state.yaml
- apps/kira-space/internal/ade/agenttools.go:145 state.yaml
- apps/kira-space/internal/ade/detailssubmit.go:229 state.yaml
- apps/kira-space/internal/ade/gitintercept.go:473 state.yaml
- apps/kira-space/internal/ade/gitintercept.go:96 state.yaml
- apps/kira-space/internal/ade/detailshandlers.go:268 state.yaml
- apps/kira-space/internal/ade/detailshandlers.go:315 links.yaml
- apps/kira-space/internal/ade/detailsmigrate.go:109 links.yaml
- apps/kira-space/internal/ade/foundlinks.go:101 links.yaml
- apps/kira-space/internal/repocfg/patch.go:144 stem.yaml
