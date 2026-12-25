import { z } from 'zod';

const opStatusSchema = /*#__PURE__*/ z.enum(['running', 'ok', 'error', 'cancelled']);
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
