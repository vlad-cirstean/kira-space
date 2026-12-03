import { z } from 'zod';

export type PageKind = 'tabular' | 'document' | 'keyvalue' | 'stream';
export const pageKindSchema = /*#__PURE__*/ z.enum(['tabular', 'document', 'keyvalue', 'stream']);

export type PaginationStrategy =
  | 'keyset' // ordered by a unique key; LIMIT/OFFSET fallback when there is no key
  | 'offset' // LIMIT/OFFSET only
  | 'cursor' // driver-side cursor (Redis SCAN, Mongo cursor)
  | 'token' // opaque continuation token (S3)
  | 'offsetWindow' // explicit begin/end offsets per partition (Kafka)
  | 'batch'; // receive-a-batch, no addressable position (SQS)
export const paginationStrategySchema = /*#__PURE__*/ z.enum([
  'keyset',
  'offset',
  'cursor',
  'token',
  'offsetWindow',
  'batch',
]);

export interface Caps {
  // ---- shape: what view the UI reaches for, and what a page looks like
  tabular: boolean;
  documents: boolean;
  keyValue: boolean;
  stream: boolean;
  /** This engine's containers hold an unbounded nested key space: the project tree shows containers only and Browse navigates the space.
   *  True for redis and s3. */
  keyBrowser: boolean;
  /** The adapter implements KeyTypes(): a batch of paths answered with each one's value type in one round trip.
   *  True only for redis (s3 objects have no per-item type). */
  keyTypes: boolean;
  defaultPageKind: PageKind; // the "Default view" column

  // ---- language surfaces
  sql: boolean; // gates the query console menu item
  definition: boolean; // gates "Open definition"
  describe: boolean;
  /** The adapter implements SchemaColumns(): every relation in a container with its columns in one round trip. True for the five SQL kinds. */
  schemaColumns: boolean;

  // ---- read pushdown
  projection: boolean; // can fetch a column subset server-side
  serverFilter: boolean; // can push a predicate server-side
  exactCount: boolean; // can produce a true count, not an estimate
  pagination: PaginationStrategy; // replaces a `keysetPagination` boolean

  // ---- graph + writes
  foreignKeys: boolean;
  // A renderer gating one action (Add vs Delete) reads the matching flag; `writable` stays `canInsert || canUpdate || canDelete` for read-only checks.
  canInsert: boolean;
  canUpdate: boolean;
  canDelete: boolean;
  writable: boolean;
  transactions: boolean;

  // ---- lifecycle
  cancel: boolean; // a cancel stops the in-flight op, server-side or by ctx — ADDED (D4, D5)

  /** This engine's items are files, streamable to and from a local path with an OS file dialog (S3 only).
   *  Gates Download outright and Upload together with canInsert. */
  fileTransfer: boolean;

  /** The largest page this engine serves per read when below the picker's ceiling; absent means every size works.
   *  No adapter sets it yet; the page-size picker already filters on it. */
  maxPageSize?: number;
}

// Per-engine values live in the Go adapters' `caps.go`, the source of truth.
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
