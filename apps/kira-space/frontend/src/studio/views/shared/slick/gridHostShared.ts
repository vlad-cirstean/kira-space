import {
  type Column,
  GridAutosizeColsMode,
  type SlickEventHandler,
  type SlickHybridSelectionModel,
  type SlickRange,
} from 'slickgrid';
import { type Ref, watch } from 'vue';
import { GUTTER_WIDTH } from '../page/columns';
import type { EdgeHash } from './cssLayers';
import type { RowHandle } from './dataSource';
import type { KiraSlickGrid } from './kiraSlickGrid';
import type { ScrollVelocityTracker } from './scrollVelocity';
import type { Selection } from './selection';

// Shared by ConsoleSlickGrid.vue and SlickGridHost.vue (columns, options, scroll seed, teardown);
// biome.json's views/<kind>/* boundary is why they live here.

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
    // Never culled horizontally: the pinned per-row gutter must stay mounted when scrolled right.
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

type KiraGridOptions = NonNullable<ConstructorParameters<typeof KiraSlickGrid>[3]>;

/**
 * Options both hosts share; hosts spread it first and override after. `explicitInitialization:
 * true`: hosts call `grid.init()` after their subscriptions, so the header build reaches them and
 * init sees the attached scroll probes.
 */
export function baseKiraGridOptions(
  rowHeight: number,
  extractValue: (item: RowHandle, field: string) => unknown,
): KiraGridOptions {
  return {
    rowHeight,
    // No header drag-reorder in this app.
    enableColumnReorder: false,
    enableHtmlRendering: false,
    // Widths come from columns.ts; skipping autosizeColumns() also keeps getCellValue off the
    // render path.
    autosizeColsMode: GridAutosizeColsMode.LegacyOff,
    // slickgrid 6 renders large jumps synchronously; keep v5's 10 ms throttle (budgets.spec.ts).
    // The gutter is pinned by KiraSlickGrid (absolute plus an inline per-cell `translateX`, sticky
    // only while scrolling sideways), not v6 pinning.
    scrollRenderThrottling: 10,
    // SlickGrid's wheel handler quantizes ticks to `deltaY * rowHeight`, discarding native
    // momentum; native `overflow:auto` suffices.
    enableMouseWheelScrollHandler: false,
    // Immediate render per large-delta tick stutters a macOS fling; the default defers to the 10
    // ms throttle. Construction-time only.
    forceSyncScrolling: false,
    // Keyboard cell navigation; data columns' default `focusable`/`selectable` hold the active
    // cell.
    enableCellNavigation: true,
    enableAddRow: false,
    // Live via `setOptions`: SlickGrid reads `_options.editable` per edit attempt.
    editable: false,
    autoEdit: false,
    autoCommitEdit: true,
    asyncEditorLoading: false,
    editorCellNavOnLRKeys: false,
    explicitInitialization: true,
    selectedCellCssClass: 'kira-cell-selected',
    // Ctrl/shift disjoint *row* selection; the default, stated explicitly.
    multiSelect: true,
    // Lazy: the option is fixed at construction, the data source is not.
    // biome-ignore lint/suspicious/noExplicitAny: `Column<any>`, see gutterColumn.
    dataItemColumnValueExtractor: (item: RowHandle, columnDef: Column<any>) =>
      extractValue(item, String(columnDef.field)),
  };
}

/**
 * Seeds the scroll-velocity baseline, writing `restore` first when given. Seeding before a restore
 * write makes the next render read the jump as a fling.
 */
export function seedScrollVelocity(
  viewportEl: HTMLElement,
  tracker: ScrollVelocityTracker,
  restore?: { top: number; left: number },
): void {
  if (restore) {
    viewportEl.scrollTop = restore.top;
    viewportEl.scrollLeft = restore.left;
  }
  // Read back: the browser clamps the write.
  tracker.seed(viewportEl.scrollTop, performance.now());
}

export interface KiraGridParts {
  grid: KiraSlickGrid | null;
  eventHandler: SlickEventHandler | null;
  selectionModel: SlickHybridSelectionModel | null;
  resizeObserver: ResizeObserver | null;
  viewportEl: HTMLElement | null;
  /** Every `scroll` listener the host added to `viewportEl`. */
  scrollListeners: readonly EventListener[];
}

/**
 * Hand-ordered teardown shared by both hosts; callers null their own `let`s after. Not VueUse:
 * `useResizeObserver`/`useEventListener` dispose at scope end, which cannot be ordered before
 * `grid.destroy`.
 */
export function teardownKiraGrid(parts: KiraGridParts): void {
  parts.resizeObserver?.disconnect();
  for (const l of parts.scrollListeners) parts.viewportEl?.removeEventListener('scroll', l);
  parts.eventHandler?.unsubscribeAll();
  // `grid.destroy()` skips it; its `_eventHandler.unsubscribeAll()` needs this call.
  parts.selectionModel?.destroy();
  // `true` nulls SlickGrid's element references and unbinds listeners; KiraSlickGrid's `destroy`
  // also cancels its chase and fixes the library's `bindAncestorScrollEvents` leak.
  parts.grid?.destroy(true);
}
