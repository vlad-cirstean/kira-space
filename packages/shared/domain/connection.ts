import { z } from 'zod';
import { capsSchema } from '../caps';
import { paletteColorSchema } from './color';

const connectionKindSchema = /*#__PURE__*/ z.enum([
  'postgres',
  'mariadb',
  'mysql',
  'sqlite',
  'clickhouse',
  'mongodb',
  'redis',
  'kafka',
  'sqs',
  's3',
]);
export type ConnectionKind = z.infer<typeof connectionKindSchema>;

export const DEFAULT_PORT: Partial<Record<ConnectionKind, number>> = {
  postgres: 5432,
  mariadb: 3306,
  mysql: 3306,
  // The HTTP interface, not native 9000: the only port @clickhouse/client (HTTP-only) speaks.
  clickhouse: 8123,
  mongodb: 27017,
  redis: 6379,
  kafka: 9092,
};

// 0 (unlimited) or 0.01-1000 commands/sec: a token-bucket rate, not a minimum interval.
const CONNECTION_THROTTLE_RANGE = { min: 0.01, max: 1000 } as const;

// Row threshold bounds for an expensive query, app-wide and per connection; 0 on a connection = app
// default.
export const EXPLAIN_THRESHOLD_ROWS_RANGE = { min: 1_000, max: 1_000_000_000 } as const;

export function explainThresholdOf(rows: number | undefined, appDefault: number): number {
  return rows !== undefined && rows > 0 ? rows : appDefault;
}

// Whole seconds; 0 = off. 300 covers a browser-login tunnel.
const PRECONNECT_DELAY_RANGE = { min: 0, max: 300 } as const;

const connectionColorSchema = paletteColorSchema;

const connectionModeSchema = /*#__PURE__*/ z.enum(['fields', 'uri']);
const mcpPermissionModeSchema = /*#__PURE__*/ z.enum(['deny', 'allow', 'prompt']);
const mcpMaskedModeSchema = /*#__PURE__*/ z.enum(['inherit', 'deny', 'allow', 'prompt']);
const mcpReviewResultsSchema = /*#__PURE__*/ z.enum(['inherit', 'review', 'send']);

const CONNECTION_MCP_STATEMENT_TIMEOUT = { default: 10, max: 3600 } as const;

const connectionFieldsSchema = /*#__PURE__*/ z.object({
  name: z.string().trim().min(1).max(120),
  kind: connectionKindSchema,
  color: connectionColorSchema,
  mode: connectionModeSchema,
  readOnly: z.boolean(),
  host: z.string().trim().nullable(),
  port: z.number().int().min(1).max(65535).nullable(),
  database: z.string().nullable(),
  username: z.string().nullable(),
  password: z.string().nullable(), // input only; never returned
  // Input: null = unchanged (URI mode, masked, never revealed), blank is refused, else replaces.
  uri: z.string().nullable(),
  options: /*#__PURE__*/ z.record(z.string(), z.unknown()),
  preconnect: z.string().trim().min(1).max(2000).nullable().default(null),
  preconnectSidecar: z.boolean().default(false),
  // Seconds between starting the script and the first connect; 0 = off. `.default(0)` is
  // load-bearing for older rows.
  preconnectDelaySec: z.number().int().min(0).max(PRECONNECT_DELAY_RANGE.max).default(0),
  // Runs the connection's own EXPLAIN before every console SELECT, warning (never blocking) on the
  // threshold or a structural issue.
  autoExplain: z.boolean().default(false),
  throttlePerSec: z.number().min(0).max(CONNECTION_THROTTLE_RANGE.max).default(0),
  // Estimated rows read at or above which explain warns and agent queries are refused; 0 = the app
  // default.
  explainThresholdRows: z
    .number()
    .int()
    .min(0)
    .max(EXPLAIN_THRESHOLD_ROWS_RANGE.max)
    .refine((v) => v === 0 || v >= EXPLAIN_THRESHOLD_ROWS_RANGE.min)
    .default(0),
  // A first-class column, not an options_json key: an access grant must not be settable by pasting
  // a URI.
  mcpEnabled: z.boolean().default(false),
  // Separate from autoExplain, which governs this app's own console.
  mcpAutoExplain: z.boolean().default(true),
  // Result review override per mode; inherit follows dbMcp.previewResponses.
  mcpReview: z
    .object({
      read: mcpReviewResultsSchema,
      write: mcpReviewResultsSchema,
      ddl: mcpReviewResultsSchema,
      // Browse_table's review.
      masked: mcpReviewResultsSchema.default('inherit'),
    })
    .default({ read: 'inherit', write: 'inherit', ddl: 'inherit', masked: 'inherit' }),
  // Seconds each agent statement may run, 0 off.
  mcpStatementTimeoutSec: z
    .number()
    .int()
    .min(0)
    .max(CONNECTION_MCP_STATEMENT_TIMEOUT.max)
    .default(CONNECTION_MCP_STATEMENT_TIMEOUT.default),
  // Tables MCP statements may touch (tableref entries). null = all, including later ones; [] =
  // none.
  mcpTables: z.array(z.string()).nullable().default(null),
  maskReviewOn: z.boolean().default(false),
  // Free-text "what this DB is for", passed to an AI client; never interpreted here.
  mcpDescription: z.string().max(1000).default(''),
  mcpReadMode: mcpPermissionModeSchema.default('allow'),
  mcpWriteMode: mcpPermissionModeSchema.default('prompt'),
  mcpDdlMode: mcpPermissionModeSchema.default('deny'),
  // Browse_table permission; inherit follows mcpReadMode.
  mcpMaskedMode: mcpMaskedModeSchema.default('inherit'),
});

// EXPLAIN_SUPPORTED_KINDS minus sqlite, whose EXPLAIN QUERY PLAN has no row estimate.
export const ROW_ESTIMATE_KINDS: ReadonlySet<ConnectionKind> = new Set([
  'postgres',
  'mysql',
  'mariadb',
  'clickhouse',
]);

const connectionSummarySchema = connectionFieldsSchema.omit({ password: true }).extend({
  uri: z.null(), // only the gated reveal returns the URI
  id: z.string(),
  file: z.string(),
  // MCP is off because the file has mask rules on a kind without masking; absent means false.
  mcpHeld: z.boolean().optional(),
  // The upgrade turned the query modes off on this restricted connection; absent means false.
  mcpQueriesHeld: z.boolean().optional(),
  sortOrder: z.number(),
  createdAt: z.string(),
  updatedAt: z.string(),
});
export type ConnectionSummary = z.infer<typeof connectionSummarySchema>;

const connectionStatusSchema = /*#__PURE__*/ z.enum([
  'disconnected',
  'connecting',
  'connected',
  'error',
]);

export const connectionStateSchema = /*#__PURE__*/ z.object({
  connectionId: z.string(),
  status: connectionStatusSchema,
  serverVersion: z.string().nullable(),
  error: z.string().nullable(),
  since: z.number(), // epoch ms
  // Non-null only while connected; the toolbar projection menu reads it to know whether projection
  // applies.
  caps: capsSchema.nullable(),
});
