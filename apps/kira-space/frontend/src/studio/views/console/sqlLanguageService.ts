import type { RelationColumns } from '@shared/domain/tree';
import type { EditorCompletion, EditorCompletionSource } from '../../editor/completion';
import { identNeedsQuoting, quoteIdent, type SqlDialect } from '../shared/sqlIdent';
import { type DdlSchema, namespaceFromCached, toSqlNamespace } from './ddl';
import { sqlKeywordCompletionSource } from './sqlKeywordCompletion';
import { RELATION_POSITION_RE, sqlSchemaCompletionSource } from './sqlSchemaCompletion';

// A "language service", not a language server. An LSP buys process isolation and editor
// independence (one server for many editors, heavy analysis off the UI thread). This app has one
// editor, one renderer and an analysis whose whole state is one parsed object; the Node runtime an
// LSP child process needs is gone and the shipped build opens no local TCP port
// (docs/ARCHITECTURE.md Process model). So: three providers over one DdlSchema, composed through
// `MonacoHost.vue`'s existing `completionSources`, `lintSource` and `hoverSource` props, in-process.

// A relation name needing quotes (case-sensitive, reserved word) gets `insert` set to its quoted
// form, the identNeedsQuoting/quoteIdent rule namespaceFromCached (ddl.ts) and
// views/grid/filterCompletion.ts follow; `label` stays bare so matching still works.
function relationCompletionSource(
  relations: readonly string[],
  dialect: SqlDialect,
): EditorCompletionSource {
  return ({ doc, offset }) => {
    if (relations.length === 0) return null;
    const word = /[\w."]*$/.exec(doc.slice(0, offset));
    const from = word ? offset - word[0].length : offset;
    const before = doc.slice(0, from);
    if (!RELATION_POSITION_RE.test(before)) return null;
    return {
      from,
      options: relations.map((label): EditorCompletion => {
        const completion: EditorCompletion = { label, type: 'class' };
        return identNeedsQuoting(dialect, label)
          ? { ...completion, insert: quoteIdent(dialect, label) }
          : completion;
      }),
    };
  };
}

/** Layered. A DDL document (`schema`) with any tables wins wholesale, with `relations` merged into
 *  its table names at a relation position. With no document, `cached` (state/schemaColumns.ts
 *  cachedRelationsFor) fills the same schema-aware completion (table names, `table.` columns, alias
 *  resolution), also paired with `relations`: a root-opened console's cached container and its
 *  tree-loaded relation names (completion.ts root branch) may differ, so a name the tree has but
 *  the cache lacks is kept. Only when both are empty does `relations` (consoleRelationNames,
 *  completion.ts's tree-cache read) carry the load alone, with an explicit keyword source
 *  (`override` replaces language-data sources wholesale). All three empty is `undefined`,
 *  deliberately: the language layer does no introspection, and diagnostics/hover read the same
 *  effective schema, so completion never disagrees with them. */
export function sqlCompletionSources(
  dialect: SqlDialect,
  schema: DdlSchema,
  relations: readonly string[] = [],
  cached: readonly RelationColumns[] = [],
): readonly EditorCompletionSource[] | undefined {
  if (schema.tables.length > 0) {
    return [
      sqlSchemaCompletionSource(dialect, toSqlNamespace(schema), relations),
      sqlKeywordCompletionSource(dialect),
    ];
  }
  if (cached.length > 0) {
    return [
      // Relations from a container OTHER than the cached one (a root-opened console) merge in.
      sqlSchemaCompletionSource(dialect, namespaceFromCached(cached, dialect), relations),
      sqlKeywordCompletionSource(dialect),
    ];
  }
  if (relations.length > 0) {
    return [relationCompletionSource(relations, dialect), sqlKeywordCompletionSource(dialect)];
  }
  return undefined;
}
