# P804 ledger, Stream A

Comments kept over 2 lines, one entry each; line = first line at the commit that keeps it.

- apps/kira-space/internal/mask/mask.go:1 (6 lines): package doc, security model (key never shapes redaction, tag semantics).
- apps/kira-space/internal/dbmcp/server.go:1 (3 lines): package doc.
- apps/kira-space/internal/dbmcp/server.go:452 (3 lines): upstream go-sdk bug workaround with its trigger and the masked-row-data reason.
- apps/kira-space/internal/dbmcp/tools.go:144 (3 lines): multi-step invariant, gate order of runQuery.
- apps/kira-space/internal/dbmcp/tools.go:315 (4 lines): security model, held-result lifetime and withholding paths.
- apps/kira-space/internal/dbmcp/tools.go:533 (3 lines): multi-step invariant, EXPLAIN ordering and fail-closed behaviour.
- apps/kira-space/internal/dbmcp/tools.go:794 (3 lines): per-engine workaround, plan text leaks row values on masked connections.
- apps/kira-space/internal/dbmcp/browse.go:476 (3 lines): multi-step invariant, browse_table gate order.
- apps/kira-space/internal/dbmcp/held.go:49 (4 lines): security model, held-result text lifetime and cap.
- apps/kira-space/internal/dbmcp/http.go:112 (3 lines): security model, why bindHTTP never falls back to another port.
- apps/kira-space/internal/enginecache/generation.go:3 (4 lines): multi-step invariant, generation snapshot and race rule.
- apps/kira-space/internal/enginecache/lru.go:1 (3 lines): package doc.
- apps/kira-space/internal/execcmd/kubectl.go:414 (3 lines): security model, Secrets output rewrite and fail-closed rule.
- apps/kira-space/internal/execcmd/outside.go:100 (4 lines): security model, fail-closed probe contract.
- apps/kira-space/internal/execcmd/parse.go:1 (3 lines): package doc.
- apps/kira-space/internal/execcmd/view.go:194 (4 lines): grammar table, raw view line-break rules.
- apps/kira-space/internal/keptvars/entry.go:1 (3 lines): package doc.
- apps/kira-space/internal/maskrules/service.go:204 (4 lines): security model, why the correlation key leaves the process.
- apps/kira-space/internal/adapters/adapter.go:1 (12 lines): package doc with the adapter rules list.
- apps/kira-space/internal/adapters/errors.go:244 (3 lines): security model, scanQuote backslash rule.
- apps/kira-space/internal/adapters/errors.go:341 (4 lines): security model, comment stripping and executable comments.
- apps/kira-space/internal/adapters/errors.go:510 (3 lines): security model, read-only escalation backstop.
- apps/kira-space/internal/adapters/errors.go:526 (4 lines): security model, hidden statement backstop and its two rejects.
- apps/kira-space/internal/queryplan/plan.go:1 (4 lines): package doc.
- apps/kira-space/internal/queryplan/statements.go:14 (4 lines): security model, embedded semicolon guard.

## Cross-stream

