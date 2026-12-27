import { z } from 'zod';
import { type ConnectionKind, ROW_ESTIMATE_KINDS } from './connection';
import { keptStagedSchema } from './kept';

const dbMcpModeSchema = /*#__PURE__*/ z.enum(['read', 'write', 'ddl']);
export type DbMcpMode = z.infer<typeof dbMcpModeSchema>;
export type DbMcpEnforcement = 'session' | 'app' | 'none';

// Mirror of internal/dbmcp/timeout.go timeoutEnforcementOf: what stops a statement past the
// statement timeout, per mode. Pinned by the flow test.
export function statementTimeoutEnforcementOf(kind: string): Record<DbMcpMode, DbMcpEnforcement> {
  const all = (e: DbMcpEnforcement): Record<DbMcpMode, DbMcpEnforcement> => ({
    read: e,
    write: e,
    ddl: e,
  });
  switch (kind) {
    case 'postgres':
      return all('session');
    case 'mysql':
    case 'clickhouse':
      return { read: 'session', write: 'app', ddl: 'app' };
    case 'mariadb':
      return { read: 'session', write: 'session', ddl: 'app' };
    case 'sqlite':
    case 'mongodb':
    case 'redis':
      return all('app');
    default:
      return all('none');
  }
}

export type ExpensiveQueryCheck = 'plan' | 'off' | 'none';

// Mirror of internal/dbmcp/expensive.go expensiveCheckOf: none, off (MCP auto_explain switch off)
// or plan. Pinned by the flow test.
export function expensiveQueryCheckOf(kind: string, autoExplain: boolean): ExpensiveQueryCheck {
  if (!ROW_ESTIMATE_KINDS.has(kind as ConnectionKind)) return 'none';
  return autoExplain ? 'plan' : 'off';
}
// bridge/dbmcp.go's DbMcpPendingResponse: the exact text the AI client receives on send.
const dbMcpPendingResponseSchema = /*#__PURE__*/ z.object({
  requestId: z.string(),
  text: z.string(),
  isError: z.boolean(),
  raw: z.string().default(''),
  script: z
    .object({ source: z.string(), hash: z.string() })
    .nullish()
    .transform((v) => v ?? null),
  keep: z
    .array(keptStagedSchema)
    .nullish()
    .transform((v) => v ?? []),
});
export type DbMcpPendingResponse = z.infer<typeof dbMcpPendingResponseSchema>;

const dbMcpTablesListingSchema = /*#__PURE__*/ z.object({
  tables: /*#__PURE__*/ z.array(/*#__PURE__*/ z.object({ ref: z.string(), kind: z.string() })),
  truncated: z.boolean(),
});
export type DbMcpTablesListing = z.infer<typeof dbMcpTablesListingSchema>;
