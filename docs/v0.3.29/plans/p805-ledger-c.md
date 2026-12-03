# P805 ledger, Stream C

Comments kept over 2 lines, one entry each; line = first line at the commit that keeps it.

- apps/kira-space/internal/appwire/appwire.go:1 (4 lines): package doc, composition root and its layering position.
- apps/kira-space/internal/bridge/adewire/wire.go:1 (4 lines): package doc, wire contract rules (always present, pointer nullable).
- apps/kira-space/internal/connections/service.go:699 (3 lines): multi-step invariant, attemptConnect step order and abort check points.
- apps/kira-space/internal/ipcfixture/frozen.go:277 (4 lines): state table, the three kafka Group-section row masks and why each differs.
- apps/kira-space/internal/apivars/resolve.go:48 (3 lines): grammar, ParseReference all-or-nothing pipeline rules.
- apps/kira-space/internal/apivars/resolve.go:95 (4 lines): multi-step invariant, which kinds get sanitized and what onResolved receives.
- apps/kira-space/internal/apivars/resolve.go:207 (3 lines): security model, nested deferred secret refs and why pipelines skip them.
- apps/kira-space/internal/grpcclient/descriptors.go:148 (3 lines): cache-key invariant, why metadata values are excluded and the key is mode-aware.

## Cross-stream
