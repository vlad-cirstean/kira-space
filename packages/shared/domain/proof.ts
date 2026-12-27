import { z } from 'zod';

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

const proofViewStateEntrySchema = /*#__PURE__*/ z.object({
  ordinal: z.number().int(),
  state: proofViewStateSchema,
});
export type ProofViewStateEntry = z.infer<typeof proofViewStateEntrySchema>;
