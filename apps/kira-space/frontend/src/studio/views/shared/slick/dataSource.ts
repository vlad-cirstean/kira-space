import type { ItemMetadata } from 'slickgrid';

// `CustomDataView` seam over the frozen-page/decode-cache/staged-edit pipeline; never a materialised row array, nothing Vue-reactive
// (docs/ARCHITECTURE.md Invariants). Generic core without pending-changes state: display-position to page-row translation
// and the bridge. `views/grid/slick/dataSource.ts` re-exports it; `ConsoleSlickGrid.vue` imports it directly.

/** The rendered row's "item" for SlickGrid formatters/extractors. `row` is the page-row index every other subsystem uses;
 * `pos` is the display position (pixel placement), equal to `row` unless a filter hides rows. Frozen. */
export interface RowHandle {
  readonly row: number;
  readonly pos: number;
  /** A pending insert's id when this position is past the loaded page. */
  readonly insertId?: string;
}

/** The display-position space: `displayRows` (ascending page-row indices) when a filter hides rows, `null` when unfiltered. */
export interface DisplayRowIndex {
  readonly displayRows: readonly number[] | null;
  readonly pageRowCount: number;
}

function displayRowCount(idx: DisplayRowIndex): number {
  return idx.displayRows ? idx.displayRows.length : idx.pageRowCount;
}

/** Total display length: real (possibly filtered) rows plus any pending inserts past the end. */
export function dataLength(idx: DisplayRowIndex, insertCount: number): number {
  return displayRowCount(idx) + insertCount;
}

/** Row-identity arithmetic without allocating a `RowHandle`. `rowHandleAt` is defined in terms of it so the paths cannot drift;
 * `getItemMetadata` uses it directly so a rendered row pays for one frozen handle, not two. */
function pageRowAt(idx: DisplayRowIndex, pos: number): number {
  const count = displayRowCount(idx);
  if (pos >= count) return idx.pageRowCount + (pos - count);
  return idx.displayRows ? (idx.displayRows[pos] ?? pos) : pos;
}

/** Display position to page row; `selection.ts` needs the same arithmetic as `getItem` (a `SlickRange`'s rows are display positions).
 * Identity while `idx.displayRows === null`. */
export function rowAtDisplayPosition(idx: DisplayRowIndex, pos: number): number {
  return pageRowAt(idx, pos);
}

/** Page row to display position. `displayRows` is ascending, so a hit is a binary search; a miss (row just filtered out
 * under a live selection) lands on the nearest visible row. */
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

/** Exact-match visibility: `displayPositionOf` falls back to the nearest row, wrong for a highlight/selection that must not
 * jump to a neighbour. Pending inserts (`row >= idx.pageRowCount`) are never filtered. */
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

/** Structural stand-in for a pending insert; only `.id` is read (Vue `:key`/discard identity).
 * Local so this shared module does not depend on a data tab's pending-changes state. */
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

/** Read on every `getItem`/`getLength`/`getItemMetadata`/`extractValue` call. A plain object the host reassigns via `setState`, never reactive:
 * the extractor and formatter run during SlickGrid's render. `extractValue` lives here because SlickGrid captures its extractor option once. */
export interface GridDataSourceState {
  index: DisplayRowIndex;
  inserts: readonly InsertHandle[];
  /** Per-page-row CSS classes (dirty/deleted/inserted gutter rails); `undefined` renders no metadata for that row. */
  rowClasses?: (row: number) => string | undefined;
  /** Per-row metadata: `{ editor: null, focusable: false }` for pending-insert rows so the editor never opens over the insert `<input>`
   * and navigation skips it. Keyed on `insertId`; assigned only while an insert is pending. */
  rowColumns?: (handle: RowHandle) => ItemMetadata['columns'] | undefined;
  extractValue: (item: RowHandle, field: string) => unknown;
}

export interface KiraGridDataSource {
  getLength(): number;
  getItem(pos: number): RowHandle;
  getItemMetadata(pos: number): { cssClasses?: string; columns?: ItemMetadata['columns'] } | null;
  /** `extractValue` keyed by `RowHandle`, for SlickGrid's `dataItemColumnValueExtractor` option. Set once at construction;
   * stays correct across `setState` because it reads live `state`, not a captured closure. */
  extractValue(item: RowHandle, field: string): unknown;
  /** Fallback, not a render-path seam: a `getCellValue` caller (e.g. `autosizeColumns`) gets the extractor's answer
   * instead of `getDataItem(i)[field]`, `undefined` on a `RowHandle`. */
  getCellValue(index: number, field: string): unknown;
}

/** A stable `CustomDataView` over frozen pages. Never materialises a row; only its `state`
 *  changes across a render. */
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
      // Row number alone, not a second frozen RowHandle (see `pageRowAt`).
      const cssClasses = state.rowClasses
        ? state.rowClasses(pageRowAt(state.index, pos))
        : undefined;
      // Gated on the callback being assigned, so the common no-insert case is one `undefined` check, not a RowHandle build.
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
