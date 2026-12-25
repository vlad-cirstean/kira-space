import { z } from 'zod';

const textValueSchema = z.string().nullable();
const rowValuesSchema = /*#__PURE__*/ z.record(z.string(), textValueSchema);

// The wire form's `ops` array is exactly this shape; the request wires carry `path` separately,
// encoded.
const mutationRowOpSchema = /*#__PURE__*/ z.discriminatedUnion('kind', [
  /*#__PURE__*/ z.object({
    kind: z.literal('update'),
    key: rowValuesSchema,
    changes: rowValuesSchema,
    // Loaded values of guarded columns: a relational adapter fails the op with E_CONFLICT when the
    // row changed.
    expect: rowValuesSchema.optional(),
  }),
  /*#__PURE__*/ z.object({ kind: z.literal('insert'), values: rowValuesSchema }),
  /*#__PURE__*/ z.object({
    kind: z.literal('delete'),
    key: rowValuesSchema,
    expect: rowValuesSchema.optional(),
  }),
]);
export type MutationRowOp = z.infer<typeof mutationRowOpSchema>;
