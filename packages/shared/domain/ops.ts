import { z } from 'zod';

export const opKindSchema = /*#__PURE__*/ z.enum([
  'connect',
  'disconnect',
  'children',
  'describe',
  'definition',
  'test',
  'read',
  'count',
  'mutate',
  'execute',
  // A bulk-bytes file transfer (an S3 download) — distinct from 'read' so a multi-hundred-MB
  // transfer's op-log row is legible as a file transfer, not a mysteriously slow read.
  'transfer',
  'http',
  // A gRPC unary or server-streaming call (internal/grpcclient) — the same connectionless
  // op shape 'http' already established, joining the same op log rather than a second scheduler.
  'grpc',
  'schemaColumns',
  'keyTypes',
  // The pre-connect script's startup wait, shown so its progress and timer are visible.
  'preconnect',
  // An exec run (kubectl, curl or an unclassified command).
  'exec',
  // The table allow list's catalog probe, a throttled catalog query before an MCP statement runs.
  'tables',
]);
export type OpKind = z.infer<typeof opKindSchema>;

export const opStatusSchema = /*#__PURE__*/ z.enum(['running', 'ok', 'error', 'cancelled']);
export type OpStatus = z.infer<typeof opStatusSchema>;

export const opLogRecordSchema = /*#__PURE__*/ z.object({
  id: z.string(),
  startedAt: z.string(),
  durationMs: z.number().nullable(),
  kind: z.string(),
  status: opStatusSchema,
  command: z.string().nullable(),
  error: z.string().nullable(),
});
export type OpLogRecord = z.infer<typeof opLogRecordSchema>;

// Who started the op — the user through the UI, or an MCP client's tool call.
export const opSourceSchema = /*#__PURE__*/ z.enum(['user', 'mcp']);
export type OpSource = z.infer<typeof opSourceSchema>;

export const opRecordSchema = /*#__PURE__*/ opLogRecordSchema.extend({
  connectionId: z.string().nullable(),
  tabId: z.string().nullable(),
  kind: opKindSchema,
  rows: z.number().nullable(),
  // Optional: a record built before this field existed (or a hand-written test fixture) has no
  // opinion, which OperationsPanel.vue treats as "not truncated" via plain falsy access.
  commandTruncated: z.boolean().optional(),
  // Nullable (Go's *string always marshals the key) and optional (a hand-written test fixture
  // predating this field has no opinion) — OperationsPanel.vue's re-run treats either as "no
  // recorded path".
  path: z.string().nullable().optional(),
  // P307 Part 2: a preconnect op's configured wait in ms (live only, absent otherwise).
  delayMs: z.number().optional(),
  source: opSourceSchema,
});
export type OpRecord = z.infer<typeof opRecordSchema>;
