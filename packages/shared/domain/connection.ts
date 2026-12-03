import { t } from '@theme/i18n';
import { z } from 'zod';
import { capsSchema } from '../caps';
import { PALETTE_COLOR_CHOICES, type PaletteColor, paletteColorSchema } from './color';

export const connectionKindSchema = /*#__PURE__*/ z.enum([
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

// The connection dialog's default port per kind; kinds with no conventional port are absent.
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

// Getters, not values: the text resolves through the catalog when read, never at module load.
export const MIN_SERVER_VERSION: Partial<Record<ConnectionKind, string>> = {
  get postgres() {
    return t('shared.connection.minVersion.postgres.hint');
  },
  get mariadb() {
    return t('shared.connection.minVersion.mariadb.hint');
  },
  get mysql() {
    return t('shared.connection.minVersion.mysql.hint');
  },
  get clickhouse() {
    return t('shared.connection.minVersion.clickhouse.hint');
  },
  get mongodb() {
    return t('shared.connection.minVersion.mongodb.hint');
  },
  get redis() {
    return t('shared.connection.minVersion.redis.hint');
  },
  get kafka() {
    return t('shared.connection.minVersion.kafka.hint');
  },
  get sqlite() {
    return t('shared.connection.minVersion.sqlite.hint');
  },
};

// 0 (unlimited) or 0.01-1000 commands/sec: a token-bucket rate, not a minimum interval,
// so "keep it under N/s" takes the same number.
export const CONNECTION_THROTTLE_RANGE = { min: 0.01, max: 1000 } as const;

// Row threshold bounds for an expensive query, app-wide and per connection; 0 on a connection = app default.
export const EXPLAIN_THRESHOLD_ROWS_RANGE = { min: 1_000, max: 1_000_000_000 } as const;

/** The threshold in force: the connection's own when set, else the app default. */
export function explainThresholdOf(rows: number | undefined, appDefault: number): number {
  return rows !== undefined && rows > 0 ? rows : appDefault;
}

// Whole seconds; 0 = off. 300 covers a browser-login tunnel; longer means run it by hand.
export const PRECONNECT_DELAY_RANGE = { min: 0, max: 300 } as const;

// Aliases of domain/color.ts: connection and environment colours share one palette.
export const connectionColorSchema = paletteColorSchema;
export type ConnectionColor = PaletteColor;

/** The offered subset (picker order); `connectionColorSchema` stays whole so retired names keep parsing. */
export const CONNECTION_COLOR_CHOICES = PALETTE_COLOR_CHOICES;

export const connectionModeSchema = /*#__PURE__*/ z.enum(['fields', 'uri']);
export type ConnectionMode = z.infer<typeof connectionModeSchema>;

export const mcpPermissionModeSchema = /*#__PURE__*/ z.enum(['deny', 'allow', 'prompt']);
export type McpPermissionMode = z.infer<typeof mcpPermissionModeSchema>;

export const mcpMaskedModeSchema = /*#__PURE__*/ z.enum(['inherit', 'deny', 'allow', 'prompt']);
export type McpMaskedMode = z.infer<typeof mcpMaskedModeSchema>;

export const mcpReviewResultsSchema = /*#__PURE__*/ z.enum(['inherit', 'review', 'send']);
export type McpReviewResults = z.infer<typeof mcpReviewResultsSchema>;

export const CONNECTION_MCP_STATEMENT_TIMEOUT = { default: 10, max: 3600 } as const;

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
  // Input: null = unchanged (URI mode, masked and never revealed), blank is refused, else replaces.
  uri: z.string().nullable(),
  options: /*#__PURE__*/ z.record(z.string(), z.unknown()),
  // Optional shell command run before connect (e.g. a port-forward).
  preconnect: z.string().trim().min(1).max(2000).nullable().default(null),
  preconnectSidecar: z.boolean().default(false),
  // Seconds between starting the script and the first connect; 0 = off.
  // `.default(0)` is load-bearing for an older stored row.
  preconnectDelaySec: z.number().int().min(0).max(PRECONNECT_DELAY_RANGE.max).default(0),
  // Runs the connection's own EXPLAIN before every SELECT a console run issues on it, warning
  // (never blocking) when the threshold or a structural issue fires.
  autoExplain: z.boolean().default(false),
  // `.default(0)`: an older stored row has no such key.
  throttlePerSec: z.number().min(0).max(CONNECTION_THROTTLE_RANGE.max).default(0),
  // Estimated rows read at or above which this connection's explain warns and agent queries are
  // refused; 0 = the app default (advanced.expensiveQueryRows).
  explainThresholdRows: z
    .number()
    .int()
    .min(0)
    .max(EXPLAIN_THRESHOLD_ROWS_RANGE.max)
    .refine((v) => v === 0 || v >= EXPLAIN_THRESHOLD_ROWS_RANGE.min)
    .default(0),
  // A first-class column, not an options_json key: an access grant must not be settable by pasting a URI.
  mcpEnabled: z.boolean().default(false),
  // Separate from autoExplain, which governs this app's own console; one switch cannot mean both.
  mcpAutoExplain: z.boolean().default(true),
  // Result review override per mode; inherit follows dbMcp.previewResponses. `.default` serves older payloads.
  mcpReview: z
    .object({
      read: mcpReviewResultsSchema,
      write: mcpReviewResultsSchema,
      ddl: mcpReviewResultsSchema,
      // Browse_table's review.
      masked: mcpReviewResultsSchema.default('inherit'),
    })
    .default({ read: 'inherit', write: 'inherit', ddl: 'inherit', masked: 'inherit' }),
  // Seconds each agent statement may run, 0 off. Default is load-bearing for older rows.
  mcpStatementTimeoutSec: z
    .number()
    .int()
    .min(0)
    .max(CONNECTION_MCP_STATEMENT_TIMEOUT.max)
    .default(CONNECTION_MCP_STATEMENT_TIMEOUT.default),
  // Tables MCP statements may touch (tableref entries). null = all, including later ones; [] = none.
  mcpTables: z.array(z.string()).nullable().default(null),
  // Column review for masking is on; the reviewed list lives in the connection file.
  maskReviewOn: z.boolean().default(false),
  // Free-text "what this DB is for", passed to an AI client as connection metadata; never interpreted here.
  mcpDescription: z.string().max(1000).default(''),
  // `.default`: an older stored row has no such key.
  mcpReadMode: mcpPermissionModeSchema.default('allow'),
  mcpWriteMode: mcpPermissionModeSchema.default('prompt'),
  mcpDdlMode: mcpPermissionModeSchema.default('deny'),
  // Browse_table permission; inherit follows mcpReadMode.
  mcpMaskedMode: mcpMaskedModeSchema.default('inherit'),
});

export const AWS_STYLE_KINDS: ReadonlySet<ConnectionKind> = new Set(['sqs', 's3']);

// Kinds whose "connection" is a local file path: `database` holds the absolute path; host, port,
// username and password are unused.
export const FILE_KINDS: ReadonlySet<ConnectionKind> = new Set(['sqlite']);

// Kinds with an EXPLAIN this app can parse; mirrors internal/queryplan/statements.go Supported.
export const EXPLAIN_SUPPORTED_KINDS: ReadonlySet<ConnectionKind> = new Set([
  'postgres',
  'mysql',
  'mariadb',
  'sqlite',
  'clickhouse',
]);

// EXPLAIN_SUPPORTED_KINDS minus sqlite, whose EXPLAIN QUERY PLAN has no row estimate.
export const ROW_ESTIMATE_KINDS: ReadonlySet<ConnectionKind> = new Set([
  'postgres',
  'mysql',
  'mariadb',
  'clickhouse',
]);

export const connectionInputSchema = connectionFieldsSchema.superRefine((input, ctx) => {
  if (input.mode === 'fields') {
    if (FILE_KINDS.has(input.kind)) {
      const path = input.database?.trim() ?? '';
      if (!path) {
        ctx.addIssue({
          code: 'custom',
          path: ['database'],
          message: t('shared.connection.validation.databaseRequired.error'),
        });
      } else if (!path.startsWith('/')) {
        ctx.addIssue({
          code: 'custom',
          path: ['database'],
          message: t('shared.connection.validation.databaseAbsolute.error'),
        });
      }
    } else {
      if (!AWS_STYLE_KINDS.has(input.kind) && !input.host) {
        ctx.addIssue({
          code: 'custom',
          path: ['host'],
          message: t('shared.connection.validation.hostRequired.error'),
        });
      }
      if (!AWS_STYLE_KINDS.has(input.kind) && !input.port) {
        ctx.addIssue({
          code: 'custom',
          path: ['port'],
          message: t('shared.connection.validation.portRequired.error'),
        });
      }
    }
  } else {
    if (input.uri !== null && input.uri.trim() === '') {
      ctx.addIssue({
        code: 'custom',
        path: ['uri'],
        message: t('shared.connection.validation.uriRequired.error'),
      });
    }
  }
});

// Query keys whose value is a secret fields mode cannot store; mirrors the Go side's
// secretOptionKeys (connections/uri.go). Lowercase — compare case-insensitively.
export const SECRET_OPTION_KEYS: ReadonlySet<string> = /*#__PURE__*/ new Set([
  'password',
  'sslpassword',
  'tlscertificatekeyfilepassword',
  'proxypassword',
]);

export type ConnectionInput = z.infer<typeof connectionInputSchema>;

// What the renderer gets: no `password`, enforced by the type.
export const connectionSummarySchema = connectionFieldsSchema.omit({ password: true }).extend({
  uri: z.null(), // the stored URI is ciphertext, only the gated reveal returns it
  id: z.string(),
  /** The connection's config file name in the connections folder. */
  file: z.string(),
  sortOrder: z.number(),
  createdAt: z.string(),
  updatedAt: z.string(),
});
export type ConnectionSummary = z.infer<typeof connectionSummarySchema>;

export const connectionStatusSchema = /*#__PURE__*/ z.enum([
  'disconnected',
  'connecting',
  'connected',
  'error',
]);
export type ConnectionStatus = z.infer<typeof connectionStatusSchema>;

export const connectionStateSchema = /*#__PURE__*/ z.object({
  connectionId: z.string(),
  status: connectionStatusSchema,
  serverVersion: z.string().nullable(),
  error: z.string().nullable(),
  since: z.number(), // epoch ms
  // Non-null only while connected; the toolbar projection menu reads it to know whether projection applies.
  caps: capsSchema.nullable(),
});
export type ConnectionState = z.infer<typeof connectionStateSchema>;
