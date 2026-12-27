import { z } from 'zod';

const NODE_KINDS = [
  'connection',
  'database',
  'schema',
  'table',
  'view',
  'matview',
  'function',
  'sequence',
  'column',
  'collection', // P8: mongo's table-equivalent
  'namespace', // intermediate ':' level in a redis key tree
  'key', // P9: leaf redis key, opens a key/value tab
  'topic',
  'partition', // a browse-only leaf under a kafka topic
  'consumerGroup', // a browse-only, informational leaf under a kafka topic
  'queue',
  'bucket', // s3 bucket: root container, like redis's 'database'
  'prefix', // intermediate '/' level in an s3 bucket
  'object', // leaf s3 object, opens a key/value tab
] as const;

const nodeKindSchema = /*#__PURE__*/ z.enum(NODE_KINDS);

const columnMetaSchema = /*#__PURE__*/ z.object({
  name: z.string(),
  position: z.number(),
  dataType: z.string(),
  nullable: z.boolean(),
  defaultExpr: z.string().nullable(),
  isPrimaryKey: z.boolean(),
  comment: z.string().nullable(),
  // A type that holds values inside itself; absent means false.
  nested: z.boolean().optional(),
});

const indexMetaSchema = /*#__PURE__*/ z.object({
  name: z.string(),
  columns: /*#__PURE__*/ z.array(z.string()),
  unique: z.boolean(),
  primary: z.boolean(),
  partial: z.boolean().optional(), // WHERE predicate: uniqueness holds only inside it
  method: z.string().nullable(),
});

const foreignKeyMetaSchema = /*#__PURE__*/ z.object({
  name: z.string(),
  columns: /*#__PURE__*/ z.array(z.string()),
  referencedPath: z.string(), // encoded path of the referenced table (P7)
  referencedColumns: /*#__PURE__*/ z.array(z.string()),
  onDelete: z.string().nullable(),
  onUpdate: z.string().nullable(),
});

const objectMetaSchema = /*#__PURE__*/ z.object({
  path: z.string(),
  kind: nodeKindSchema,
  name: z.string(),
  qualifiedName: z.string(),
  columns: /*#__PURE__*/ z.array(columnMetaSchema),
  primaryKey: /*#__PURE__*/ z.array(z.string()).nullable(),
  foreignKeys: /*#__PURE__*/ z.array(foreignKeyMetaSchema),
  referencedBy: /*#__PURE__*/ z.array(foreignKeyMetaSchema), // D17
  indexes: /*#__PURE__*/ z.array(indexMetaSchema),
  rowEstimate: z.number().nullable(),
  comment: z.string().nullable(),
});
export type ObjectMeta = z.infer<typeof objectMetaSchema>;
