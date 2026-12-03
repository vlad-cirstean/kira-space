# P805 ledger, Stream A

Comments kept over 2 lines, one entry each; line = first line at the commit that keeps it.

- apps/kira-space/internal/mask/mask.go:1 (6 lines): package doc, security model (key never shapes redaction, tag semantics).
- apps/kira-space/internal/dbmcp/server.go:1 (3 lines): package doc.
- apps/kira-space/internal/dbmcp/server.go:452 (3 lines): upstream go-sdk bug workaround with its trigger and the masked-row-data reason.
- apps/kira-space/internal/dbmcp/tools.go:144 (3 lines): multi-step invariant, gate order of runQuery.
- apps/kira-space/internal/dbmcp/tools.go:315 (4 lines): security model, held-result lifetime and withholding paths.
- apps/kira-space/internal/dbmcp/tools.go:533 (3 lines): multi-step invariant, EXPLAIN ordering and fail-closed behaviour.
- apps/kira-space/internal/dbmcp/tools.go:794 (3 lines): per-engine workaround, plan text leaks row values on masked connections.

## Cross-stream

