import type { RelationColumns } from '@shared/domain/tree';
import type { EditorCompletion, EditorCompletionSource } from '../../editor/completion';
import { identNeedsQuoting, quoteIdent, type SqlDialect } from '../shared/sqlIdent';
import { type DdlSchema, namespaceFromCached, toSqlNamespace } from './ddl';
import { sqlKeywordCompletionSource } from './sqlKeywordCompletion';
import { RELATION_POSITION_RE, sqlSchemaCompletionSource } from './sqlSchemaCompletion';

// A language service, not a language server: LSP isolation is unneeded (one editor, one renderer; the shipped build opens no local TCP port, docs/ARCHITECTURE.md Process model).
// Three in-process providers over one DdlSchema via MonacoHost.vue's `completionSources`, `lintSource`, `hoverSource`.

// A relation name needing quotes gets `insert` set to its quoted form (identNeedsQuoting/quoteIdent); `label` stays bare for matching.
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

/** Layered: a DDL `schema` with tables wins, with `relations` merged at relation positions; else `cached`, also with `relations`.
 * With both empty, `relations` carries alone with a keyword source (`override` replaces language-data sources); all three empty is `undefined`.
 * Diagnostics and hover read the same effective schema, so completion never disagrees. */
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
      // Relations from a container other than the cached one (a root-opened console) merge in.
      sqlSchemaCompletionSource(dialect, namespaceFromCached(cached, dialect), relations),
      sqlKeywordCompletionSource(dialect),
    ];
  }
  if (relations.length > 0) {
    return [relationCompletionSource(relations, dialect), sqlKeywordCompletionSource(dialect)];
  }
  return undefined;
}
