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

// Content helpers shared by the three context menus, the clipboard and the FK/PK nav button. No
// SlickGrid API appears in this file; each function takes the page/column order/tabId as plain
// parameters.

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
    // F2/P21 round 1: `.text` is only the 64 KiB prefix the engine sent for a truncated cell —
    // carried here so a format that generates something meant to be *run* (rowsToInsert) can
    // refuse to treat it as the real value.
    if (dc.truncated) truncatedSet.add(name);
  }
  return {
    columns: [...order],
    values,
    truncated: truncatedSet.size > 0 ? truncatedSet : undefined,
    binary: binarySet.size > 0 ? binarySet : undefined,
  };
}

// P107 T2-17: rowsForColumnOps/visibleRowsInSpan moved to ../../shared/slick/rowVisibility.ts —
// they carry no grid-specific dependency, unlike the rest of this file — re-exported here so
// every existing `from './slick/rowValues'` site (SlickGridHost.vue) is unchanged.
export { rowsForColumnOps, visibleRowsInSpan };

/** Paste's version of the same rule: a paste starting at `startRow` writes `count` clipboard rows
 *  in order, but `startRow + ri` can land on a row the active filter hides. The ri-th clipboard row
 *  instead lands on the ri-th visible page row at or after `startRow`. `displayRows` holds only
 *  real loaded rows, so past the last of them the walk continues contiguously from
 *  `Math.max(startRow, rowCount)`, the pending-insert region, which is never filtered (as
 *  `isRowVisible`). */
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

/** The single conversion every "act on whatever rows the selection covers" call site goes
 *  through: SlickGridHost.vue's onKeydown (Delete/Duplicate) and onGridContextMenu, and
 *  DataToolbar.vue's Delete button. Each had hand-rolled its own row/cell/range switch and none
 *  handled `column`, so Delete did nothing for a column or whole-table selection and the keyboard
 *  and right-click paths could disagree. One switch covers every `Selection` kind.
 *  `displayRows`/`rowCount` mirror `visibleRowsInSpan`'s contract (real page rows only, honouring
 *  an active search filter); ascending order, no duplicates. */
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
      // A column selection spans every currently-displayed row (the header-select-zone
      // semantics — clicking a header selects the whole column, not a row range within it), so
      // "the rows this selection covers" is every visible row, same as rowsForColumnOps' own
      // column-scoped-op rule already applies to Copy for this exact kind.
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

/** rowSnapshot(row) narrowed to navColumns.valueNames, memoised per row for one render/hover via
 *  the optional cache the caller passes — a table with no FK and no inbound reference (the common
 *  case) never builds one at all, since valueNames is then empty. */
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

/** The single source of truth for a cell's nav affordance: the button and the cell menu's FK/PK
 *  items both read it. 'fk' wins over 'pk' when a cell is both; null before meta loads or when
 *  nothing is navigable. It does not veto on "cell is being edited" (a SlickGrid-editor concept,
 *  absent here by design); the placement call site owns that veto. */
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
