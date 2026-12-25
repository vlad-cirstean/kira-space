import { z } from 'zod';

// The validation-proof window's domain: mirrors internal/proof's wire types; Go validates first,
// the window parses again.

const proofViewSchema = /*#__PURE__*/ z.enum([
  'table',
  'document',
  'keyvalue',
  'markdown',
  'image',
]);
export type ProofView = z.infer<typeof proofViewSchema>;

const proofLanguageSchema = /*#__PURE__*/ z.enum(['sql', 'json', 'shell', 'text']);

const proofDiffSchema = /*#__PURE__*/ z.enum(['added', 'changed', 'unchanged', 'removed']);
const proofColumnTypeSchema = /*#__PURE__*/ z.enum([
  'number',
  'text',
  'boolean',
  'temporal',
  'json',
  'other',
]);

export const proofTablePayloadSchema = /*#__PURE__*/ z.object({
  columns: z.array(z.object({ name: z.string(), type: proofColumnTypeSchema })),
  rows: z.array(z.array(z.unknown())),
});
export const proofDocumentPayloadSchema = /*#__PURE__*/ z.object({
  documents: z.array(z.object({ id: z.string(), body: z.record(z.string(), z.unknown()) })),
});
export const proofKeyValuePayloadSchema = /*#__PURE__*/ z.object({
  entries: z.array(z.object({ field: z.string(), value: z.unknown() })),
});
// GFM text; ```mermaid fences carry diagrams and basic charts. Go refuses HTML, links, images.
export const proofMarkdownPayloadSchema = /*#__PURE__*/ z.object({ text: z.string() });
export type ProofMarkdownPayload = z.infer<typeof proofMarkdownPayloadSchema>;

const proofImageFormatSchema = /*#__PURE__*/ z.enum(['png', 'jpeg', 'webp', 'svg']);
export const proofImagePayloadSchema = /*#__PURE__*/ z.object({
  format: proofImageFormatSchema,
  width: z.number().int().positive(),
  height: z.number().int().positive(),
  bytes: z.number().int().positive(),
  file: z.string(),
  base64: z.string(),
});
export type ProofImagePayload = z.infer<typeof proofImagePayloadSchema>;

// Mirrors views/shared/slick/selection.ts's Selection.
const proofSelectionSchema = /*#__PURE__*/ z.discriminatedUnion('kind', [
  z.object({ kind: z.literal('cell'), row: z.number().int(), col: z.number().int() }),
  z.object({
    kind: z.literal('range'),
    anchorRow: z.number().int(),
    anchorCol: z.number().int(),
    row: z.number().int(),
    col: z.number().int(),
  }),
  z.object({ kind: z.literal('row'), rows: z.array(z.number().int()) }),
  z.object({ kind: z.literal('column'), cols: z.array(z.number().int()) }),
]);

const proofViewStateSchema = /*#__PURE__*/ z.object({
  queryScrollTop: z.number(),
  resultScrollTop: z.number(),
  resultScrollLeft: z.number(),
  selection: proofSelectionSchema.nullable(),
  selectedRow: z.number().int().nullable(),
  expanded: z.array(z.string()),
  columnWidths: z.record(z.string(), z.number()),
});
export type ProofViewState = z.infer<typeof proofViewStateSchema>;

const proofStepMetaSchema = /*#__PURE__*/ z.object({
  ordinal: z.number().int(),
  id: z.string(),
  description: z.string(),
  language: proofLanguageSchema,
  source: z.string(),
  view: proofViewSchema,
  bytes: z.number().int(),
  diff: proofDiffSchema,
  originOrdinal: z.number().int().nullable(),
});
export type ProofStepMeta = z.infer<typeof proofStepMetaSchema>;

const proofRevisionSchema = /*#__PURE__*/ z.object({
  rev: z.number().int(),
  reason: z.string(),
  createdAt: z.number(),
  steps: z.array(proofStepMetaSchema),
});
const proofDetailSchema = /*#__PURE__*/ z.object({
  id: z.string(),
  // The proof's folder is tasks/<taskId>/proofs/<slug>.
  taskId: z.string(),
  slug: z.string(),
  name: z.string(),
  summary: z.string(),
  closedAt: z.number(),
  current: proofRevisionSchema,
  version: z.string(),
});
export type ProofDetail = z.infer<typeof proofDetailSchema>;

const proofStepDetailSchema = /*#__PURE__*/ proofStepMetaSchema.extend({
  query: z.string(),
  data: z.unknown(),
});
export type ProofStepDetail = z.infer<typeof proofStepDetailSchema>;

const proofViewStateEntrySchema = /*#__PURE__*/ z.object({
  ordinal: z.number().int(),
  state: proofViewStateSchema,
});
export type ProofViewStateEntry = z.infer<typeof proofViewStateEntrySchema>;

const proofOpenResultSchema = /*#__PURE__*/ z.object({
  key: z.string(),
  opened: z.boolean(),
});
const proofWindowTargetSchema = /*#__PURE__*/ z.object({ sessionId: z.string().nullable() });
const proofShotLocationSchema = /*#__PURE__*/ z.object({
  path: z.string(),
  custom: z.boolean(),
  exists: z.boolean(),
});
const proofChooseShotLocationResultSchema = /*#__PURE__*/ z.object({
  canceled: z.boolean(),
  location: proofShotLocationSchema,
});
const proofShotFolderResultSchema = /*#__PURE__*/ z.object({
  id: z.string(),
  path: z.string(),
});
const proofSaveJpegToResultSchema = /*#__PURE__*/ z.object({ path: z.string() });
const proofShotClipboardSchema = /*#__PURE__*/ z.object({ multiImage: z.boolean() });
const proofShotClipResultSchema = /*#__PURE__*/ z.object({ id: z.string() });
const proofCommitShotClipResultSchema = /*#__PURE__*/ z.object({ count: z.number().int() });
export type ProofShotClipboard = z.infer<typeof proofShotClipboardSchema>;
export type ProofShotClipResult = z.infer<typeof proofShotClipResultSchema>;
export type ProofCommitShotClipResult = z.infer<typeof proofCommitShotClipResultSchema>;
export type ProofShotLocation = z.infer<typeof proofShotLocationSchema>;
export type ProofChooseShotLocationResult = z.infer<typeof proofChooseShotLocationResultSchema>;
export type ProofShotFolderResult = z.infer<typeof proofShotFolderResultSchema>;
export type ProofSaveJpegToResult = z.infer<typeof proofSaveJpegToResultSchema>;
export type ProofOpenResult = z.infer<typeof proofOpenResultSchema>;
export type ProofWindowTarget = z.infer<typeof proofWindowTargetSchema>;

// kira:proof:changed payload.
const proofChangedSchema = /*#__PURE__*/ z.object({ sessionId: z.string() });
export type ProofChanged = z.infer<typeof proofChangedSchema>;
