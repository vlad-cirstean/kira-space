# P805 iter2 ledger, Stream A

- apps/kira-space/internal/dbmcp/server.go:1 (45 words): package doc.
- apps/kira-space/internal/dbmcp/server.go:456 (36 words): upstream-bug workaround, go-sdk panic recovery.
- apps/kira-space/internal/dbmcp/tools.go:146 (38 words): multi-step invariant, runQuery gate order.
- apps/kira-space/internal/dbmcp/tools.go:319 (58 words): security model, held result lifetime.
- apps/kira-space/internal/dbmcp/tools.go:802 (29 words): security model, masked plan text leak.
- apps/kira-space/internal/mask/mask.go:1 (61 words): package doc and security model.
- apps/kira-space/internal/adapters/s3/adapter.go budget: exported docs at one-sentence floor, no S4 kind.
- apps/kira-space/internal/dbmcp/approval.go budget: exported field docs at one-sentence floor, no S4 kind.
- apps/kira-space/internal/dbmcp/server.go budget: exported config docs at one-sentence floor, no S4 kind.
- apps/kira-space/internal/dbmcp/tools.go budget: gate-order and security comments held up by the entries above.
- apps/kira-space/internal/mask/mask.go budget: package doc and security rationale held up by the entry above.
- apps/kira-space/internal/storage/model/settings.go budget: exported leaf docs at one-sentence floor, no S4 kind.
- apps/kira-space/internal/storage/repos/adetask.go budget: exported method docs at one-sentence floor, no S4 kind.
- apps/kira-space/internal/adapters/postgres/postgres_test.go budget: test docs state the pinned behaviour; most are the why.
- apps/kira-space/internal/execcmd/table.go budget: exported docs held by R3 (never delete an exported doc).
- apps/kira-space/internal/adapters/mysqlfamily/mysqlfamily_test.go budget: test docs state the pinned engine behaviour; most are the why.
- apps/kira-space/internal/dbmcp/exec_tools.go budget: exported config field docs held by R3 (never delete an exported doc).
- apps/kira-space/internal/storage/model/adetask.go budget: exported row docs held by R3 (never delete an exported doc).
- apps/kira-space/internal/adapterhost/router.go budget: concurrency comments (teardown races, epoch) hold the why.
- apps/kira-space/internal/adapters/kafka/kafka_test.go budget: scenario docs state the pinned behaviour; most are the why.
- apps/kira-space/internal/adapters/mongo/mongo_test.go budget: scenario docs state the pinned behaviour; most are the why.
- apps/kira-space/internal/adapters/sqltext.go budget: exported docs held by R3 (never delete an exported doc).
- apps/kira-space/internal/adapters/adapter.go:1 (123 words): package doc and per-adapter rule list.
- apps/kira-space/internal/dbmcp/browse.go:475 (29 words): multi-step invariant, browseTable gate order.
- apps/kira-space/internal/adapterhost/host.go budget: exported docs held by R3; concurrency comments hold the why.
- apps/kira-space/internal/adapters/adapter.go budget: package doc rule list and interface method docs held by R3.
- apps/kira-space/internal/adapters/mysqlfamily/client.go budget: driver-quirk comments hold the why.
- apps/kira-space/internal/adapters/sqlite/catalog.go budget: pragma and catalog quirk comments hold the why.
- apps/kira-space/internal/dbmcp/browse.go budget: masking leak-model comments and gate order held by the entry above.
- apps/kira-space/internal/execcmd/view.go:192 (46 words): grammar, raw view wrap rule.
- apps/kira-space/internal/adapters/clickhouse/clickhouse_test.go budget: test docs state the pinned engine behaviour; most are the why.
- apps/kira-space/internal/adapters/kafka/read.go budget: offset-window comments hold the why; helper docs are one line.
- apps/kira-space/internal/adapters/mysqlfamily/console.go budget: transaction-wrap comments hold the why.
- apps/kira-space/internal/adapters/postgres/console.go budget: transaction-wrap comments hold the why.
- apps/kira-space/internal/execcmd/view.go budget: exported docs held by R3; wrap grammar held by the entry above.
- apps/kira-space/internal/maskreview/service.go budget: exported docs held by R3 (never delete an exported doc).
- apps/kira-space/internal/adapters/mysqlfamily/adapter.go budget: remaining comments are one-line whys or exported docs held by R3.
- apps/kira-space/internal/adapters/postgres/client.go budget: remaining comments are one-line whys or exported docs held by R3.
- apps/kira-space/internal/adapters/redis/redis_test.go budget: remaining comments are one-line whys or exported docs held by R3.
- apps/kira-space/internal/adapters/sqlite/adapter.go budget: remaining comments are one-line whys or exported docs held by R3.
- apps/kira-space/internal/adapters/sqlmutate.go budget: remaining comments are one-line whys or exported docs held by R3.
- apps/kira-space/internal/execcmd/git.go budget: remaining comments are one-line whys or exported docs held by R3.
- apps/kira-space/internal/proof/service.go budget: remaining comments are one-line whys or exported docs held by R3.
- apps/kira-space/internal/storage/model/connection.go budget: remaining comments are one-line whys or exported docs held by R3.
- apps/kira-space/internal/adapters/clickhouse/console.go budget: remaining comments are one-line whys or exported docs held by R3.
- apps/kira-space/internal/adapters/redis/console.go budget: remaining comments are one-line whys or exported docs held by R3.
- apps/kira-space/internal/adapters/sqlparams.go budget: remaining comments are one-line whys or exported docs held by R3.
- apps/kira-space/internal/adapters/sqs/read.go budget: remaining comments are one-line whys or exported docs held by R3.
- apps/kira-space/internal/dbmcp/permissions.go budget: remaining comments are one-line whys or exported docs held by R3.
- apps/kira-space/internal/dbmcp/script_tools.go budget: remaining comments are one-line whys or exported docs held by R3.
- apps/kira-space/internal/execcmd/selectq.go budget: remaining comments are one-line whys or exported docs held by R3.
- apps/kira-space/internal/storage/repos/adehandover.go budget: remaining comments are one-line whys or exported docs held by R3.
- apps/kira-space/internal/storage/repos/adesessions.go budget: remaining comments are one-line whys or exported docs held by R3.

## Cross-stream

## False positives
