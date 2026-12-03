import type { ItemMetadata } from 'slickgrid';

// `CustomDataView` seam over the frozen-page pipeline: never a materialised row array, nothing
// Vue-reactive. Generic core: display-position to page-row translation and the bridge.

/**
 * The rendered row's "item" for SlickGrid. `row` is the page-row index; `pos` the display position.
 * Frozen.
 */
export interface RowHandle {
  readonly row: number;
  readonly pos: number;
  /** '' */
  readonly insertId?: string;
}

/**
 * `displayRows` (ascending page-row indices) when a filter hides rows, else `null`.
 */
export interface DisplayRowIndex {
  readonly displayRows: readonly number[] | null;
  readonly pageRowCount: number;
}

function displayRowCount(idx: DisplayRowIndex): number {
  return idx.displayRows ? idx.displayRows.length : idx.pageRowCount;
}

/** '' */
export function dataLength(idx: DisplayRowIndex, insertCount: number): number {
  return displayRowCount(idx) + insertCount;
}

/**
 * Row-identity arithmetic without a `RowHandle` allocation; `rowHandleAt` is defined by it so paths
 * cannot drift.
 */
function pageRowAt(idx: DisplayRowIndex, pos: number): number {
  const count = displayRowCount(idx);
  if (pos >= count) return idx.pageRowCount + (pos - count);
  return idx.displayRows ? (idx.displayRows[pos] ?? pos) : pos;
}

/**
 * Display position to page row, as `getItem` does. Identity while `idx.displayRows === null`.
 */
export function rowAtDisplayPosition(idx: DisplayRowIndex, pos: number): number {
  return pageRowAt(idx, pos);
}

/**
 * Page row to display position by binary search; a miss lands on the nearest visible row.
 */
export function displayPositionOf(idx: DisplayRowIndex, row: number): number {
  const count = displayRowCount(idx);
  if (row >= idx.pageRowCount) return count + (row - idx.pageRowCount);
  const dr = idx.displayRows;
  if (!dr) return row;
  let lo = 0;
  let hi = dr.length;
  while (lo < hi) {
    const mid = (lo + hi) >>> 1;
    if ((dr[mid] as number) < row) lo = mid + 1;
    else hi = mid;
  }
  return Math.min(lo, Math.max(0, dr.length - 1));
}

/**
 * Exact-match visibility: `displayPositionOf` falls back to the nearest row, wrong for a highlight
 * that must not jump.
 */
export function isRowVisible(idx: DisplayRowIndex, row: number): boolean {
  if (row >= idx.pageRowCount) return true;
  const dr = idx.displayRows;
  if (!dr) return true;
  let lo = 0;
  let hi = dr.length;
  while (lo < hi) {
    const mid = (lo + hi) >>> 1;
    if ((dr[mid] as number) < row) lo = mid + 1;
    else hi = mid;
  }
  return dr[lo] === row;
}

/**
 * Structural stand-in for a pending insert (only `.id` is read), keeping this module independent of
 * pending-changes state.
 */
export interface InsertHandle {
  id: string;
}

export function rowHandleAt(
  idx: DisplayRowIndex,
  inserts: readonly InsertHandle[],
  pos: number,
): RowHandle {
  const count = displayRowCount(idx);
  const row = pageRowAt(idx, pos);
  if (pos >= count) {
    const insert = inserts[pos - count];
    return Object.freeze({ row, pos, insertId: insert?.id });
  }
  return Object.freeze({ row, pos });
}

/**
 * A plain object reassigned via `setState`, never reactive. `extractValue` lives here as SlickGrid
 * captures it once.
 */
export interface GridDataSourceState {
  index: DisplayRowIndex;
  inserts: readonly InsertHandle[];
  /** '' */
  rowClasses?: (row: number) => string | undefined;
  /**
   * Pending-insert rows get `{ editor: null, focusable: false }` so the editor never opens over the
   * insert `<input>`.
   */
  rowColumns?: (handle: RowHandle) => ItemMetadata['columns'] | undefined;
  extractValue: (item: RowHandle, field: string) => unknown;
}

export interface KiraGridDataSource {
  getLength(): number;
  getItem(pos: number): RowHandle;
  getItemMetadata(pos: number): { cssClasses?: string; columns?: ItemMetadata['columns'] } | null;
  /**
   * `extractValue` keyed by `RowHandle`; reads live `state`, so it stays correct across `setState`.
   */
  extractValue(item: RowHandle, field: string): unknown;
  /**
   * Fallback for a `getCellValue` caller (e.g. `autosizeColumns`).
   */
  getCellValue(index: number, field: string): unknown;
}

/** '' */
export function createGridDataSource(
  initialState: GridDataSourceState,
): KiraGridDataSource & { setState(next: GridDataSourceState): void } {
  let state = initialState;
  return {
    setState(next) {
      state = next;
    },
    getLength() {
      return dataLength(state.index, state.inserts.length);
    },
    getItem(pos) {
      return rowHandleAt(state.index, state.inserts, pos);
    },
    getItemMetadata(pos) {
      // ''
      const cssClasses = state.rowClasses
        ? state.rowClasses(pageRowAt(state.index, pos))
        : undefined;
      // ''
      if (state.rowColumns) {
        const columns = state.rowColumns(rowHandleAt(state.index, state.inserts, pos));
        if (columns) return cssClasses ? { cssClasses, columns } : { columns };
      }
      return cssClasses ? { cssClasses } : null;
    },
    extractValue(item, field) {
      return state.extractValue(item, field);
    },
    getCellValue(pos, field) {
      return state.extractValue(rowHandleAt(state.index, state.inserts, pos), field);
    },
  };
}
