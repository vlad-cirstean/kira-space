import type { TabularPage } from '@shared/protocol/page';
import { pageColumnIndexFor } from '../../shared/page/columns';
import type { RowHandle } from '../../shared/slick/dataSource';
import { type CellView, cell } from '../page';
import { usePendingChangesStore } from '../pendingChanges';

// Generic core is in views/shared/slick/dataSource.ts (console may not import grid); this file
// keeps what reads `pendingChanges.ts`.
export type { GridDataSourceState, RowHandle } from '../../shared/slick/dataSource';
export {
  createGridDataSource,
  displayPositionOf,
  isRowVisible,
  rowAtDisplayPosition,
} from '../../shared/slick/dataSource';

/**
 * Builds the `dataItemColumnValueExtractor`: every cell is `page.ts`'s `cell()` layered with
 * `stagedValue()`; `fieldToPageCol` resolves once per column-order rebuild.
 */
export function createDisplayValueExtractor(
  tabId: string,
  page: TabularPage,
  columnOrder: string[],
  // Resolved by SlickGridHost.vue from the tab's rules and this page's columns; `undefined` when
  // mask preview is off.
  maskTransform?: (view: CellView, field: string) => CellView,
): (item: RowHandle, field: string) => CellView {
  const fieldToPageCol = new Map<string, number>();
  for (let i = 0; i < columnOrder.length; i++) {
    fieldToPageCol.set(columnOrder[i], pageColumnIndexFor(page, columnOrder, i));
  }
  // Call `rawPendingFor` inside the closure: rows re-render without rebuilding the extractor and
  // `pendingState[tabId]` is created lazily, so a build-time snapshot captures `undefined`.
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
    // Applied last; never mutates `view` (memoised by `store.cachedView`).
    return maskTransform ? maskTransform(view, field) : view;
  };
}

/**
 * Dirty/deleted-rail classes for `GridDataSourceState.rowClasses`, exclusive. Pending-insert rows
 * are checked first: they have no page row. `pending-delete` is independent of the rail-only
 * `kira-row-deleted`.
 */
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
