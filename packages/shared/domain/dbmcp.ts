import { z } from 'zod';
import { type ConnectionKind, ROW_ESTIMATE_KINDS } from './connection';
import { keptStagedSchema, keptUseSchema } from './kept';

export const dbMcpStatusSchema = /*#__PURE__*/ z.object({
  running: z.boolean(),
  command: z.string(),
  agentAvailable: z.boolean(),
  probed: z.array(z.string()),
  // Token expiry, RFC 3339; "" when nothing is running or not yet stamped.
  expiresAt: z.string(),
  error: z.string(),
});
export type DbMcpStatus = z.infer<typeof dbMcpStatusSchema>;

// mcpinstall.Install's outcome vocabulary.
export const dbMcpInstallResultSchema = /*#__PURE__*/ z.object({
  outcome: /*#__PURE__*/ z.enum(['installed', 'notFound', 'installFailed']),
  detail: z.string(),
  probed: z.array(z.string()),
});
export type DbMcpInstallResult = z.infer<typeof dbMcpInstallResultSchema>;

// Payloads of the dbmcp approval kinds (internal/dbmcp/approval_item.go); common item fields are
// approvals.ts's.
export const dbMcpApprovalPlanIssueSchema = /*#__PURE__*/ z.object({
  severity: /*#__PURE__*/ z.enum(['warn', 'info']),
  code: z.string(),
  message: z.string(),
});
export const dbMcpApprovalPlanSchema = /*#__PURE__*/ z.object({
  estimatedRowsRead: z.number().nullable(),
  thresholdRows: z.number(),
  overThreshold: z.boolean(),
  issues: z.array(dbMcpApprovalPlanIssueSchema),
  issuesOmitted: z.number(),
});
export type DbMcpApprovalPlan = z.infer<typeof dbMcpApprovalPlanSchema>;

export const dbMcpModeSchema = /*#__PURE__*/ z.enum(['read', 'write', 'ddl']);
export type DbMcpMode = z.infer<typeof dbMcpModeSchema>;
// A run_query mode, or masked for a browse_table read.
export const dbMcpPayloadModeSchema = /*#__PURE__*/ z.enum(['read', 'write', 'ddl', 'masked']);
export type DbMcpEnforcement = 'session' | 'app' | 'none';

// Mirror of internal/dbmcp/permissions.go: writeConsoleKinds, enforcementOf, accessOf; the flow
// test's list contract pins both sides.
const WRITE_CONSOLE_KINDS: ReadonlySet<string> = /*#__PURE__*/ new Set([
  'postgres',
  'mysql',
  'mariadb',
  'sqlite',
  'clickhouse',
  'mongodb',
  'redis',
]);
export function hasWriteConsole(kind: string): boolean {
  return WRITE_CONSOLE_KINDS.has(kind);
}

export function enforcementOf(kind: string): DbMcpEnforcement {
  if (['postgres', 'mysql', 'mariadb', 'sqlite', 'clickhouse'].includes(kind)) return 'session';
  if (kind === 'mongodb' || kind === 'redis') return 'app';
  return 'none';
}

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

export interface DbMcpAccessInput {
  kind: string;
  readOnly: boolean;
  read: string;
  write: string;
  ddl: string;
}

export function accessSummaryOf(c: DbMcpAccessInput): string {
  const parts: string[] = [];
  for (const mode of dbMcpModeSchema.options) {
    const configured = c[mode];
    const blocked = mode !== 'read' && (c.readOnly || !hasWriteConsole(c.kind));
    if (blocked || (configured !== 'allow' && configured !== 'prompt')) continue;
    parts.push(configured === 'prompt' ? `${mode} (approval)` : mode);
  }
  return parts.length > 0 ? parts.join(', ') : 'none';
}

// jq filters a run_query or exec call carries: the select the agent gets back and the names the
// keep stores; absent when none.
const filterFields = {
  select: z.string().optional(),
  keeps: z.array(z.string()).optional(),
};

const dbLocationShape = {
  host: z.string().default(''),
  path: z.string().default(''),
};

const dbKeptShape = {
  params: z.array(z.string()).default([]),
  placeholders: z.array(z.string()).default([]),
  kept: z.array(keptUseSchema).default([]),
  ...filterFields,
};

export const dbQueryPayloadSchema = /*#__PURE__*/ z.object({
  connectionId: z.string(),
  statement: z.string(),
  // Declared mode, statement shape and, for read items, what backs mode read.
  mode: dbMcpPayloadModeSchema,
  detected: z.string(),
  enforcement: z.string(),
  explain: z.boolean().default(false),
  plan: dbMcpApprovalPlanSchema.nullable(),
  // Offers "review the result"; reviewResult says settings already do.
  reviewOffered: z.boolean().default(false),
  reviewResult: z.boolean().default(false),
  ...dbKeptShape,
  ...dbLocationShape,
});
export type DbQueryPayload = z.infer<typeof dbQueryPayloadSchema>;

export const dbMcpLimitHitSchema = /*#__PURE__*/ z.object({
  limit: z.string(),
  measured: z.number(),
  max: z.number(),
  unit: z.enum(['ms', 'rows']),
});
export type DbMcpLimitHit = z.infer<typeof dbMcpLimitHitSchema>;

export const dbExemptionPayloadSchema = /*#__PURE__*/ z.object({
  connectionId: z.string(),
  statement: z.string(),
  mode: dbMcpPayloadModeSchema,
  detected: z.string(),
  enforcement: z.string(),
  reason: z.string(),
  limits: z.array(dbMcpLimitHitSchema).min(1),
  plan: dbMcpApprovalPlanSchema.nullable(),
  reviewOffered: z.boolean().default(false),
  reviewResult: z.boolean().default(false),
  ...dbKeptShape,
  ...dbLocationShape,
});
export type DbExemptionPayload = z.infer<typeof dbExemptionPayloadSchema>;

export const dbResponsePayloadSchema = /*#__PURE__*/ z.object({
  connectionId: z.string(),
  statement: z.string(),
  isError: z.boolean(),
  bytes: z.number(),
  alreadyRan: z.boolean(),
  // Declared mode; requested says the approver asked for this review, not a setting.
  mode: dbMcpPayloadModeSchema.optional(),
  requested: z.boolean().default(false),
  // A select or keep ran on the held result; rawBytes sizes the raw result read.
  filtered: z.boolean().default(false),
  ...filterFields,
  rawBytes: z.number().default(0),
  params: z.array(z.string()).default([]),
  placeholders: z.array(z.string()).default([]),
  kept: z.array(keptUseSchema).default([]),
  ...dbLocationShape,
});
export type DbResponsePayload = z.infer<typeof dbResponsePayloadSchema>;

// One param or env entry of a script request. A secret's value is always empty; saved says it comes
// from the script's saved secrets.
export const scriptValueSchema = /*#__PURE__*/ z.object({
  name: z.string(),
  value: z.string(),
  secret: z.boolean(),
  saved: z.boolean(),
  fromVar: z.string(),
});
export type ScriptValue = z.infer<typeof scriptValueSchema>;

export const scriptRunPayloadSchema = /*#__PURE__*/ z.object({
  scriptId: z.string(),
  description: z.string(),
  command: z.string(),
  cwd: z.string(),
  params: z.array(scriptValueSchema),
  env: z.array(scriptValueSchema),
});
export type ScriptRunPayload = z.infer<typeof scriptRunPayloadSchema>;

// api.request item payload (dbmcp apiPayload). Values as the agent sent them: a credential stays
// {{name}}, a secret variable is "••••".
const apiPairSchema = /*#__PURE__*/ z.object({ name: z.string(), value: z.string() });
export const apiInputSchema = /*#__PURE__*/ z.object({
  name: z.string(),
  state: z.enum(['needed', 'stored']),
  origin: z.string(),
  keptId: z.string().optional(),
  keepMinutes: z.number().default(60),
});
export type ApiInput = z.infer<typeof apiInputSchema>;

const apiBodySchema = /*#__PURE__*/ z.object({
  contentType: z.string(),
  text: z.string(),
  truncated: z.boolean(),
  form: z.array(apiPairSchema).nullable(),
});

export const apiRequestPayloadSchema = /*#__PURE__*/ z.object({
  method: z.string(),
  url: z.string(),
  host: z.string(),
  environment: z.object({ id: z.string(), name: z.string(), color: z.string() }).nullable(),
  query: z.array(apiPairSchema),
  headers: z.array(apiPairSchema.extend({ masked: z.boolean() })),
  auth: z.object({ scheme: z.string(), display: z.string() }).nullable(),
  body: apiBodySchema.nullable(),
  variables: z.array(z.object({ name: z.string(), value: z.string(), secret: z.boolean() })),
  credentials: z.array(z.object({ name: z.string(), hosts: z.array(z.string()) })),
  followRedirects: z.boolean(),
  timeoutSeconds: z.number(),
  kept: z
    .array(keptUseSchema)
    .nullish()
    .transform((v) => v ?? []),
  // Values asked of the user: typed (needed) or already held (stored).
  inputs: z.array(apiInputSchema).default([]),
  // "Review the response": offered, and already on by settings.
  reviewOffered: z.boolean().default(false),
  reviewResult: z.boolean().default(false),
});
export type ApiRequestPayload = z.infer<typeof apiRequestPayloadSchema>;

// One display token (execcmd.Token). `join` glues to the previous token; `wrap` starts a new
// raw-view line before it; `number` is fields only.
const execTokenSchema = /*#__PURE__*/ z.object({
  text: z.string(),
  kind: z.enum([
    'bin',
    'verb',
    'arg',
    'path',
    'flag',
    'value',
    'var',
    'masked',
    'sep',
    'cmd',
    'body',
    'number',
  ]),
  join: z.boolean().default(false),
  wrap: z.boolean().default(false),
});
export type ExecToken = z.infer<typeof execTokenSchema>;
const execToneSchema = /*#__PURE__*/ z.enum(['ok', 'warn', 'error', 'neutral']).default('neutral');
// One field value: its tokens (none for a boolean on), a consequence note and the note's tone.
const execFieldValueSchema = /*#__PURE__*/ z.object({
  parts: z.array(execTokenSchema).default([]),
  note: z.string().default(''),
  tone: execToneSchema,
});
export type ExecFieldValue = z.infer<typeof execFieldValueSchema>;
// `group` is its rank band: the card renders fields in wire order, never sorts.
const execFieldSchema = /*#__PURE__*/ z.object({
  field: z.string(),
  label: z.string(),
  group: z.enum([
    'action',
    'subject',
    'target',
    'input',
    'effect',
    'environment',
    'storage',
    'output',
    'misc',
  ]),
  shape: z.string().default(''),
  values: z.array(execFieldValueSchema),
});
export type ExecField = z.infer<typeof execFieldSchema>;
// execcmd.View: typed fields plus the raw one-line command as tokens.
export const execViewSchema = /*#__PURE__*/ z.object({
  fields: z.array(execFieldSchema).default([]),
  tokens: z.array(execTokenSchema),
  raw: z.string(),
});
export type ExecView = z.infer<typeof execViewSchema>;

// exec.run payload (dbmcp execPayload): `stage` is the command as `view` (null when refused), `raw`
// its one-line text. Outside commands: `stage` null, `raw` verbatim.
export const execPayloadSchema = /*#__PURE__*/ z.object({
  effect: z.enum(['read', 'write', 'destructive']),
  declared: z.string(),
  outside: z.boolean(),
  raw: z.string(),
  view: execViewSchema.nullish().transform((v) => v ?? null),
  notes: z
    .array(
      z.object({
        flag: z.string(),
        text: z.string(),
        tone: execToneSchema,
        // Flag as written in argv, so the card can mark its raw line.
        arg: z.string().optional(),
      }),
    )
    .default([]),
  // Consequences derived from the command's inputs.
  facts: z
    .array(z.object({ flag: z.string(), text: z.string(), tone: execToneSchema }))
    .default([]),
  server: z.string(),
  stage: z
    .object({
      binary: z.string(),
      raw: z.string().default(''),
      view: execViewSchema.nullish().transform((v) => v ?? null),
    })
    .nullish()
    .transform((v) => v ?? null),
  request: apiRequestPayloadSchema.nullish().transform((v) => v ?? null),
  ...filterFields,
  // "Review the result": offered, and already on by settings.
  reviewOffered: z.boolean().default(false),
  reviewResult: z.boolean().default(false),
});
export type ExecPayload = z.infer<typeof execPayloadSchema>;

// Review fields every pre-run kind carries (db.query, db.exemption, api.request); db kinds add a
// mode.
export const reviewOptionPayloadSchema = /*#__PURE__*/ z.object({
  reviewOffered: z.boolean().default(false),
  reviewResult: z.boolean().default(false),
  mode: z.string().default(''),
});

// api.response payload (dbmcp apiResponsePayload): no body, text or raw; those come from the
// pending-response query.
export const apiResponsePayloadSchema = /*#__PURE__*/ z.object({
  method: z.string(),
  url: z.string(),
  host: z.string(),
  environment: z.object({ id: z.string(), name: z.string(), color: z.string() }).nullable(),
  status: z.number(),
  statusText: z.string(),
  isError: z.boolean(),
  bytes: z.number(),
  rawBytes: z.number(),
  class: z.enum(['read', 'write']),
  reason: z.string(),
  masked: z.array(z.string()).default([]),
  request: z
    .object({
      headers: z.array(apiPairSchema.extend({ masked: z.boolean() })),
      body: apiBodySchema.nullable(),
      variables: z.array(z.object({ name: z.string(), value: z.string(), secret: z.boolean() })),
      kept: z
        .array(keptUseSchema)
        .nullish()
        .transform((v) => v ?? []),
    })
    .default({ headers: [], body: null, variables: [], kept: [] }),
});
export type ApiResponsePayload = z.infer<typeof apiResponsePayloadSchema>;

// exec.response payload (dbmcp execResponsePayload): no output text, it comes from the
// pending-response query. curl carries api.response facts, other binaries their command view.
export const execResponsePayloadSchema = /*#__PURE__*/ z.object({
  tool: z.string(),
  effect: z.enum(['read', 'write', 'destructive']),
  server: z.string(),
  view: execViewSchema.nullish().transform((v) => v ?? null),
  ...filterFields,
  isError: z.boolean(),
  bytes: z.number(),
  requested: z.boolean(),
  reason: z.string(),
  exitCode: z.number().nullable(),
  response: apiResponsePayloadSchema.nullable(),
});
export type ExecResponsePayload = z.infer<typeof execResponsePayloadSchema>;

// agentapi.Result as the review shows it: the masked response a transform read.
export const agentApiResultSchema = /*#__PURE__*/ z.object({
  status: z.number(),
  statusText: z.string().default(''),
  headers: z
    .array(apiPairSchema)
    .nullish()
    .transform((v) => v ?? []),
  contentType: z.string().default(''),
  body: z.string().default(''),
  binary: z.boolean().default(false),
  bodyBytes: z.number().default(0),
  truncated: z.boolean().default(false),
  finalUrl: z.string().default(''),
  redirects: z
    .array(z.object({ status: z.number(), url: z.string() }))
    .nullish()
    .transform((v) => v ?? []),
});
export type AgentApiResult = z.infer<typeof agentApiResultSchema>;

// bridge/dbmcp.go's DbMcpPendingResponse: the exact text the AI client receives on send.
export const dbMcpPendingResponseSchema = /*#__PURE__*/ z.object({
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

// A parser for the response preview, not a second renderer; unknown fields are dropped, never
// re-serialised.
const nullableText = /*#__PURE__*/ z.string().nullable();
const runQueryEnvelope = {
  rowCount: z.number(),
  returned: z.number().optional(),
  truncated: z.boolean().optional(),
  hint: z.string().optional(),
  plan: z.unknown().optional(),
  additionalStatementResults: z.number().optional(),
  note: z.string().optional(),
};
export const dbMcpRunQueryResultSchema = /*#__PURE__*/ z.discriminatedUnion('kind', [
  z.object({
    ...runQueryEnvelope,
    kind: z.literal('tabular'),
    columns: z.array(z.object({ name: z.string(), dataType: z.string() })),
    rows: z.array(z.array(nullableText)),
    truncatedCells: z.number().optional(),
  }),
  z.object({
    ...runQueryEnvelope,
    kind: z.literal('document'),
    documents: z.array(z.object({ id: nullableText, body: nullableText })),
  }),
  z.object({
    ...runQueryEnvelope,
    kind: z.literal('keyvalue'),
    redisType: z.string(),
    ttlMs: z.number().optional(),
    memoryBytes: z.number().optional(),
    entries: z.array(z.object({ field: nullableText, value: nullableText })),
  }),
  z.object({
    ...runQueryEnvelope,
    kind: z.literal('stream'),
    messages: z.array(
      z.object({
        key: nullableText,
        timestamp: nullableText,
        headers: nullableText,
        attrs: nullableText,
        body: nullableText,
      }),
    ),
  }),
  z.object({ ...runQueryEnvelope, kind: z.literal('empty') }),
]);
export type DbMcpRunQueryResult = z.infer<typeof dbMcpRunQueryResultSchema>;

export const BROWSE_KINDS: ReadonlySet<string> = /*#__PURE__*/ new Set([
  'postgres',
  'mysql',
  'mariadb',
  'sqlite',
  'clickhouse',
]);

// Kinds the per-connection table allow list applies to (internal/tableref Levels > 0).
export const TABLE_LIST_KINDS: ReadonlySet<string> = /*#__PURE__*/ new Set([
  'postgres',
  'mysql',
  'mariadb',
  'clickhouse',
  'mongodb',
  'sqlite',
]);

export const dbMcpTablesListingSchema = /*#__PURE__*/ z.object({
  tables: /*#__PURE__*/ z.array(/*#__PURE__*/ z.object({ ref: z.string(), kind: z.string() })),
  truncated: z.boolean(),
});
export type DbMcpTablesListing = z.infer<typeof dbMcpTablesListingSchema>;
