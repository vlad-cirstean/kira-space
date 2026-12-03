// Table, `table.`/`alias.` column and `schema.table.column` completion, built on `statementsWithRefs`
// so completion, hover and diagnostics share one alias resolver.
import type { EditorCompletion, EditorCompletionSource } from '../../editor/completion';
import { identNeedsQuoting, quoteIdent, type SqlDialect } from '../shared/sqlIdent';
import type { SchemaNamespace } from './ddl';
import { sqlKeywordCompletionSource } from './sqlKeywordCompletion';
import { unquoteIdent } from './sqlNodes';
import { statementsWithRefs } from './sqlRefs';

// Qualifier before the cursor: `<name-or-"quoted">.<partial>`, a plain regex over `doc.slice(0, offset)` as completion.ts.
const QUALIFIED_RE =
  /("(?:[^"]|"")*"|`(?:[^`]|``)*`|\[(?:[^\]]|\]\])*\]|[A-Za-z_][\w$]*)\.([\w$]*)$/;
// Fires only right after FROM/JOIN/UPDATE/INTO/TABLE, so column lists and WHERE get no table-name noise.
export const RELATION_POSITION_RE = /\b(from|join|update|into|table)\s+$/i;
const BARE_WORD_RE = /[\w$]*$/;

function toOption(dialect: SqlDialect, entry: EditorCompletion): EditorCompletion {
  if (entry.insert !== undefined) return entry;
  return identNeedsQuoting(dialect, entry.label)
    ? { ...entry, insert: quoteIdent(dialect, entry.label) }
    : entry;
}

function columnsAt(
  namespace: SchemaNamespace,
  name: string,
): readonly EditorCompletion[] | undefined {
  const entry = namespace[name];
  return Array.isArray(entry) ? entry : undefined;
}

function schemaAt(namespace: SchemaNamespace, name: string): SchemaNamespace | undefined {
  const entry = namespace[name];
  return entry !== undefined && !Array.isArray(entry) ? (entry as SchemaNamespace) : undefined;
}

// Position 1: `<qualifier>.` resolved by `statementsWithRefs` to a table or alias (not a CTE name: a false positive is worse than a miss).
function aliasColumns(
  dialect: SqlDialect,
  namespace: SchemaNamespace,
  doc: string,
  offset: number,
  qualifier: string,
): readonly EditorCompletion[] | undefined {
  const statement = statementsWithRefs(dialect, doc).find(
    (s) => s.statement.from <= offset && offset <= s.statement.to,
  );
  if (!statement) return undefined;
  const ref = statement.refs.find(
    (r) => (r.alias ?? r.name).toLowerCase() === qualifier.toLowerCase(),
  );
  if (!ref || statement.cteNames.has(ref.name.toLowerCase())) return undefined;
  if (ref.schema) {
    const schemaNs = schemaAt(namespace, ref.schema);
    const nested = schemaNs && columnsAt(schemaNs, ref.name);
    if (nested) return nested;
  }
  return columnsAt(namespace, ref.name);
}

/** Merged schema+keyword source; positions in order: `<qualifier>.`, `<schema>.`, bare word.
 * MonacoHost.vue returns the first non-null source, so no merging there; no `defaultSchema` parameter because qualified tables flatten to bare keys. */
export function sqlSchemaCompletionSource(
  dialect: SqlDialect,
  namespace: SchemaNamespace,
  relations: readonly string[] = [],
): EditorCompletionSource {
  const keywordSource = sqlKeywordCompletionSource(dialect);
  return (ctx) => {
    const before = ctx.doc.slice(0, ctx.offset);
    const qualifiedMatch = QUALIFIED_RE.exec(before);
    if (qualifiedMatch) {
      const qualifierRaw = qualifiedMatch[1] as string;
      const partial = qualifiedMatch[2] as string;
      const qualifier = unquoteIdent(qualifierRaw);
      const from = ctx.offset - partial.length;

      const aliasCols = aliasColumns(dialect, namespace, ctx.doc, ctx.offset, qualifier);
      if (aliasCols) return { from, options: aliasCols.map((c) => toOption(dialect, c)) };

      // Position 2: `<schema>.` offers that schema's tables; the default-schema level is reachable as bare names.
      const schemaNs = schemaAt(namespace, qualifier);
      if (schemaNs) {
        const options: EditorCompletion[] = Object.keys(schemaNs).map((name) =>
          toOption(dialect, { label: name, type: 'class' }),
        );
        return { from, options };
      }
      return null;
    }

    // Position 4: bare word; every top-level namespace key plus the dialect's keyword/type vocabulary.
    const wordMatch = BARE_WORD_RE.exec(before);
    const word = wordMatch ? wordMatch[0] : '';
    const from = ctx.offset - word.length;
    if (from === ctx.offset && !ctx.explicit) return null;

    const tableOptions: EditorCompletion[] = Object.keys(namespace).map((name) =>
      toOption(dialect, { label: name, type: 'class' }),
    );
    // Tree-cache relations outside the namespace (other containers of a root-opened console) merge here because the first non-null source wins.
    if (relations.length > 0 && RELATION_POSITION_RE.test(before.slice(0, from))) {
      const known = new Set(Object.keys(namespace).map((n) => n.toLowerCase()));
      for (const name of relations) {
        if (known.has(name.toLowerCase())) continue;
        known.add(name.toLowerCase());
        tableOptions.push(toOption(dialect, { label: name, type: 'class' }));
      }
    }
    const keywordResult = keywordSource(ctx);
    const keywordOptions = keywordResult?.options ?? [];
    return { from, options: [...tableOptions, ...keywordOptions] };
  };
}
