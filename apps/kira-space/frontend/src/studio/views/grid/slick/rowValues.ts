import type { ObjectMeta } from '@shared/domain/tree';
import type { TabularPage } from '@shared/protocol/page';
import type { MenuItem } from '@workbench/state/contextMenu';
import type { RowSnapshot } from '../../shared/clipboardFormats';
import { pageColumnIndexFor } from '../../shared/page/columns';
import { rowsForColumnOps, visibleRowsInSpan } from '../../shared/slick/rowVisibility';
import type { Selection } from '../../shared/slick/selection';
import type { SqlDialect } from '../../shared/sqlIdent';
import { type FkNavContext, foreignKeyNavItems, referencedByItems } from '../menu';
import { cell } from '../page';
import { usePendingChangesStore } from '../pendingChanges';

// Content helpers shared by the three context menus, the clipboard and the FK/PK nav button; no SlickGrid API,
// everything passed as plain parameters.

export interface DisplayCellView {
  text: string;
  isNull: boolean;
  truncated: boolean;
  staged: boolean;
}

/** Merges a staged edit over the real page value for display — never touches the underlying
 *  page/decode cache, which stays the server's own last-read value until commit/discard. */
export function displayCell(
  tabId: string,
  page: TabularPage | null,
  order: readonly string[],
  row: number,
  displayCol: number,
): DisplayCellView {
  const name = order[displayCol];
  const staged = name ? usePendingChangesStore().stagedValue(tabId, row, name) : undefined;
  if (staged !== undefined) {
    return { text: staged ?? '', isNull: staged === null, truncated: false, staged: true };
  }
  if (!page) return { text: '', isNull: true, truncated: false, staged: false };
  const pageCol = pageColumnIndexFor(page, order as string[], displayCol);
  if (pageCol < 0) return { text: '', isNull: true, truncated: false, staged: false };
  const view = cell(tabId, row, pageCol);
  return { ...view, staged: false };
}

/** The row's effective values across the whole display column order — reused by row copy and
 *  Duplicate row. */
export function rowSnapshot(
  tabId: string,
  page: TabularPage | null,
  order: readonly string[],
  row: number,
): RowSnapshot {
  const values: Record<string, string | null> = {};
  const truncatedSet = new Set<string>();
  const binarySet = new Set<string>();
  for (let c = 0; c < order.length; c++) {
    const name = order[c] as string;
    const colIndex = page ? pageColumnIndexFor(page, order as string[], c) : -1;
    if (page && page.columns[colIndex]?.typeClass === 'binary') binarySet.add(name);
    const dc = displayCell(tabId, page, order, row, c);
    values[name] = dc.isNull ? null : dc.text;
    // `.text` is only the 64 KiB prefix for a truncated cell; carried so a format generating runnable output
    // (`rowsToInsert`) can refuse it.
    if (dc.truncated) truncatedSet.add(name);
  }
  return {
    columns: [...order],
    values,
    truncated: truncatedSet.size > 0 ? truncatedSet : undefined,
    binary: binarySet.size > 0 ? binarySet : undefined,
  };
}

// `rowsForColumnOps`/`visibleRowsInSpan` live in `../../shared/slick/rowVisibility.ts` and are re-exported here.
export { rowsForColumnOps, visibleRowsInSpan };

/** Paste's version of the rule: the ri-th clipboard row lands on the ri-th visible page row at or after `startRow`
 *  (`startRow + ri` could hit a filter-hidden row). Past the last real row the walk continues contiguously from
 *  `Math.max(startRow, rowCount)`, the never-filtered insert region. */
export function pasteTargetRows(
  displayRows: readonly number[] | null,
  rowCount: number,
  startRow: number,
  count: number,
): number[] {
  if (count <= 0) return [];
  if (!displayRows) return Array.from({ length: count }, (_, i) => startRow + i);
  const out: number[] = [];
  for (const r of displayRows) {
    if (out.length >= count) break;
    if (r >= startRow) out.push(r);
  }
  let next = Math.max(startRow, rowCount);
  while (out.length < count) out.push(next++);
  return out;
}

/** The one conversion for every "act on the rows the selection covers" site (SlickGridHost's Delete/Duplicate and
 *  context menu, DataToolbar Delete). Hand-rolled switches missed `column`, so Delete did nothing for a column
 *  selection and keyboard and right-click disagreed. `displayRows`/`rowCount` mirror `visibleRowsInSpan` (real page
 *  rows, honouring the search filter); ascending, no duplicates. */
export function rowsForSelection(
  sel: Selection,
  displayRows: readonly number[] | null,
  rowCount: number,
): number[] {
  switch (sel.kind) {
    case 'row':
      return [...sel.rows].sort((a, b) => a - b);
    case 'cell':
      return [sel.row];
    case 'range':
      return visibleRowsInSpan(displayRows, sel.anchorRow, sel.row);
    case 'column':
      // A column selection spans every displayed row (header-zone semantics), as `rowsForColumnOps`.
      return rowsForColumnOps(displayRows, rowCount);
    default:
      return [];
  }
}

/** The loaded page's values only for one column (§8.5's own scope boundary) — the header menu's
 *  "Copy column values". */
export function columnValuesFor(
  tabId: string,
  page: TabularPage | null,
  order: readonly string[],
  displayRows: readonly number[] | null,
  displayCol: number,
): string[] {
  if (!page) return [];
  const out: string[] = [];
  for (const r of rowsForColumnOps(displayRows, page.rowCount)) {
    const dc = displayCell(tabId, page, order, r, displayCol);
    out.push(dc.isNull ? '' : dc.text);
  }
  return out;
}

export interface NavColumns {
  fk: Set<string>;
  pk: Set<string>;
  valueNames: string[];
}

/** The cheap precheck that makes cellNavEntry affordable — the two predicates menu.ts's
 *  own foreignKeyNavItems/referencedByItems already apply, computed once (not per cell/hover). */
export function navColumnsFor(meta: ObjectMeta | null): NavColumns {
  const fk = new Set<string>();
  const pk = new Set<string>();
  const valueNames = new Set<string>();
  if (meta) {
    for (const edge of meta.foreignKeys) {
      for (const name of edge.columns) {
        fk.add(name);
        valueNames.add(name);
      }
    }
    if (meta.primaryKey && meta.referencedBy.length > 0) {
      for (const name of meta.primaryKey) pk.add(name);
      for (const edge of meta.referencedBy) {
        for (const name of edge.columns) valueNames.add(name);
      }
    }
  }
  return { fk, pk, valueNames: [...valueNames] };
}

/** Nav columns the page types as numbers (page `typeClass`): an FK filter writes their values
 *  bare, not as string literals. */
export function numericNavColumns(page: TabularPage | null, navColumns: NavColumns): Set<string> {
  const out = new Set<string>();
  if (!page) return out;
  for (const name of navColumns.valueNames) {
    if (page.columns.find((c) => c.name === name)?.typeClass === 'number') out.add(name);
  }
  return out;
}

/** `rowSnapshot(row)` narrowed to `navColumns.valueNames`, memoised per row via the caller's cache; tables with no FK
 *  or inbound reference never build one. */
export function navValuesFor(
  tabId: string,
  page: TabularPage | null,
  order: readonly string[],
  navColumns: NavColumns,
  row: number,
  cache?: Map<number, Record<string, string | null>>,
): Record<string, string | null> {
  const cached = cache?.get(row);
  if (cached) return cached;
  const out: Record<string, string | null> = {};
  for (const name of navColumns.valueNames) {
    const c = order.indexOf(name);
    if (c < 0) continue;
    const dc = displayCell(tabId, page, order, row, c);
    out[name] = dc.isNull ? null : dc.text;
  }
  cache?.set(row, out);
  return out;
}

export interface CellNavEntry {
  kind: 'fk' | 'pk';
  items: MenuItem[];
}

/** Single source for a cell's nav affordance (button and menu items): 'fk' wins over 'pk'; null before meta loads or
 *  when nothing is navigable. No "being edited" veto: the placement call site owns it. */
export function cellNavEntry(
  tabId: string,
  page: TabularPage | null,
  order: readonly string[],
  meta: ObjectMeta | null,
  connectionId: string | null,
  dialect: SqlDialect | undefined,
  navColumns: NavColumns,
  row: number,
  displayCol: number,
  navCache?: Map<number, Record<string, string | null>>,
): CellNavEntry | null {
  const name = order[displayCol];
  if (!name || !meta || !connectionId) return null;
  if (!navColumns.fk.has(name) && !navColumns.pk.has(name)) return null;
  const fkCtx: FkNavContext = {
    connectionId,
    dialect,
    rowValues: navValuesFor(tabId, page, order, navColumns, row, navCache),
    numericColumns: numericNavColumns(page, navColumns),
  };
  const fkItems = foreignKeyNavItems(name, meta, fkCtx).filter(
    (i) => i.type === 'item' && !i.disabled,
  );
  if (fkItems.length) return { kind: 'fk', items: fkItems };
  const refItems = referencedByItems(name, meta, fkCtx).filter(
    (i) => i.type === 'item' && !i.disabled,
  );
  if (refItems.length) return { kind: 'pk', items: refItems };
  return null;
}
