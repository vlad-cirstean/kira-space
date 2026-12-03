<script setup lang="ts">
import type { TabularPage } from '@shared/protocol/page';
import { t } from '@theme/i18n';
import { copyOrReportError } from '@workbench/behaviour/clipboard';
import { announceApp } from '@workbench/behaviour/liveRegion';
import { useRowHeight } from '@workbench/lib/rowHeight';
import { shortcutFor } from '@workbench/shortcuts/keys';
import { useContextMenuStore } from '@workbench/state/contextMenu';
import type {
  Column,
  CustomDataView,
  FormatterResultWithText,
  OnClickEventArgs,
  OnHeaderClickEventArgs,
  SlickEventData,
} from 'slickgrid';
import {
  GridAutosizeColsMode,
  SlickEventHandler,
  type SlickHybridSelectionModel,
  type SlickRange,
} from 'slickgrid';
import { onMounted, onUnmounted, ref, watch } from 'vue';
import { useSettingsStore } from '../../../state/settings';
import { useCellSelectionStore } from '../../state/cellSelection';
import { classesFrom } from '../../theme/cellClass';
import { categoryForTypeClass } from '../../theme/icons';
import { disambiguateNames, type RowSnapshot } from '../shared/clipboardFormats';
import { nullCellText, truncatedCellTip } from '../shared/page/cellText';
import {
  alignmentFor,
  columnHeaderTooltip,
  DEFAULT_COLUMN_WIDTH,
  headerAwareMinWidth,
  initialWidthsByIndex,
  resetMeasureCtx,
  tooltipAttrs,
} from '../shared/page/columns';
import { displayText } from '../shared/page/display';
import { reportVisibleWindow } from '../shared/page/visibleRows';
import { searchCellLayers } from '../shared/slick/cssLayers';
import {
  createGridDataSource,
  type DisplayRowIndex,
  displayPositionOf,
  type GridDataSourceState,
  type RowHandle,
} from '../shared/slick/dataSource';
import {
  computeCellFillHash,
  gutterColumn,
  renderedPageRowBand,
  subscribeRangeSelecting,
  subscribeRowHeight,
} from '../shared/slick/gridHostShared';
import { KiraSlickGrid } from '../shared/slick/kiraSlickGrid';
import {
  rowsForColumnOps as sharedRowsForColumnOps,
  visibleRowsInSpan as sharedVisibleRowsInSpan,
} from '../shared/slick/rowVisibility';
import { createScrollVelocityTracker } from '../shared/slick/scrollVelocity';
import {
  rangesFromSelection,
  type Selection,
  selectionCovers,
  selectionFromRanges,
} from '../shared/slick/selection';
import { type CopyFormat, type CopySource, selectionText } from '../shared/slick/selectionCopy';
import { attachScrollProbes, createHybridSelectionModel } from '../shared/slick/selectionModel';
import '../shared/slick/slickTheme.css';
import 'slickgrid/dist/styles/css/slick.grid.css';
import { tabularCellMenu, tabularColumnMenu, tabularRangeMenu, tabularRowMenu } from './menu';
import { cell, getPage, setVisibleWindow } from './resultPages';
import type { ResultViewState } from './resultViewState';
import { type Match, matchedRows, searchState } from './search';
import { useConsoleViewStore } from './state';

const cellSelectionStore = useCellSelectionStore();
const contextMenuStore = useContextMenuStore();
const settingsStore = useSettingsStore();
const consoleViewStore = useConsoleViewStore();

// Console result grid, tabular branch, on the same KiraSlickGrid/dataSource.ts/slickTheme.css layer as
// `views/grid/SlickGridHost.vue` (which is bound to a data tab, so it cannot be reused directly). A
// console result has no pager, sort, pending changes or persisted column widths/order, so only a
// gutter, cell colour/alignment, search and the decode-window report are wired.
//
// The selection model matches SlickGridHost.vue's `SlickHybridSelectionModel` (rows/columns/free-form
// ranges, ⌘C, a context menu per kind in `console/menu.ts`). Console-specific: no pending-changes-aware
// rowSnapshot, no Copy as INSERT (no addressable table), no paste/delete/duplicate (read-only), and a
// filter change clears the selection rather than remapping it.
//
// The scroll mechanism (KiraSlickGrid's runway/budget/chase) is inherited: `grid.velocity`/
// `lastScrollEventAt`/`scrollEventSeq` are wired as in SlickGridHost.vue's `onMounted`, off the shared
// sampler in `shared/slick/scrollVelocity.ts`.
// No Vue reactivity on row data: grid/dataSource/viewport/handlers are plain `let`s, and every
// imperative grid call comes from a `watch` callback or DOM handler, never a `computed`.
// A formatter returns text, never DOM.
const props = defineProps<{
  pageKey: string;
  tabId: string;
  connectionId: string | null;
  path: string;
  /** Opt-in view-state persistence (the proof window): restored on mount, reported on every
   *  scroll, selection and column resize. `undefined` for the console, which keeps none. */
  viewState?: ResultViewState | null;
  /** Proof window: stronger cell lines. */
  lined?: boolean;
}>();
const emit = defineEmits<{
  copyError: [message: string];
  'update:viewState': [state: ResultViewState];
  ready: [];
}>();
const onCopyError = (message: string): void => emit('copyError', message);

// Column<T>'s own `field` type can't be satisfied by RowHandle's shape (arbitrary db column
// names) — same escape hatch kiraSlickGrid.ts/SlickGridHost.vue already use.
// biome-ignore lint/suspicious/noExplicitAny: see comment above.
type KiraColumn = Column<any>;

const GUTTER_FIELD = '__kira_gutter';

// Ad-hoc SQL (a JOIN with two `id` columns, `SELECT 1 AS x, 2 AS x`) makes `page.columns[i].name`
// non-unique, yet every SlickGrid column needs a unique `id`/`field`. Address columns by index;
// `col.name` is only header text/tooltip.
function colField(index: number): string {
  return `col_${index}`;
}

// The inverse of colField — parses the page-column index back out of a SlickGrid field/column id.
// Returns -1 for the gutter or anything else that isn't one of this file's own data-column fields.
function colIndexFromField(field: string): number {
  if (!field.startsWith('col_')) return -1;
  const idx = Number(field.slice(4));
  return Number.isInteger(idx) && idx >= 0 ? idx : -1;
}

function gutterFormatter(
  _row: number,
  _cell: number,
  _value: unknown,
  _columnDef: KiraColumn,
  dataContext: RowHandle,
): string {
  return String(dataContext.row + 1);
}

// NULL and truncated fold onto the cell className via `FormatterResultWithText.addClasses`, like
// SlickGridHost.vue's `cellFormatter` minus FK/PK nav and pending-insert branches.
function cellFormatter(
  _row: number,
  _cell: number,
  value: unknown,
  _columnDef: KiraColumn,
  _dataContext: RowHandle,
): string | FormatterResultWithText {
  const view = value as { text: string; isNull: boolean; truncated: boolean };
  if (view.isNull) return { text: nullCellText(), addClasses: 'cell-null' };
  if (view.truncated) {
    return {
      text: displayText(view.text),
      addClasses: 'cell-truncated',
      toolTip: truncatedCellTip(),
    };
  }
  return displayText(view.text);
}

// SlickGrid's `Column` carries no child markup, so write the header tooltip attributes by hand
// (`tooltipAttrs`). The hover controller triggers off `data-kira-tip` and only then reads
// `data-kira-tip-parts`, so both are required.

// A console result has no tab state like `DataTabState.columnWidths`. Widths are keyed by column name
// on the tab's runtime record (`consoleColumnWidths`/`setConsoleColumnWidths` in state.ts): the first
// measured width for a name becomes its sticky width for the session, and every later build
// (`:key="pageKey"` remounts per run) reuses it, as SlickGridHost.vue's `storedWidths[name] ?? measured[name]`.
// A manual resize (`onColumnsResized`) commits the same way. Every column is `sortable: false` (no
// re-query path). The gutter is focusable/selectable because `rowSelectColumnIds` needs it for a row
// selection; Tab/Left-arrow landing on it is a side effect shared with SlickGridHost.vue.
function buildColumns(page: TabularPage): KiraColumn[] {
  const cols: KiraColumn[] = [
    gutterColumn(GUTTER_FIELD, gutterFormatter, 'console-result-gutter-cell'),
  ];
  // Indexed, not name-keyed: `initialWidths` would collide on duplicate names. The session sticky-width
  // store is the one name-keyed exception, since a later result's columns must match by name to inherit
  // a width; duplicate-named columns share one width.
  const measured = initialWidthsByIndex(page);
  const stored = consoleViewStore.consoleColumnWidths(props.tabId);
  const nextStored: Record<string, number> = { ...stored };
  let storedChanged = false;
  page.columns.forEach((col, i) => {
    const classes = [`tc-${categoryForTypeClass(col.typeClass)}`];
    if (alignmentFor(col) === 'right') classes.push('kira-align-right');
    const tooltip = columnHeaderTooltip(col, col.dataType);
    // Columns are never sortable and show no PK/FK badge, so this is `max(MIN_WIDTH, ceil(headerText + 16))`:
    // header furniture is 16px padding, already covered by `measuredWidths`' `CELL_PADDING`.
    const floor = headerAwareMinWidth(col.name, { padding: 16, sortControl: 0, keyBadge: 0 });
    // The tab's sticky width for this name wins over a fresh measurement; the first sighting measures
    // it and commits the result below.
    const width = stored[col.name] ?? measured[i] ?? DEFAULT_COLUMN_WIDTH;
    if (stored[col.name] === undefined) {
      nextStored[col.name] = width;
      storedChanged = true;
    }
    cols.push({
      id: colField(i),
      field: colField(i),
      name: col.name,
      // `measured[i]` already has the `MIN_WIDTH` floor and `DEFAULT_COLUMN_WIDTH` (96) exceeds it, so
      // width needs no clamp. `minWidth` must match so a drag cannot undercut a fresh render.
      width,
      minWidth: floor,
      resizable: true,
      sortable: false,
      cssClass: classes.join(' '),
      formatter: cellFormatter,
      cellAttrs: {
        'data-testid': 'console-result-cell',
        'data-column': col.name,
        'data-col-index': String(i),
      },
      headerCellAttrs: {
        'data-testid': 'console-result-header-cell',
        'data-column': col.name,
        ...tooltipAttrs(tooltip),
      },
    });
  });
  if (storedChanged) consoleViewStore.setConsoleColumnWidths(props.tabId, nextStored);
  return cols;
}

const { single: rowHeight } = useRowHeight();

const rootRef = ref<HTMLElement | null>(null);

// Plain `let`, never reactive (same rule as CodeMirrorHost.vue/SlickGridHost.vue).
let grid: KiraSlickGrid | null = null;
let eventHandler: SlickEventHandler | null = null;
let dataSource: ReturnType<typeof createGridDataSource> | null = null;
let viewportEl: HTMLElement | null = null;
let resizeObserver: ResizeObserver | null = null;
let page: TabularPage | null = null;

// Sampler lives in `shared/slick/scrollVelocity.ts`; `scrollEventSeq` is a simpler local counter it does not own.
let scrollEventSeq = 0;
const scrollVelocityTracker = createScrollVelocityTracker(() => viewportEl);

function onViewportScroll(): void {
  const el = viewportEl;
  if (!el) return;
  scrollEventSeq++;
  scrollVelocityTracker.recordOffsetSample(el.scrollTop, performance.now());
  emitViewState();
}

// Set while applying saved state so the events it causes are not reported as the user's.
let restoring = false;

function emitViewState(): void {
  if (props.viewState === undefined || restoring) return;
  emit('update:viewState', {
    resultScrollTop: viewportEl?.scrollTop ?? 0,
    resultScrollLeft: viewportEl?.scrollLeft ?? 0,
    selection: currentSelection,
    selectedRow: null,
    expanded: [],
    columnWidths: { ...consoleViewStore.consoleColumnWidths(props.tabId) },
  });
}

// Per-render DOM pass: SlickGrid writes the display position to a row's `data-row`; correct it to the
// page row that other subsystems (cell editor panel, search) address. Idempotent: rows already carrying
// `data-kira-row-tagged` are skipped. The row div is cloned per frozen pane; only the right (data)
// pane's clone gets `data-testid="console-result-row"`, one testid per row.
function tagRenderedRows(): void {
  const root = rootRef.value;
  if (!root || !dataSource) return;
  const rowEls = root.querySelectorAll<HTMLElement>('.slick-row:not([data-kira-row-tagged])');
  for (const el of rowEls) {
    const pos = Number(el.dataset.row);
    if (!Number.isFinite(pos)) continue;
    const handle = dataSource.getItem(pos);
    el.dataset.row = String(handle.row);
    el.dataset.kiraRowTagged = '1';
    el.dataset.testid = 'console-result-row';
  }
}

// Decode-window/retention report, driven from `grid.onRendered`/`lastRenderedRowBounds` as in
// SlickGridHost.vue's `onGridRendered`. Uses the rendered (overscanned) band, not the strictly visible
// one, so a row in the runway keeps its decode cache.
function onGridRendered(): void {
  if (!grid || !dataSource) return;
  const band = renderedPageRowBand(grid, dataSource);
  if (!band) return;
  reportVisibleWindow(props.tabId, band.lo, band.hi + 1, setVisibleWindow, props.pageKey);
}

function fieldAtCol(colIdx: number): string | undefined {
  const c = grid?.getColumns()[colIdx];
  return c ? String(c.field) : undefined;
}

// Drag-in-progress twin of the fill SlickGrid draws at commit via `selectedCellCssClass`; written to
// the same 'kira-cell-selected' layer key so the commit's write and this preview replace each other.
// Bounded by the rendered band, like the edge layer.
//
// Needed because `SlickHybridSelectionModel.handleCellRangeSelected` no-ops for CELL-mode
// `onCellRangeSelecting` (only drag-END reaches `setSelectedRanges`), and `dragToSelect: true`, which
// the gutter row-range drag needs, zeroes the stock decorator border; a cell-range drag otherwise
// painted nothing until mouseup.
// Never writes `currentSelection`: a drag back over its anchor cell transiently looks like a completed
// one-cell selection, and `onSelectedRangesChanged` supersedes every layer here when the drag ends.
function onCellRangeSelecting(_e: unknown, args: { range: SlickRange }): void {
  if (!grid || !dataSource || !selectionModel || selectionModel.currentSelectionModeIsRow()) return;
  const posSel = selectionFromRanges([args.range], false, null);
  const pageSel = posSel ? toPageRowSelection(posSel) : null;
  const ds = dataSource;
  grid.setCellCssStyles(
    'kira-cell-selected',
    computeCellFillHash(
      pageSel,
      grid.lastRenderedRowBounds,
      (pos) => ds.getItem(pos).row,
      (c) => colField(c),
    ),
  );
}

// Same `SlickHybridSelectionModel` configuration as SlickGridHost.vue. `currentSelection` is the
// plain, non-reactive, page-row-space (never display position) selection, populated by
// `onSelectedRangesChanged` and read by `onCopy`/`onKeydown`/`onContextMenu`.
let selectionModel: SlickHybridSelectionModel | null = null;
// One-shot flag consumed by the next onSelectedRangesChanged call — selection.ts's own documented
// shape (selectionFromRanges' own `pendingKind` parameter).
let pendingSelectionKind: 'column' | null = null;
let currentSelection: Selection | null = null;

// The translation `selection.ts` deliberately leaves to its caller: a `SlickRange`'s rows are
// DISPLAY positions, `Selection`'s are PAGE rows — SlickGridHost.vue's own toPageRowSelection,
// using this file's existing dataSource.getItem(pos).row rather than a second index structure.
function toPageRowSelection(sel: Selection): Selection {
  if (!dataSource) return sel;
  const toPageRow = (pos: number) => dataSource?.getItem(Math.max(0, pos)).row ?? pos;
  switch (sel.kind) {
    case 'cell':
      return { ...sel, row: toPageRow(sel.row) };
    case 'range':
      return { ...sel, anchorRow: toPageRow(sel.anchorRow), row: toPageRow(sel.row) };
    case 'row':
      return { ...sel, rows: sel.rows.map(toPageRow) };
    default:
      return sel;
  }
}

// Fires on every setSelectedRanges call: a click, a drag end, the gutter's own row-select click,
// this file's own header-click column push (below).
function onSelectedRangesChanged(_e: unknown, ranges: SlickRange[]): void {
  const rowMode = selectionModel?.currentSelectionModeIsRow() ?? false;
  const kind = pendingSelectionKind;
  pendingSelectionKind = null;
  const posSel = selectionFromRanges(ranges, rowMode, kind);
  currentSelection = posSel ? toPageRowSelection(posSel) : null;
  emitViewState();
}

// SlickGrid persists nothing on a handle drag, so read a manual resize off `getColumns()` and commit it
// to the tab's sticky-width store, same as `buildColumns`' first measurement: a later query cannot
// tell which produced the width.
function onColumnsResized(): void {
  if (!grid) return;
  const widths: Record<string, number> = { ...consoleViewStore.consoleColumnWidths(props.tabId) };
  for (const col of grid.getColumns()) {
    if (col.id === GUTTER_FIELD || col.width === undefined) continue;
    widths[String(col.name)] = col.width;
  }
  consoleViewStore.setConsoleColumnWidths(props.tabId, widths);
  emitViewState();
}

// No `.header-select-zone` or `onHeaderCellRendered`: no sort, so a plain header body click selects the column.
function onGridHeaderClick(_e: unknown, args: OnHeaderClickEventArgs): void {
  if (!grid || !selectionModel || !page) return;
  if (args.column.id === GUTTER_FIELD) return;
  const displayCol = colIndexFromField(String(args.column.field));
  if (displayCol < 0) return;
  const displayRowCount = matchedRows(props.tabId)?.length ?? page.rowCount;
  const colCount = grid.getColumns().length - 1; // minus the gutter
  pendingSelectionKind = 'column';
  selectionModel.setSelectedRanges(
    rangesFromSelection({ kind: 'column', cols: [displayCol] }, displayRowCount, colCount),
  );
}

// Also publishes into the read-only cell-editor dock. `selectedCellCssClass` makes SlickGrid paint the
// highlight off `selectionModel`'s ranges.
function onGridClick(_e: SlickEventData, args: OnClickEventArgs): void {
  if (!grid || !dataSource || !page) return;
  if (args.cell === 0) return; // the gutter selects a row via rowSelectColumnIds, not a publish
  const field = fieldAtCol(args.cell);
  if (!field) return;
  const pageCol = colIndexFromField(field);
  if (pageCol < 0) return;
  const column = page.columns[pageCol];
  if (!column) return;
  const handle = dataSource.getItem(args.row);
  const view = cell(props.pageKey, handle.row, pageCol);
  cellSelectionStore.publishSelectedCell({
    tabId: props.tabId,
    connectionId: props.connectionId,
    path: props.path,
    columnIndex: pageCol,
    column,
    row: handle.row,
    value: view.isNull ? null : view.text,
    truncated: view.truncated,
    hasPrimaryKey: column.isPrimaryKey,
    // No onEdit/onRevert: a console result has no addressable row/table to write a change back
    // to, so this stays view-only in the cell editor panel — same as ConsoleResultGrid.vue's own
    // former `selectTabularCell`.
  });
}

function cellAt(row: number, col: number): { text: string; isNull: boolean } {
  return cell(props.pageKey, row, col);
}

// Keyboard copy and every Copy menu item read through this one source. Row snapshots memoize per
// source, so a menu's items share one pass over the selected rows.
function copySource(): CopySource {
  // A console result can repeat a column name (self-joins, `SELECT 1 AS x, 2 AS x`) -- disambiguated
  // so `values` never loses an occurrence to a same-named later one.
  const names = disambiguateNames(page?.columns.map((c) => c.name) ?? []);
  const snapshots = new Map<number, RowSnapshot>();
  return {
    cellAt,
    rowSnapshot: (row) => {
      let snap = snapshots.get(row);
      if (!snap) {
        const values: Record<string, string | null> = {};
        names.forEach((name, i) => {
          const dc = cellAt(row, i);
          values[name] = dc.isNull ? null : dc.text;
        });
        snap = { columns: names, values };
        snapshots.set(row, snap);
      }
      return snap;
    },
    columnName: (col) => page?.columns[col]?.name ?? '',
    rowsInSpan: visibleRowsInSpan,
    allRows: rowsForColumnOps,
  };
}

// Column-scoped rule via `views/shared/slick/rowVisibility.ts` pure functions, bound to this file's displayRows/page.
function rowsForColumnOps(): number[] {
  return sharedRowsForColumnOps(matchedRows(props.tabId), page?.rowCount ?? 0);
}

function visibleRowsInSpan(r0: number, r1: number): number[] {
  return sharedVisibleRowsInSpan(matchedRows(props.tabId), r0, r1);
}

// ⌘/Ctrl+C over the current selection.
function onCopy(): void {
  const sel = currentSelection;
  if (!sel || !page) return;
  void copyOrReportError(selectionText(sel, 'tsv', copySource()), onCopyError, () =>
    announceApp(t('studio.copy.selection.announce')),
  );
}

// Right-click acts on what is shown selected: the current selection when it covers the hit, else
// the hit itself, which becomes the selection first (the data grid's rule).
function menuTarget(hitCell: number, pageRow: number): Selection {
  const sel = currentSelection;
  const idx: DisplayRowIndex = {
    displayRows: matchedRows(props.tabId),
    pageRowCount: page?.rowCount ?? 0,
  };
  const pos = displayPositionOf(idx, pageRow);
  if (hitCell === 0) {
    if (sel?.kind === 'row' && sel.rows.includes(pageRow)) return sel;
    grid?.setActiveCell(pos, 0, false, false, false);
    return { kind: 'row', rows: [pageRow] };
  }
  const displayCol = hitCell - 1;
  if (sel && selectionCovers(sel, pageRow, displayCol)) return sel;
  if (sel?.kind === 'cell' && sel.row === pageRow && sel.col === displayCol) return sel;
  grid?.setActiveCell(pos, hitCell, false, false, false);
  return { kind: 'cell', row: pageRow, col: displayCol };
}

// Right-click opens the menu matching the selection it acts on (see menuTarget).
function onGridContextMenu(e: SlickEventData): void {
  if (!grid || !dataSource || !page) return;
  const hit = grid.getCellFromEvent(e);
  if (!hit) return;
  e.preventDefault();
  const nativeLike = e as unknown as MouseEvent;
  const pageRow = dataSource.getItem(hit.row).row;
  const field = hit.cell === 0 ? null : fieldAtCol(hit.cell);
  const pageCol = field ? colIndexFromField(field) : -1;
  if (hit.cell !== 0 && pageCol < 0) return;
  const target = menuTarget(hit.cell, pageRow);
  const src = copySource();
  const ctx = {
    onError: onCopyError,
    copy: (format: CopyFormat) => selectionText(target, format, src),
  };
  const columnName = page.columns[pageCol]?.name ?? '';
  switch (target.kind) {
    case 'row':
      contextMenuStore.openContextMenu(nativeLike, tabularRowMenu(ctx));
      break;
    case 'range':
      contextMenuStore.openContextMenu(nativeLike, tabularRangeMenu(ctx));
      break;
    case 'column':
      contextMenuStore.openContextMenu(nativeLike, tabularColumnMenu({ ...ctx, columnName }));
      break;
    case 'cell':
      contextMenuStore.openContextMenu(nativeLike, tabularCellMenu({ ...ctx, columnName }));
      break;
  }
}

// A header right-click never changes the selection (it only opens the column menu), so it copies
// the clicked column, not the current selection.
function onGridHeaderContextMenu(e: SlickEventData, args: { column: KiraColumn }): void {
  if (!grid || !page) return;
  if (args.column.id === GUTTER_FIELD) return;
  e.preventDefault();
  const displayCol = colIndexFromField(String(args.column.field));
  if (displayCol < 0) return;
  const column = page.columns[displayCol];
  if (!column) return;
  const src = copySource();
  const target: Selection = { kind: 'column', cols: [displayCol] };
  contextMenuStore.openContextMenu(
    e as unknown as MouseEvent,
    tabularColumnMenu({
      onError: onCopyError,
      columnName: column.name,
      copy: (format) => selectionText(target, format, src),
    }),
  );
}

// Local, DOM-focus-scoped copy, never a native Electron accelerator. `handleKeyDown` triggers
// `onKeyDown` first and honours `stopImmediatePropagation` right after, as in SlickGridHost.vue.
function onKeydown(e: SlickEventData): void {
  if (shortcutFor(e.getNativeEvent<KeyboardEvent>(), ['grid.copy']) !== null) {
    e.preventDefault();
    e.stopImmediatePropagation();
    onCopy();
  }
}

// Same "hide non-matching rows" toggle as grid/documents/keyvalue. `matchedRows(tabId)` is the filter
// and the data source: a filtered row keeps its real page-row number in the gutter.
function dataSourceState(): GridDataSourceState {
  return {
    index: { displayRows: matchedRows(props.tabId), pageRowCount: page?.rowCount ?? 0 },
    inserts: [],
    extractValue: (item, field) => cell(props.pageKey, item.row, colIndexFromField(field)),
  };
}

// Search highlight is two keyed `setCellCssStyles` layers (every match, and the current one) built by
// `searchCellLayers` in `shared/slick/cssLayers.ts`. Not clipped to the rendered band, like
// SlickGridHost.vue's `kira-search`: results are not bounded by it. `isVisibleColumn` is always `true`
// since a console result never reorders or hides columns.
function refreshSearchLayer(): void {
  if (!grid || !page) return;
  const entry = searchState[props.tabId];
  const idx: DisplayRowIndex = {
    displayRows: matchedRows(props.tabId),
    pageRowCount: page.rowCount,
  };
  const [matchHash, currentHash] = searchCellLayers(
    entry?.matches ?? [],
    entry?.index ?? -1,
    (col) => (page && col >= 0 && col < page.columns.length ? colField(col) : undefined),
    () => true,
    (row) => displayPositionOf(idx, row),
    classesFrom({ searchMatch: true })[0] ?? 'search-match',
    classesFrom({ searchMatchCurrent: true })[0] ?? 'search-match-current',
  );
  grid.setCellCssStyles('kira-search', matchHash);
  grid.setCellCssStyles('kira-search-current', currentHash);
}

// Find toolbar go-to-match, delegated from ConsoleResultGrid.vue. SlickGrid addresses rows by display
// position, so use the `displayPositionOf` arithmetic of the search layer above.
function goToMatch(match: Match): void {
  if (!grid || !page) return;
  const idx: DisplayRowIndex = {
    displayRows: matchedRows(props.tabId),
    pageRowCount: page.rowCount,
  };
  const pos = displayPositionOf(idx, match.row);
  grid.scrollRowIntoView(pos);
  grid.setActiveCell(pos, match.col + 1); // +1: the frozen gutter occupies display column 0
}
defineExpose({ goToMatch });

onMounted(() => {
  const el = rootRef.value;
  if (!el) return;

  const p = getPage(props.pageKey);
  // The caller only mounts this component for a tabular result (ConsoleResultGrid.vue's own
  // `page.kind === 'tabular'` gate) — this narrows the type, it never fires in practice.
  if (p?.kind !== 'tabular') return;
  page = p;

  dataSource = createGridDataSource(dataSourceState());
  const saved = props.viewState;
  if (saved && Object.keys(saved.columnWidths).length > 0) {
    consoleViewStore.setConsoleColumnWidths(props.tabId, { ...saved.columnWidths });
  }

  el.style.setProperty('--kira-header-row-height', `${rowHeight.value}px`);

  grid = new KiraSlickGrid(el, dataSource as CustomDataView<RowHandle>, buildColumns(p), {
    rowHeight: rowHeight.value,
    // This app never drags a header to reorder (slickgrid 6 has native drag, no Sortable).
    enableColumnReorder: false,
    // Cell text is untrusted database content.
    enableHtmlRendering: false,
    // Column widths are measured by columns.ts (canvas-based `initialWidths`).
    autosizeColsMode: GridAutosizeColsMode.LegacyOff,
    // slickgrid 6's default is 0; keep v5's 10 ms throttle on large vertical jumps. The sticky
    // row-number gutter is a per-row `position: sticky` cell (gridHostShared.ts, slickTheme.css).
    scrollRenderThrottling: 10,
    // Native `overflow:auto` plus the native `scroll` listener suffice; SlickGrid's wheel handler would discard native momentum.
    enableMouseWheelScrollHandler: false,
    // Keyboard cell navigation; data columns' default `focusable`/`selectable` let them hold the active cell.
    enableCellNavigation: true,
    enableAddRow: false,
    // Read-only: no editor or inline edit trigger.
    editable: false,
    autoEdit: false,
    autoCommitEdit: true,
    asyncEditorLoading: false,
    editorCellNavOnLRKeys: false,
    explicitInitialization: false,
    // SlickGrid's selection layer, straight off `selectionModel`'s ranges, as in SlickGridHost.vue.
    selectedCellCssClass: 'kira-cell-selected',
    multiSelect: true,
    dataItemColumnValueExtractor: (item: RowHandle, columnDef: KiraColumn) =>
      dataSource?.extractValue(item, String(columnDef.field)),
  });
  attachScrollProbes(grid, scrollVelocityTracker, () => scrollEventSeq);

  // Same configuration as SlickGridHost.vue: rows, columns, or a free-form cell range.
  selectionModel = createHybridSelectionModel(GUTTER_FIELD);
  grid.setSelectionModel(selectionModel);

  eventHandler = new SlickEventHandler();
  eventHandler.subscribe(grid.onRendered, tagRenderedRows);
  eventHandler.subscribe(grid.onRendered, onGridRendered);
  eventHandler.subscribe(grid.onClick, onGridClick);
  eventHandler.subscribe(grid.onHeaderClick, onGridHeaderClick);
  eventHandler.subscribe(grid.onContextMenu, onGridContextMenu);
  eventHandler.subscribe(grid.onHeaderContextMenu, onGridHeaderContextMenu);
  eventHandler.subscribe(grid.onColumnsResized, onColumnsResized);
  eventHandler.subscribe(grid.onKeyDown, onKeydown);
  eventHandler.subscribe(selectionModel.onSelectedRangesChanged, onSelectedRangesChanged);
  subscribeRangeSelecting(eventHandler, selectionModel, onCellRangeSelecting);

  // Not useEventListener/useResizeObserver, as in SlickGridHost.vue: registration order against
  // SlickGrid's internal scroll listener matters for the velocity sampler, and `onUnmounted` tears
  // these down in a hand-ordered position relative to `eventHandler`/`grid.destroy()`.
  viewportEl = grid.getViewportNode() ?? null;
  if (viewportEl) {
    scrollVelocityTracker.seed(viewportEl.scrollTop, performance.now());
    viewportEl.addEventListener('scroll', onViewportScroll, { passive: true });
  }
  grid.render();
  // A tab switch can remount onto a result whose search completed before it was hidden.
  refreshSearchLayer();

  resizeObserver = new ResizeObserver(() => grid?.resizeCanvas());
  resizeObserver.observe(el);
  restoreViewState(saved);
});

// The selection must fit the page: a stale index would paint nothing or throw in SlickGrid.
function selectionFits(sel: Selection, rowCount: number, colCount: number): boolean {
  switch (sel.kind) {
    case 'cell':
      return sel.row < rowCount && sel.col < colCount;
    case 'range':
      return (
        Math.max(sel.row, sel.anchorRow) < rowCount && Math.max(sel.col, sel.anchorCol) < colCount
      );
    case 'row':
      return sel.rows.every((r) => r < rowCount);
    default:
      return sel.cols.every((c) => c < colCount);
  }
}

// Applies the saved selection, then the scroll offsets, and reports `ready` once SlickGrid has
// mounted the rows at that offset: the strictly visible rows always render in the one synchronous
// pass below, and the two frames let a queued chase settle before a screenshot reads the DOM.
function restoreViewState(saved: ResultViewState | null | undefined): void {
  if (saved && grid && viewportEl && selectionModel && page) {
    restoring = true;
    try {
      const colCount = grid.getColumns().length - 1;
      const sel = saved.selection;
      if (sel && selectionFits(sel, page.rowCount, colCount)) {
        if (sel.kind === 'column') pendingSelectionKind = 'column';
        selectionModel.setSelectedRanges(rangesFromSelection(sel, page.rowCount, colCount));
        currentSelection = sel;
      }
      viewportEl.scrollTop = saved.resultScrollTop;
      viewportEl.scrollLeft = saved.resultScrollLeft;
      grid.syncToViewportScroll();
    } finally {
      restoring = false;
    }
  }
  requestAnimationFrame(() => requestAnimationFrame(() => emit('ready')));
}

onUnmounted(() => {
  resizeObserver?.disconnect();
  resizeObserver = null;
  if (viewportEl) viewportEl.removeEventListener('scroll', onViewportScroll);
  eventHandler?.unsubscribeAll();
  eventHandler = null;
  // `grid.destroy()` never calls `selectionModel.destroy()`.
  selectionModel?.destroy();
  selectionModel = null;
  currentSelection = null;
  // `true` nulls SlickGrid's element references and unbinds its listeners; forgetting it was the risk.
  // KiraSlickGrid's `destroy` override also fixes the library's `bindAncestorScrollEvents` capture-flag leak.
  grid?.destroy(true);
  grid = null;
  dataSource = null;
  viewportEl = null;
  page = null;
});

subscribeRowHeight(rowHeight, () => grid, rootRef);

// A font change leaves unstored columns sized for the font active when columns.ts's shared measuring context was created.
watch(
  () => settingsStore.appearanceVersion.n,
  () => {
    if (!grid || !page) return;
    resetMeasureCtx();
    grid.setColumns(buildColumns(page));
    grid.render();
  },
);

// The filter is the data source: `matchedRows(tabId)` tracks the search scan result and "filter to matches" toggle.
watch(
  () => matchedRows(props.tabId),
  () => {
    if (!grid || !dataSource) return;
    dataSource.setState(dataSourceState());
    grid.updateRowCount();
    grid.invalidateAllRows();
    grid.render();
    refreshSearchLayer();
    // A selection range built under the old filter can point at a different row under the new one.
    // Unlike SlickGridHost.vue's `refreshSelectionForFilterChange` (remaps), clear it: a row index
    // into a replaced page identifies nothing.
    selectionModel?.setSelectedRanges([]);
  },
);

// `kira-search` trigger: a scan publishing a result, or goNext/goPrev moving the current match.
// Signature is result identity + current index + pending; `refreshSearchLayer` rebuilds the hash.
watch(
  () => {
    const entry = searchState[props.tabId];
    return entry ? `${entry.matches.length}:${entry.index}:${entry.pending ? 1 : 0}` : '';
  },
  () => refreshSearchLayer(),
);
</script>

<template>
  <!-- Type-based cell colour, the same class toggle as SlickGridHost.vue's root, extending the
       rowColoring setting to console results. `.slick-grid-host` scopes every slickTheme.css rule;
       imported globally here so a console panel never depends on a data tab having been opened. -->
  <div
    class="slick-grid-host relative h-full font-data text-kira-md text-fg"
    :class="{
      'kira-grid--row-coloring': settingsStore.appearance.rowColoring,
      'kira-grid--lined': lined,
    }"
  >
    <div ref="rootRef" class="slick-grid-mount h-full w-full"></div>
  </div>
</template>
