import { z } from 'zod';
import { nodeKindSchema } from './tree';

/** Where the text came from. 'server' is the engine's own definition, byte for byte. */
export const definitionOriginSchema = /*#__PURE__*/ z.enum(['server', 'composed']);
export type DefinitionOrigin = z.infer<typeof definitionOriginSchema>;

/** How the Source pane renders `statements`, and how definitionText() joins them.
 *  'sql' -> one statement per entry, ';'-terminated. 'json' -> one document, no separator. */
export const definitionLanguageSchema = /*#__PURE__*/ z.enum(['sql', 'json']);
export type DefinitionLanguage = z.infer<typeof definitionLanguageSchema>;

export const constraintMetaSchema = /*#__PURE__*/ z.object({
  name: z.string(),
  type: /*#__PURE__*/ z.enum(['primaryKey', 'unique', 'foreignKey', 'check', 'exclusion']),
  /** The engine's own text: pg_get_constraintdef(), or MariaDB's CHECK_CLAUSE / key column list.
   *  Rendered verbatim — never re-composed here. */
  definition: z.string(),
});
export type ConstraintMeta = z.infer<typeof constraintMetaSchema>;

/** Structure a document engine has and SQL-shaped ObjectMeta has no room for: null for SQL engines; for a Mongo collection it is the only new wire data (indexes arrive through describe()). */
export const documentSchemaMetaSchema = /*#__PURE__*/ z.object({
  /** EJSON (relaxed, 2-space) — the `$jsonSchema` sub-document when the validator has one, else
   *  the whole validator document verbatim. Null when no validator is set. */
  validator: z.string().nullable(),
  /** True when `validator` is the $jsonSchema sub-document, i.e. renderable as a field table. */
  isJsonSchema: z.boolean(),
  validationLevel: z.string().nullable(), // 'off' | 'strict' | 'moderate'
  validationAction: z.string().nullable(), // 'error' | 'warn'
});
export type DocumentSchemaMeta = z.infer<typeof documentSchemaMetaSchema>;

/** A named block of name/value facts about an object that is neither SQL text nor ObjectMeta (Kafka partitions and non-default config, consumer group members, SQS attributes),
 *  rendered one section per entry in adapter order by PropertiesSection.vue; [] for postgres/mariadb/mongo. */
export const definitionSectionSchema = /*#__PURE__*/ z.object({
  title: z.string(),
  rows: /*#__PURE__*/ z.array(
    /*#__PURE__*/ z.object({
      name: z.string(),
      value: z.string(),
      /** Muted secondary text on the same row — a partition's replicas/ISR, a config's source. */
      detail: z.string().nullable(),
    }),
  ),
});
export type DefinitionSection = z.infer<typeof definitionSectionSchema>;

export const objectDefinitionSchema = /*#__PURE__*/ z.object({
  /** Encoded NodePath of the object — the L1 cache key's second component and the tab's path. */
  path: z.string(),
  kind: nodeKindSchema,
  /** Display form, unquoted, identical to ObjectMeta.qualifiedName: 'app.order_items'. */
  qualifiedName: z.string(),
  language: definitionLanguageSchema,
  /** Ordered, each without a trailing semicolon. Never empty. */
  statements: /*#__PURE__*/ z.array(z.string()).min(1),
  origin: definitionOriginSchema,
  /** One short sentence per caveat; [] when there is nothing to say. */
  notes: /*#__PURE__*/ z.array(z.string()),
  /** [] where the engine has none — never omitted. */
  constraints: /*#__PURE__*/ z.array(constraintMetaSchema),
  /** Null for every SQL engine. */
  documentSchema: documentSchemaMetaSchema.nullable(),
  /** [] for postgres/mariadb/mongo. `.default([])` so a definition cached
   *  still parses — no cache bump, no migration, no forced refetch. */
  sections: /*#__PURE__*/ z.array(definitionSectionSchema).default([]),
  /** ISO-8601, stamped by the adapter when the text was produced. */
  generatedAt: z.string(),
});
export type ObjectDefinition = z.infer<typeof objectDefinitionSchema>;

/** The one definition of "the Source pane's document", used by the view and the DB specs' round trip: ';'-joined for 'sql', '\n\n' for 'json' (a single document has no statement separator). */
export function definitionText(def: ObjectDefinition): string {
  if (def.language === 'json') return def.statements.join('\n\n');
  return def.statements.map((s) => `${s};`).join('\n\n');
}
