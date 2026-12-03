import type { Column, SlickEventHandler, SlickHybridSelectionModel, SlickRange } from 'slickgrid';
import { type Ref, watch } from 'vue';
import { GUTTER_WIDTH } from '../page/columns';
import type { EdgeHash } from './cssLayers';
import type { Selection } from './selection';

// Shared by ConsoleSlickGrid.vue and SlickGridHost.vue; biome.json's views/<kind>/* boundary is why
// they live here.

/**
 * Gutter column both hosts build first. `Column<any>`: `field` is a recursive type no db column
 * name satisfies.
 */
export function gutterColumn(
  field: string,
  // biome-ignore lint/suspicious/noExplicitAny: see doc comment above.
  formatter: Column<any>['formatter'],
  cellTestid: string,
  headerCellAttrs?: Record<string, string>,
  // biome-ignore lint/suspicious/noExplicitAny: see doc comment above.
): Column<any> {
  return {
    id: field,
    field,
    name: '',
    width: GUTTER_WIDTH,
    minWidth: GUTTER_WIDTH,
    maxWidth: GUTTER_WIDTH,
    resizable: false,
    sortable: false,
    focusable: true,
    selectable: true,
    cssClass: 'kira-gutter',
    headerCssClass: 'kira-gutter-header',
    // Never culled horizontally: the sticky per-row gutter must stay mounted when scrolled right.
    alwaysRenderColumn: true,
    formatter,
    cellAttrs: { 'data-testid': cellTestid },
    ...(headerCellAttrs ? { headerCellAttrs } : {}),
  };
}

/**
 * Drag fill preview; `fieldAtDisplayCol` returning `undefined` (reordered or hidden column) skips
 * that cell.
 */
export function computeCellFillHash(
  sel: Selection | null,
  renderedBounds: { start: number; end: number },
  pageRowAt: (pos: number) => number,
  fieldAtDisplayCol: (displayCol: number) => string | undefined,
): EdgeHash {
  const hash: EdgeHash = {};
  if (!sel) return hash;
  const { start, end } = renderedBounds;
  if (end < start) return hash;
  if (sel.kind !== 'cell' && sel.kind !== 'range') return hash;
  const anchorRow = sel.kind === 'range' ? sel.anchorRow : sel.row;
  const anchorCol = sel.kind === 'range' ? sel.anchorCol : sel.col;
  const r0 = Math.min(anchorRow, sel.row);
  const r1 = Math.max(anchorRow, sel.row);
  const c0 = Math.min(anchorCol, sel.col);
  const c1 = Math.max(anchorCol, sel.col);
  for (let pos = start; pos <= end; pos++) {
    const pageRow = pageRowAt(pos);
    if (pageRow < r0 || pageRow > r1) continue;
    const row: Record<string, string> = {};
    for (let c = c0; c <= c1; c++) {
      const f = fieldAtDisplayCol(c);
      if (f) row[f] = 'kira-cell-selected';
    }
    hash[pos] = row;
  }
  return hash;
}

/**
 * Visible page-row band arithmetic shared by both hosts' `onGridRendered`; `null` where a host's
 * guard returned early.
 */
export function renderedPageRowBand(
  grid: { lastRenderedRowBounds: { start: number; end: number } },
  ds: { getLength: () => number; getItem: (pos: number) => { row: number } },
): { start: number; end: number; lo: number; hi: number } | null {
  const { start, end } = grid.lastRenderedRowBounds;
  const length = ds.getLength();
  if (length <= 0 || end < start) return null;
  const first = ds.getItem(Math.max(0, Math.min(start, length - 1)));
  const last = ds.getItem(Math.max(0, Math.min(end, length - 1)));
  return { start, end, lo: Math.min(first.row, last.row), hi: Math.max(first.row, last.row) };
}

/** `getCellRangeSelector()` is `undefined` under row-only selection: nothing to subscribe. */
export function subscribeRangeSelecting(
  eventHandler: SlickEventHandler,
  selectionModel: SlickHybridSelectionModel,
  handler: (e: unknown, args: { range: SlickRange }) => void,
): void {
  const cellRangeSelector = selectionModel.getCellRangeSelector();
  if (cellRangeSelector) {
    eventHandler.subscribe(cellRangeSelector.onCellRangeSelecting, handler);
  }
}

/** `getGrid` reads the caller's plain `let` `grid` fresh on fire, never a ref. */
export function subscribeRowHeight(
  rowHeight: Ref<number>,
  getGrid: () => {
    setOptions: (opts: { rowHeight: number }) => void;
    updateRowCount: () => void;
    render: () => void;
  } | null,
  rootRef: Ref<HTMLElement | null>,
): void {
  watch(rowHeight, (h) => {
    const grid = getGrid();
    if (!grid) return;
    rootRef.value?.style.setProperty('--kira-header-row-height', `${h}px`);
    grid.setOptions({ rowHeight: h });
    grid.updateRowCount();
    grid.render();
  });
}
