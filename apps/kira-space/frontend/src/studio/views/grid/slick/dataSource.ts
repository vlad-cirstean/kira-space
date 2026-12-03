import type { TabularPage } from '@shared/protocol/page';
import { pageColumnIndexFor } from '../../shared/page/columns';
import type { RowHandle } from '../../shared/slick/dataSource';
import { type CellView, cell } from '../page';
import { usePendingChangesStore } from '../pendingChanges';

// The generic display-position/`CustomDataView` core is in `views/shared/slick/dataSource.ts` (console may not import
// grid). This file keeps what reads `pendingChanges.ts`: `createDisplayValueExtractor`, `pendingRowClasses`.
export type { GridDataSourceState, RowHandle } from '../../shared/slick/dataSource';
export {
  createGridDataSource,
  displayPositionOf,
  isRowVisible,
  rowAtDisplayPosition,
} from '../../shared/slick/dataSource';

/** Builds the `dataItemColumnValueExtractor`: every cell goes through `page.ts`'s `cell()` (memoised decode and
 *  `CellView`) layered with `stagedValue()`. `fieldToPageCol` is resolved once per column-order rebuild (O(1) reads). */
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
  // Call `rawPendingFor` inside the closure: SlickGridHost re-renders touched rows without rebuilding the extractor,
  // and `pendingState[tabId]` is created lazily, so a build-time snapshot would capture `undefined` forever. `toRaw`
  // removes 3 of 4 proxy traps per cell.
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

/** Dirty/deleted-rail source for `GridDataSourceState.rowClasses`: page row index in, the two exclusive rail classes
 *  out (`.gutter-cell.dirty`/`.deleted`). */
// Pending-insert rows are checked first: they have no page row (`row` is a pseudo-number past `pageRowCount`), so
// never collide with real cases.
// `pending-delete` (strike-through/opacity) is added beside `kira-row-deleted` (rail-only); independent.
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
