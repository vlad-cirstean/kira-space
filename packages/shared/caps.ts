import { z } from 'zod';

const pageKindSchema = /*#__PURE__*/ z.enum(['tabular', 'document', 'keyvalue', 'stream']);
const paginationStrategySchema = /*#__PURE__*/ z.enum([
  'keyset',
  'offset',
  'cursor',
  'token',
  'offsetWindow',
  'batch',
]);

export const capsSchema = /*#__PURE__*/ z.object({
  tabular: z.boolean(),
  documents: z.boolean(),
  keyValue: z.boolean(),
  stream: z.boolean(),
  keyBrowser: z.boolean(),
  keyTypes: z.boolean(),
  defaultPageKind: pageKindSchema,
  sql: z.boolean(),
  definition: z.boolean(),
  describe: z.boolean(),
  schemaColumns: z.boolean(),
  projection: z.boolean(),
  serverFilter: z.boolean(),
  exactCount: z.boolean(),
  pagination: paginationStrategySchema,
  foreignKeys: z.boolean(),
  canInsert: z.boolean(),
  canUpdate: z.boolean(),
  canDelete: z.boolean(),
  writable: z.boolean(),
  transactions: z.boolean(),
  cancel: z.boolean(),
  fileTransfer: z.boolean(),
  maxPageSize: z.number().int().positive().optional(),
});

// Catalog seeds (check-catalog counts quoted keys here as used):
// 'backend.error.internal.body' 'backend.studio.seed.body' 'backend.space.seed.body'
// 'backend.core.seed.body' 'common.error.contract.body' 'common.colour.blue.label'
// 'format.age.now' 'space.settings.seed.label'
