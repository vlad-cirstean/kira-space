import { z } from 'zod';
import { paletteColorSchema } from './color';

// Mirrors bridge/coderepos.go's RepoSummary field-for-field.
export const repoSummarySchema = /*#__PURE__*/ z.object({
  id: z.string(),
  name: z.string().min(1).max(120),
  root: z.string(),
  repoId: z.string(),
  sortOrder: z.number(),
  color: paletteColorSchema,
  createdAt: z.string(),
  hidden: z.boolean(),
});
export type RepoSummary = z.infer<typeof repoSummarySchema>;
