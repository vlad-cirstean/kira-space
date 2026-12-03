import type { TabularPage } from '@shared/protocol/page';
import { pageColumnIndexFor } from '../../shared/page/columns';
import type { RowHandle } from '../../shared/slick/dataSource';
import { type CellView, cell } from '../page';
import { usePendingChangesStore } from '../pendingChanges';

// The generic display-position/`CustomDataView` core lives in `views/shared/slick/dataSource.ts`
// (`views/console/*` may not import `views/grid/*`). This file keeps what reads `pendingChanges.ts`:
// `createDisplayValueExtractor` and `pendingRowClasses`.
export type { GridDataSourceState, RowHandle } from '../../shared/slick/dataSource';
export {
  createGridDataSource,
  displayPositionOf,
  isRowVisible,
  rowAtDisplayPosition,
} from '../../shared/slick/dataSource';

/**
 * Builds the `dataItemColumnValueExtractor` closure. Routes every cell access through the existing
 * decode/cache/staged-edit pipeline: `page.ts`'s `cell()` (memoises the decoded string and the
 * `CellView`) layered with `pendingChanges.ts`'s `stagedValue()`. `fieldToPageCol` is resolved once
 * per column-order rebuild, so repeat lookups are allocation-free and an O(1) map read.
 */
export function createDisplayValueExtractor(
  tabId: string,
  page: TabularPage,
  columnOrder: string[],
  // Mask preview transform, resolved by SlickGridHost.vue's dataSourceState from the tab's rules
  // and this page's columns; `undefined` when mask preview is off.
  maskTransform?: (view: CellView, field: string) => CellView,
): (item: RowHandle, field: string) => CellView {
  const fieldToPageCol = new Map<string, number>();
  for (let i = 0; i < columnOrder.length; i++) {
    fieldToPageCol.set(columnOrder[i], pageColumnIndexFor(page, columnOrder, i));
  }
  // `rawPendingFor` is called inside the returned closure, not snapshotted at build time:
  // SlickGridHost.vue's watch on `pendingFor(tabId)?.edits`/`.deletes` re-renders touched rows on
  // every stage action but never rebuilds this extractor, and `pendingState[tabId]` is created
  // lazily (pendingChanges.ts `ensure()`), so a build-time snapshot would capture `undefined`
  // forever. `toRaw` still removes 3 of the 4 proxy traps per cell (Map wrapper, `.get()` result,
  // `.changes` field); only the top-level `pendingState[tabId]` read stays live.
  return (item, field) => {
    const pending = usePendingChangesStore().rawPendingFor(tabId);
    if (item.insertId !== undefined) {
      const value = pending?.inserts.find((i) => i.id === item.insertId)?.values[field];
      return { text: value ?? '', isNull: value === null || value === undefined, truncated: false };
    }
    const staged = usePendingChangesStore().rawStagedValue(tabId, item.row, field);
    if (staged !== undefined) {
      return { text: staged ?? '', isNull: staged === null, truncated: false };
    }
    const pageCol = fieldToPageCol.get(field) ?? -1;
    if (pageCol < 0) return { text: '', isNull: true, truncated: false };
    const view = cell(tabId, item.row, pageCol);
    // Applied last over the pipeline's output; never mutates `view` (`cell()`'s result is memoised
    // by page.ts `store.cachedView`, see maskPreview.ts).
    return maskTransform ? maskTransform(view, field) : view;
  };
}

/** Dirty/deleted-rail source for `GridDataSourceState.rowClasses`: a page row index in, the two
 *  mutually-exclusive rail classes out (`.gutter-cell.dirty`/`.gutter-cell.deleted`, ported to
 *  `slickTheme.css`). */
// Checked first: a pending-insert row has no page row (`row` is `pageRowAt`'s pseudo-row-number
// past `pageRowCount`), so it never collides with the real, deleted or dirty cases.
// `pending-delete` is the strike-through/opacity class, added alongside `kira-row-deleted`
// (rail-only, `slickTheme.css`'s `.kira-gutter::before`); the two are independent.
export function pendingRowClasses(
  tabId: string,
  row: number,
  pageRowCount: number,
): string | undefined {
  if (row >= pageRowCount) return 'kira-row-inserted';
  const change = usePendingChangesStore().rawRowChange(tabId, row);
  if (change === 'delete') return 'kira-row-deleted pending-delete';
  return change === 'edit' ? 'kira-row-dirty' : undefined;
}
