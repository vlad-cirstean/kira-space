import { t } from '@theme/i18n';
import type { ConsoleDiagnostic } from '../../editor/diagnostics';
import type { SqlDialect } from '../shared/sqlIdent';
import { type DdlSchema, type DdlTable, findTable } from './ddl';
import { childrenOf, type LNode, unquotedName } from './sqlNodes';
import { deepCompositeIdentifiers, statementsWithRefs, type TableRef } from './sqlRefs';

// Two warnings, bounded by what DDL can prove (a false positive is worse than a miss).
// Ambiguous unqualified columns are not implemented: they need a real binder (USING, natural joins, lateral scopes).

// A CTE named after a DDL table resolves to the CTE (null, no diagnostic), not the shadowed table.
function resolveAliasMap(
  refs: readonly TableRef[],
  cteNames: ReadonlySet<string>,
  schema: DdlSchema,
): Map<string, DdlTable | null> {
  const map = new Map<string, DdlTable | null>();
  for (const ref of refs) {
    const table = cteNames.has(ref.name.toLowerCase())
      ? null
      : (findTable(schema, ref.schema, ref.name) ?? null);
    if (ref.alias) map.set(ref.alias.toLowerCase(), table);
    map.set(ref.name.toLowerCase(), table);
  }
  return map;
}

/** Rule 1: a FROM/JOIN identifier that is not a known table, alias target, CTE or table-valued function call (`readOneRef` emits no ref for one). */
function unknownRelationDiagnostics(
  refs: readonly TableRef[],
  cteNames: ReadonlySet<string>,
  schema: DdlSchema,
): ConsoleDiagnostic[] {
  const out: ConsoleDiagnostic[] = [];
  for (const ref of refs) {
    if (cteNames.has(ref.name.toLowerCase())) continue;
    if (findTable(schema, ref.schema, ref.name)) continue;
    const qualified = ref.schema ? `${ref.schema}.${ref.name}` : ref.name;
    out.push({
      from: ref.nodeFrom,
      to: ref.nodeFrom + qualified.length,
      severity: 'warning',
      message: t('studio.console.diagnostics.unknownTable.error', { table: qualified }),
    });
  }
  return out;
}

/** `alias.column`/`table.column` where the alias or table is known and the column is not; bare names need a real binder. */
function unknownColumnDiagnostics(
  aliasMap: ReadonlyMap<string, DdlTable | null>,
  statementNode: LNode,
  consumedFroms: ReadonlySet<number>,
  source: string,
  cteNames: ReadonlySet<string>,
  schema: DdlSchema,
): ConsoleDiagnostic[] {
  const out: ConsoleDiagnostic[] = [];
  for (const node of deepCompositeIdentifiers(statementNode)) {
    if (consumedFroms.has(node.from)) continue;
    const segs = childrenOf(node).filter((n) => n.name !== '.');
    if (segs.length < 2) continue;
    const columnNode = segs[segs.length - 1];
    const qualifierNode = segs[segs.length - 2];
    if (!columnNode || !qualifierNode) continue;
    const qualifierText = unquotedName(qualifierNode, source);
    const columnText = unquotedName(columnNode, source);

    let table = aliasMap.get(qualifierText.toLowerCase());
    // Same CTE-shadow guard as resolveAliasMap, for qualifiers the alias map lacks.
    if (table === undefined && !cteNames.has(qualifierText.toLowerCase())) {
      table = findTable(schema, undefined, qualifierText) ?? undefined;
    }
    if (!table) continue; // the qualifier itself doesn't resolve — rule 1's job, or not resolvable at all.

    if (table.columns.some((c) => c.name.toLowerCase() === columnText.toLowerCase())) continue;
    out.push({
      from: columnNode.from,
      to: columnNode.to,
      severity: 'warning',
      message: t('studio.console.diagnostics.unknownColumn.error', {
        table: table.name,
        column: columnText,
      }),
    });
  }
  return out;
}

/** DDL-driven diagnostics over `text`; empty when `schema` has no tables. `root` is a pre-parsed tree (the one caller, lint.ts, omits it). */
export function ddlDiagnostics(
  dialect: SqlDialect,
  text: string,
  schema: DdlSchema,
  root?: LNode,
): ConsoleDiagnostic[] {
  if (schema.tables.length === 0) return [];
  const out: ConsoleDiagnostic[] = [];
  for (const { statement, refs, cteNames } of statementsWithRefs(dialect, text, root)) {
    out.push(...unknownRelationDiagnostics(refs, cteNames, schema));
    const aliasMap = resolveAliasMap(refs, cteNames, schema);
    const consumedFroms = new Set(refs.map((r) => r.nodeFrom));
    out.push(
      ...unknownColumnDiagnostics(aliasMap, statement, consumedFroms, text, cteNames, schema),
    );
  }
  return out;
}
