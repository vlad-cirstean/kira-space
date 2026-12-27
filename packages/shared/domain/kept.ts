import { z } from 'zod';

// A kept variable as the approval card and Settings show it; a secret has no preview.
const keptSourceSchema = /*#__PURE__*/ z.object({
  kind: z.string(),
  mcp: z.string(),
  tool: z.string(),
  request: z.string(),
  client: z.string(),
  taskId: z.string().optional(),
  sessionId: z.string().optional(),
});

const keptMetaShape = {
  id: z.string(),
  name: z.string(),
  type: z.string(),
  items: z.number(),
  bytes: z.number(),
  secret: z.boolean(),
  source: keptSourceSchema,
  createdAt: z.string(),
  expiresAt: z.string(),
  preview: z.string(),
  previewTruncated: z.boolean(),
};

const keptEntrySchema = /*#__PURE__*/ z.object({
  ...keptMetaShape,
  scopeLabel: z.string(),
  // scheme://host[:port] a user-supplied value goes to; empty for a script's value.
  origin: z.string().default(''),
});
const keptListSchema = /*#__PURE__*/ z.object({
  entries: z
    .array(keptEntrySchema)
    .nullish()
    .transform((v) => v ?? []),
  retentionMinutes: z.number(),
});
export type KeptList = z.infer<typeof keptListSchema>;

const keptValueSchema = /*#__PURE__*/ z.object({ json: z.string(), type: z.string() });
export type KeptValue = z.infer<typeof keptValueSchema>;

export const keptStagedSchema = /*#__PURE__*/ z.object({
  name: z.string(),
  type: z.string(),
  items: z.number(),
  bytes: z.number(),
  secret: z.boolean(),
  preview: z.string(),
  previewTruncated: z.boolean(),
});
