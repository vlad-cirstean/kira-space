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

export const nodeKindSchema = /*#__PURE__*/ z.enum(NODE_KINDS);
export type NodeKind = z.infer<typeof nodeKindSchema>;

// `safeParse` cost 1 443 ns/call here; a Set lookup answers the same far cheaper.
const NODE_KIND_SET: ReadonlySet<string> = new Set(NODE_KINDS);

function isNodeKind(value: string): value is NodeKind {
  return NODE_KIND_SET.has(value);
}

export interface PathSegment {
  kind: NodeKind;
  name: string;
}

export interface NodePath {
  connectionId: string;
  segments: PathSegment[];
}

// 'schema:public/table:order%2Fitems' — the connection id is not part of the string.
export function encodePath(segments: PathSegment[]): string {
  return segments.map((s) => `${s.kind}:${encodeURIComponent(s.name)}`).join('/');
}

export function decodePath(connectionId: string, encoded: string): NodePath {
  if (encoded === '') return { connectionId, segments: [] };
  const segments = encoded.split('/').map((raw) => {
    const sep = raw.indexOf(':');
    if (sep < 0) throw new Error(`malformed path segment: ${raw}`);
    const kind = raw.slice(0, sep);
    const name = raw.slice(sep + 1);
    if (!isNodeKind(kind)) throw new Error(`unknown node kind in path segment: ${kind}`);
    return { kind, name: decodeURIComponent(name) };
  });
  return { connectionId, segments };
}

export function pathParent(encoded: string): string | null {
  const idx = encoded.lastIndexOf('/');
  if (idx < 0) return encoded === '' ? null : '';
  return encoded.slice(0, idx);
}

export function pathTail(encoded: string): PathSegment | null {
  if (encoded === '') return null;
  const idx = encoded.lastIndexOf('/');
  const raw = idx < 0 ? encoded : encoded.slice(idx + 1);
  const sep = raw.indexOf(':');
  if (sep < 0) return null;
  const kind = raw.slice(0, sep);
  if (!isNodeKind(kind)) return null;
  return { kind, name: decodeURIComponent(raw.slice(sep + 1)) };
}

const treeNodeSchema = /*#__PURE__*/ z.object({
  kind: nodeKindSchema,
  name: z.string(),
  path: z.string(), // encoded, relative to the connection
  hasChildren: z.boolean(),
  detail: z.string().optional(),
  badges: /*#__PURE__*/ z.array(z.string()).optional(), // e.g. ['PK'], ['UNIQUE']
});
export type TreeNode = z.infer<typeof treeNodeSchema>;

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
export type ColumnMeta = z.infer<typeof columnMetaSchema>;

const indexMetaSchema = /*#__PURE__*/ z.object({
  name: z.string(),
  columns: /*#__PURE__*/ z.array(z.string()),
  unique: z.boolean(),
  primary: z.boolean(),
  partial: z.boolean().optional(), // WHERE predicate: uniqueness holds only inside it
  method: z.string().nullable(),
});
export type IndexMeta = z.infer<typeof indexMetaSchema>;

const foreignKeyMetaSchema = /*#__PURE__*/ z.object({
  name: z.string(),
  columns: /*#__PURE__*/ z.array(z.string()),
  referencedPath: z.string(), // encoded path of the referenced table (P7)
  referencedColumns: /*#__PURE__*/ z.array(z.string()),
  onDelete: z.string().nullable(),
  onUpdate: z.string().nullable(),
});
export type ForeignKeyMeta = z.infer<typeof foreignKeyMetaSchema>;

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

// SchemaColumns' element: one relation's columns, reusing columnMetaSchema so completion never
// disagrees with Describe.
const relationColumnsSchema = /*#__PURE__*/ z.object({
  name: z.string(),
  kind: nodeKindSchema,
  columns: /*#__PURE__*/ z.array(columnMetaSchema),
});
export type RelationColumns = z.infer<typeof relationColumnsSchema>;
