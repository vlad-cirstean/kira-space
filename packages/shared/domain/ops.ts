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
  // A bulk-bytes file transfer (an S3 download), distinct from 'read' so its op-log row is legible.
  'transfer',
  'http',
  // A gRPC unary or server-streaming call: the connectionless op shape 'http' established.
  'grpc',
  'schemaColumns',
  'keyTypes',
  'preconnect',
  'exec',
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

export const opSourceSchema = /*#__PURE__*/ z.enum(['user', 'mcp']);
export type OpSource = z.infer<typeof opSourceSchema>;

export const opRecordSchema = /*#__PURE__*/ opLogRecordSchema.extend({
  connectionId: z.string().nullable(),
  tabId: z.string().nullable(),
  kind: opKindSchema,
  rows: z.number().nullable(),
  // Optional: older records have no opinion; OperationsPanel.vue treats that as "not truncated".
  commandTruncated: z.boolean().optional(),
  // Nullable and optional; OperationsPanel.vue's re-run treats either as "no recorded path".
  path: z.string().nullable().optional(),
  delayMs: z.number().optional(),
  source: opSourceSchema,
});
export type OpRecord = z.infer<typeof opRecordSchema>;
