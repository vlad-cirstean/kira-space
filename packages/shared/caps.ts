import { z } from 'zod';

export type PageKind = 'tabular' | 'document' | 'keyvalue' | 'stream';
export const pageKindSchema = /*#__PURE__*/ z.enum(['tabular', 'document', 'keyvalue', 'stream']);

export type PaginationStrategy =
  | 'keyset'
  | 'offset' // LIMIT/OFFSET only
  | 'cursor'
  | 'token' // opaque continuation token (S3)
  | 'offsetWindow'
  | 'batch';
export const paginationStrategySchema = /*#__PURE__*/ z.enum([
  'keyset',
  'offset',
  'cursor',
  'token',
  'offsetWindow',
  'batch',
]);

export interface Caps {
  tabular: boolean;
  documents: boolean;
  keyValue: boolean;
  stream: boolean;
  /**
   * This engine's containers hold an unbounded nested key space: the tree shows containers only.
   * True for redis and s3.
   */
  keyBrowser: boolean;
  /**
   * The adapter implements KeyTypes(): one round trip answers many paths' value types. True only
   * for redis.
   */
  keyTypes: boolean;
  defaultPageKind: PageKind; // the "Default view" column

  // ---- language surfaces
  sql: boolean;
  definition: boolean; // gates "Open definition"
  describe: boolean;
  /** The adapter implements SchemaColumns(): every relation with its columns in one round trip. */
  schemaColumns: boolean;

  // ---- read pushdown
  projection: boolean;
  serverFilter: boolean;
  exactCount: boolean;
  pagination: PaginationStrategy; // replaces a `keysetPagination` boolean

  // ---- graph + writes
  foreignKeys: boolean;
  // Gating one action reads the matching flag; `writable` stays `canInsert || canUpdate ||
  // canDelete`.
  canInsert: boolean;
  canUpdate: boolean;
  canDelete: boolean;
  writable: boolean;
  transactions: boolean;

  // ---- lifecycle
  cancel: boolean;

  /**
   * Files streamable to and from a local path (S3 only); gates Download, and Upload with canInsert.
   */
  fileTransfer: boolean;

  /**
   * Largest page served per read when below the picker's ceiling; absent means every size works.
   */
  maxPageSize?: number;
}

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
