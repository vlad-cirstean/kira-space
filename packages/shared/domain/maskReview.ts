import { z } from 'zod';

// bridge/maskreview.go's MaskRulesService.ReviewColumns.
const maskReviewListingSchema = /*#__PURE__*/ z.object({
  applicable: z.boolean(),
  columns: /*#__PURE__*/ z.array(
    /*#__PURE__*/ z.object({
      ref: z.string(),
      table: z.string(),
      column: z.string(),
      dataType: z.string(),
      relationKind: z.string(),
    }),
  ),
  incomplete: z.string().optional(),
  checkedAt: z.number(),
});
export type MaskReviewListing = z.infer<typeof maskReviewListingSchema>;
