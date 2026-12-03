import { z } from 'zod';
import { nodeKindSchema } from './tree';

export const definitionOriginSchema = /*#__PURE__*/ z.enum(['server', 'composed']);
export type DefinitionOrigin = z.infer<typeof definitionOriginSchema>;

/** How the Source pane renders `statements` and how definitionText() joins them. */
export const definitionLanguageSchema = /*#__PURE__*/ z.enum(['sql', 'json']);
export type DefinitionLanguage = z.infer<typeof definitionLanguageSchema>;

export const constraintMetaSchema = /*#__PURE__*/ z.object({
  name: z.string(),
  type: /*#__PURE__*/ z.enum(['primaryKey', 'unique', 'foreignKey', 'check', 'exclusion']),
  /** The engine's own text, rendered verbatim. */
  definition: z.string(),
});
export type ConstraintMeta = z.infer<typeof constraintMetaSchema>;

/** Structure a document engine has that SQL-shaped ObjectMeta lacks; null for SQL engines. */
export const documentSchemaMetaSchema = /*#__PURE__*/ z.object({
  /**
   * EJSON of the `$jsonSchema` sub-document when present, else the whole validator; null when none.
   */
  validator: z.string().nullable(),
  isJsonSchema: z.boolean(),
  validationLevel: z.string().nullable(),
  validationAction: z.string().nullable(), // 'error' | 'warn'
});
export type DocumentSchemaMeta = z.infer<typeof documentSchemaMetaSchema>;

/**
 * A named block of facts about an object that is neither SQL text nor ObjectMeta (Kafka partitions,
 * SQS attributes).
 */
export const definitionSectionSchema = /*#__PURE__*/ z.object({
  title: z.string(),
  rows: /*#__PURE__*/ z.array(
    /*#__PURE__*/ z.object({
      name: z.string(),
      value: z.string(),
      detail: z.string().nullable(),
    }),
  ),
});
export type DefinitionSection = z.infer<typeof definitionSectionSchema>;

export const objectDefinitionSchema = /*#__PURE__*/ z.object({
  path: z.string(),
  kind: nodeKindSchema,
  /** Display form, unquoted, identical to ObjectMeta.qualifiedName: 'app.order_items'. */
  qualifiedName: z.string(),
  language: definitionLanguageSchema,
  statements: /*#__PURE__*/ z.array(z.string()).min(1),
  origin: definitionOriginSchema,
  notes: /*#__PURE__*/ z.array(z.string()),
  constraints: /*#__PURE__*/ z.array(constraintMetaSchema),
  /** Null for every SQL engine. */
  documentSchema: documentSchemaMetaSchema.nullable(),
  /** [] for postgres/mariadb/mongo; `.default([])` so a cached definition still parses. */
  sections: /*#__PURE__*/ z.array(definitionSectionSchema).default([]),
  generatedAt: z.string(),
});
export type ObjectDefinition = z.infer<typeof objectDefinitionSchema>;

/** The Source pane's document: ';'-joined for 'sql', '\n\n' for 'json'. */
export function definitionText(def: ObjectDefinition): string {
  if (def.language === 'json') return def.statements.join('\n\n');
  return def.statements.map((s) => `${s};`).join('\n\n');
}
