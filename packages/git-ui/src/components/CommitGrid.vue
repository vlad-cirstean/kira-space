<script setup lang="ts">
/** SlickGrid builds rows and cells, never `v-for`; `markRaw`, since Vue's proxy would wrap its
 * DOM nodes. */
import type { CommitRecord, RowPlan } from '@kira/git-core';
import AttributeTooltip from '@theme/components/AttributeTooltip.vue';
import { ResizeHandle } from '@theme/components/ui/resizable';
import { t } from '@theme/i18n';
import { useEventListener, useResizeObserver } from '@vueuse/core';
import { formatAbsoluteUtc, formatAgeCompact } from '@workbench/behaviour/format';
import type { Column, OnRenderedEventArgs } from 'slickgrid';
import { SlickGrid } from 'slickgrid';
import { nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue';
import { graphColumnWidth } from '../graph/geometry.ts';
import { createGraphFormatter } from '../graph/graphColumn.ts';
import { useGraphVisible } from '../graphVisibility.ts';
import {
  type ColumnFit,
  type ColumnFitInput,
  effectiveGraphWidth,
  fitColumns,
  MAX_COLUMN_WIDTH,
  maxDragWidth,
} from '../lib/columnFit.ts';
import { buildColumns, collapsedMessageText, createCommitDataView } from '../lib/columns.ts';
import { measureAbsoluteDateWidth } from '../lib/dateFormat.ts';
import { type GridKeyboardDeps, handleGridKeyDown } from '../lib/gridKeyboard.ts';
import { composeRowLabel } from '../lib/rowAccessibility.ts';
import type { ChangeRequestState } from '../state/changeRequests.ts';
import type { GraphOrderState } from '../state/graphOrder.ts';
import type { GraphViewState } from '../state/graphView.ts';
import type { SearchState } from '../state/search.ts';
import type { SelectionState } from '../state/selection.ts';
import { type ColumnWidths, type DateFormat, DEFAULT_COLUMN_WIDTHS } from '../state/viewState.ts';
import { compactRowHeightPx, rowHeightPx, TokenReader } from '../theme/readTokens.ts';

const props = defineProps<{
  graphView: GraphViewState;
  order: GraphOrderState;
  selection: SelectionState;
  columnWidths: ColumnWidths;
  dateFormat: DateFormat;
  /** Persisted scroll target (`viewState.scrollRow`), applied once after first paint. */
  initialScrollRow?: number;
  /** The message column's highlight source; defaults to plain subjects. */
  search?: SearchState;
  /** The graph indicator's PR source; optional, defaulting to a badge-free message column. */
  changeRequests?: ChangeRequestState;
  /** `true` moves `author`/`date` to `compact: true`, widening `message`; the detail pane shows
   * them. */
  detailOpen: boolean;
}>();

const emit = defineEmits<{
  (e: 'update:columnWidths', widths: ColumnWidths): void;
  /** Drawn graph column width for the uncommitted strip; not persisted. */
  (e: 'graphWidth', px: number): void;
  /** Top loaded row in view as a row index: it survives a re-walk, a pixel offset does not. */
  (e: 'scroll', row: number): void;
  /** Selected row clicked again, or `Enter`: toggles the detail pane. */
  (e: 'toggleDetail'): void;
  /** An unselected row's first click: opens the detail pane, never closes it. */
  (e: 'openDetail'): void;
  /** `Esc`: close the detail pane unconditionally. */
  (e: 'closeDetail'): void;
  /** `F5` with grid focus. */
  (e: 'refresh'): void;
  /** Right-click, `Shift+F10` or Menu key on a row. */
  (e: 'contextMenu', detail: { row: number; x: number; y: number }): void;
  /** Right-click on a ref badge; fires instead of `contextMenu`, row still selected. */
  (
    e: 'refContextMenu',
    detail: { kind: 'branch' | 'remoteBranch'; name: string; x: number; y: number },
  ): void;
  /** Stash counterpart of `refContextMenu`; the row is the stash commit. */
  (e: 'stashContextMenu', detail: { row: number; x: number; y: number }): void;
  /** Click on the inline PR badge; never fires with `openDetail`/`toggleDetail`. */
  (e: 'openChangeRequest', number: number): void;
}>();

const MIN_COLUMN_WIDTH = 40;
const MIN_MESSAGE_WIDTH = 120;
// Mirrors `.slick-cell` horizontal padding (`px-2`, 8px), one side; the caller doubles it.
const CELL_PADDING_PX = 8;

const host = ref<HTMLDivElement | null>(null);
const dateWidthProbe = ref<HTMLSpanElement | null>(null);
let grid: SlickGrid<CommitRecord> | undefined;
const tokenReader = new TokenReader();

// Never below the drag minimum: the row SVG clips lanes past its right edge.
const widths = ref<ColumnWidths>({
  ...props.columnWidths,
  graph: Math.max(MIN_COLUMN_WIDTH, props.columnWidths.graph),
});
// Grow-only lane width for this mount; the column never renders below it, so no node clips.
const laneFloor = ref(0);
let graphAuto = false;

/** Pixel width the absolute date format needs at the current font and zoom; `0` until measured. */
const measuredDateWidth = ref(0);

function remeasureDateWidth(): void {
  const probe = dateWidthProbe.value;
  if (!probe) return;
  const font = getComputedStyle(probe).font;
  measuredDateWidth.value = Math.ceil(measureAbsoluteDateWidth(font) + 2 * CELL_PADDING_PX);
}

function minWidthFor(column: keyof ColumnWidths): number {
  if (column === 'graph') return Math.max(MIN_COLUMN_WIDTH, laneFloor.value);
  return column === 'date' ? Math.max(MIN_COLUMN_WIDTH, measuredDateWidth.value) : MIN_COLUMN_WIDTH;
}

function graphWidth(): number {
  return effectiveGraphWidth(
    widths.value.graph,
    minWidthFor('graph'),
    laneFloor.value > 0 && graphAuto,
  );
}

/** Display rows (SlickGrid) vs store rows (props): an accessor, so a plan rebuild only
 * invalidates the grid. */
function plan(): RowPlan {
  return props.graphView.plan.value;
}

// Node sits `compactRowHeight / 2` above the row bottom, on the subject line.
const graphFormatter = createGraphFormatter(
  props.graphView.layout,
  props.graphView.store,
  plan,
  () => props.graphView.layoutCurrent,
  (row) => grid?.getRowHeight(row) ?? compactRowHeightPx(tokenReader),
  () => compactRowHeightPx(tokenReader),
  graphWidth,
);

const handleLeftAuthor = ref(0);
const handleLeftDate = ref(0);
const handleLeftGraph = ref(0);
const maxGraph = ref(MAX_COLUMN_WIDTH);
const maxAuthor = ref(MAX_COLUMN_WIDTH);
const maxDate = ref(MAX_COLUMN_WIDTH);
const effectiveWidths = ref<ColumnFit>({ graph: 0, author: 0, date: 0, message: 0 });

let unsubscribeLayout: (() => void) | undefined;
let unsubscribeTokens: (() => void) | undefined;
let resizeRaf = 0;
let scrollRaf = 0;
let previousSelectedRow = -1;
let initialScrollApplied = false;

// `false` while hidden (kept mount): watchers skip rebuilds and mark one owed; the catch-up watch
// replays it.
const graphVisible = useGraphVisible();
let pendingRebuildOnVisible = false;

// Row a click or key move just selected; the next render focuses it, other selection changes must
// not steal focus.
let pendingFocusRow: number | null = null;

// Row holding DOM focus: `render()` recreates nodes without `focusin`, so focus falls to `<body>`;
// `applyAccessibility` restores it.
let focusedRowIndex: number | null = null;

function handleFocusIn(event: FocusEvent): void {
  const target = event.target;
  if (!(target instanceof HTMLElement)) return;
  // The canvas holds focus for a row scrolled out of view, so the row stays the focused one.
  if (target === grid?.getCanvasNode()) return;
  const rowAttr = target.closest('.slick-row')?.getAttribute('data-row');
  focusedRowIndex = rowAttr != null ? Number(rowAttr) : null;
}

function fitInput(): ColumnFitInput {
  return {
    stored: widths.value,
    available: availableWidth(),
    graphFloor: minWidthFor('graph'),
    graphAuto: laneFloor.value > 0 && graphAuto,
    minAuthor: MIN_COLUMN_WIDTH,
    minDate: minWidthFor('date'),
    minMessage: MIN_MESSAGE_WIDTH,
    compact: props.detailOpen,
  };
}

function searchPattern(): RegExp | undefined {
  const search = props.search;
  if (search === undefined || search.scope.value === 'refs') return undefined;
  const compiled = search.compiled.value;
  return compiled.kind === 'ok' ? compiled.pattern : undefined;
}

/** Branch name for a placeholder's text and `aria-label`; `undefined` for the synthetic `other`
 * group (no `TipRef`). */
function groupLabelFor(groupIndex: number): string | undefined {
  return props.order.tips[groupIndex]?.label;
}

/** Width the column model sums to: viewport `clientWidth`; `host.clientWidth` gives a permanent
 * h-scrollbar. */
function availableWidth(): number {
  const viewport = grid?.getViewportNode();
  return Math.floor(viewport?.clientWidth ?? host.value?.clientWidth ?? 0);
}

function currentColumns(): Column<CommitRecord>[] {
  const laneCount = props.graphView.laneCount.value;
  const fit = fitColumns(fitInput());
  return buildColumns(
    { graph: fit.graph, author: fit.author, date: fit.date, laneCount, messageWidth: fit.message },
    { dateFormat: () => props.dateFormat, now: () => Date.now() },
    graphFormatter,
    { pattern: searchPattern },
    {
      // `undefined` = nothing resolved yet, not "resolved, no PR". Badges only the commit a PR head
      // points at.
      changeRequestsFor: (sha) => props.changeRequests?.changeRequestsHeadedAt(sha),
    },
    { compact: props.detailOpen },
    { plan, labelFor: groupLabelFor },
  );
}

function updateHandlePositions(): void {
  const input = fitInput();
  const fit = fitColumns(input);
  effectiveWidths.value = fit;
  handleLeftGraph.value = fit.graph;
  maxGraph.value = maxDragWidth('graph', fit, input);
  if (props.detailOpen) return;
  handleLeftAuthor.value = fit.graph + fit.message;
  handleLeftDate.value = handleLeftAuthor.value + fit.author;
  maxAuthor.value = maxDragWidth('author', fit, input);
  maxDate.value = maxDragWidth('date', fit, input);
}

// Width `rebuildColumns()` last ran at: a repeat would double `setColumns()` and let focus restore
// catch a row mid-teardown.
let lastRebuiltWidth = -1;
/** Canvas height last applied: a height-only change needs `resizeCanvas()`, or rows past the old
 * viewport never render. */
let lastResizedHeight = -1;

let lastEmittedGraphWidth = -1;

function emitGraphWidth(): void {
  const px = graphWidth();
  if (px === lastEmittedGraphWidth) return;
  lastEmittedGraphWidth = px;
  emit('graphWidth', px);
}

function rebuildColumns(): void {
  // `resizeCanvas()` before `setColumns()`: the cached canvas width must be current, or columns
  // slide in a frame late.
  grid?.resizeCanvas();
  lastResizedHeight = host.value?.clientHeight ?? -1;
  grid?.setColumns(currentColumns());
  updateHandlePositions();
  lastRebuiltWidth = availableWidth();
  emitGraphWidth();
}

function setColumnWidth(column: keyof ColumnWidths, next: number): void {
  const drawnBefore = graphWidth();
  if (column === 'graph') graphAuto = false;
  const input = fitInput();
  const limit = maxDragWidth(column, fitColumns(input), input);
  const clamped = Math.min(limit, Math.max(minWidthFor(column), Math.round(next)));
  if (widths.value[column] === clamped) {
    if (column === 'graph' && graphWidth() !== drawnBefore) rebuildColumns();
    return;
  }
  widths.value = { ...widths.value, [column]: clamped };
  rebuildColumns();
  emit('update:columnWidths', widths.value);
}

function toggleGroup(displayRow: number): void {
  props.order.toggleGroup(plan().groupKeyAt(displayRow));
  void props.graphView.rebuildOrder();
}

/** Unselected click opens the detail pane, selected toggles it; a collapsed placeholder has no
 * sha, so it expands. */
function handleClick(displayRow: number): void {
  if (displayRow >= plan().length) return; // the plan shrank (refresh, reload) after the row painted
  if (plan().entryAt(displayRow).kind === 'collapsed') {
    toggleGroup(displayRow);
    return;
  }
  const row = plan().storeRowAt(displayRow);
  const wasSelected = props.selection.row.value === row;
  props.selection.select(row);
  pendingFocusRow = displayRow;
  if (wasSelected) emit('toggleDetail');
  else emit('openDetail');
}

/** Click on the inline PR badge opens that PR instead of selecting; returns the PR number when
 * it claimed the click. */
function changeRequestNumberFromClick(event: MouseEvent | undefined): number | undefined {
  const badgeEl =
    event?.target instanceof Element
      ? event.target.closest<HTMLElement>('[data-change-request-number]')
      : null;
  const raw = badgeEl?.dataset.changeRequestNumber;
  return raw !== undefined ? Number(raw) : undefined;
}

/** Right-click selects the row and opens the shared menu at the click point; a ref badge opens
 * the branch menu. */
function handleContextMenu(event: MouseEvent): void {
  event.preventDefault();
  const cell = grid?.getCellFromEvent(event);
  if (!cell || cell.row >= plan().length) return;
  if (plan().entryAt(cell.row).kind === 'collapsed') {
    toggleGroup(cell.row);
    return;
  }
  const row = plan().storeRowAt(cell.row);
  props.selection.select(row);

  const badgeEl =
    event.target instanceof Element ? event.target.closest<HTMLElement>('[data-ref-kind]') : null;
  const refKind = badgeEl?.dataset.refKind;
  const refName = badgeEl?.dataset.refName;
  if (refKind === 'branch' || refKind === 'remoteBranch') {
    if (refName !== undefined) {
      emit('refContextMenu', { kind: refKind, name: refName, x: event.clientX, y: event.clientY });
      return;
    }
  }
  if (refKind === 'stash') {
    emit('stashContextMenu', { row, x: event.clientX, y: event.clientY });
    return;
  }

  emit('contextMenu', { row, x: event.clientX, y: event.clientY });
}

function openMenuFromKeyboard(row: number): void {
  if (!grid) return;
  const container = grid.getContainerNode();
  const displayRow = plan().displayRowOf(row);
  const rowNode = container.querySelector<HTMLElement>(`.slick-row[data-row="${displayRow}"]`);
  const rect = rowNode?.getBoundingClientRect();
  emit('contextMenu', { row, x: rect?.left ?? 0, y: rect?.bottom ?? 0 });
}

function pageSize(): number {
  if (!grid) return 1;
  const { top, bottom } = grid.getViewport();
  return Math.max(1, bottom - top);
}

/** A collapsed placeholder has no sha but takes focus (keyboard users must reach it); only
 * `selection.select` is skipped. */
function moveSelection(displayRow: number): void {
  const length = plan().length;
  if (length === 0) return;
  const clampedDisplay = Math.max(0, Math.min(displayRow, length - 1));
  const entry = plan().entryAt(clampedDisplay);
  pendingFocusRow = clampedDisplay;
  grid?.scrollRowIntoView(clampedDisplay);
  if (entry.kind === 'collapsed') {
    // No `selection.select` means the `selection.row` watch never fires (same-value `select()`
    // no-ops): force the render `applyAccessibility` needs.
    grid?.invalidateRows([clampedDisplay]);
    grid?.render();
    return;
  }
  props.selection.select(entry.storeRow);
}

// Everything `handleKeyDown` needs; `focusedRowIndex` is a getter so a plain `let` is read fresh.
const keyboardDeps: GridKeyboardDeps = {
  plan,
  focusedRowIndex: () => focusedRowIndex,
  selectionRow: props.selection.row,
  moveSelection,
  pageSize,
  toggleGroup,
  openMenuFromKeyboard,
  emit,
};

/** Keyboard model via `grid.onKeyDown` (SlickGrid intercepts `PageUp`/`PageDown`); stops
 * propagation only when it acted, else `Tab` blocks. */
function handleKeyDown(event: KeyboardEvent): boolean {
  return handleGridKeyDown(event, keyboardDeps);
}

let layoutCompleteMarked = false;

// Ancestry signals only set this flag; `nextTick` drains it into one `rebuildAncestry` and one
// render.
let ancestryRebuildPending = false;

function scheduleAncestryRebuild(): void {
  if (ancestryRebuildPending) return;
  ancestryRebuildPending = true;
  void nextTick().then(() => {
    ancestryRebuildPending = false;
    if (props.changeRequests) props.changeRequests.rebuildAncestry(props.graphView.store);
    grid?.invalidateRowHeights();
    grid?.invalidateAllRows();
    grid?.render();
  });
}

function raiseLaneFloor(): void {
  const lanes = props.graphView.laneCount.value;
  if (lanes === 0) return;
  const before = graphWidth();
  laneFloor.value = Math.max(laneFloor.value, graphColumnWidth(lanes));
  if (graphWidth() !== before) rebuildColumns();
}

/** Repaint synchronously on a published plan, so a click or scroll in the same task never meets
 * a stale grid. */
function handlePlanPublished(): void {
  if (!grid) return;
  if (!graphVisible.value) {
    pendingRebuildOnVisible = true;
    return;
  }
  raiseLaneFloor();
  grid.invalidate();
  if (!layoutCompleteMarked && plan().length > 0) {
    layoutCompleteMarked = true;
    performance.mark('kira:layout-complete');
    performance.measure('kira:layout-complete', undefined, 'kira:layout-complete');
  }
  if (props.initialScrollRow !== undefined) applyInitialScrollRow(props.initialScrollRow);
}

function scheduleResize(): void {
  if (resizeRaf !== 0) return;
  resizeRaf = requestAnimationFrame(() => {
    resizeRaf = 0;
    // A v-show host shrinks to 0x0 on hide, but 0x0 also occurs on mount: set `graphVisible`
    // `false` synchronously instead.
    if (!graphVisible.value) return;
    if (availableWidth() === lastRebuiltWidth) {
      const height = host.value?.clientHeight ?? -1;
      if (height === lastResizedHeight) return;
      lastResizedHeight = height;
      grid?.resizeCanvas();
      return;
    }
    grid?.resizeCanvas();
    rebuildColumns();
  });
}

/** Called from `onRendered`: counts, selection, roving focus, accessible names; touches only
 * rows just built. */
function applyAccessibility(range: { startRow: number; endRow: number }): void {
  if (!grid) return;
  const container = grid.getContainerNode();
  const totalRows = plan().length;
  const columns = grid.getColumns();
  container.setAttribute('aria-colcount', String(columns.length));

  const selectedStoreRow = props.selection.row.value;
  const selectedRow = selectedStoreRow >= 0 ? plan().displayRowOf(selectedStoreRow) : -1;
  // No row selected: row 0 is the tab stop into the grid (ARIA grid pattern).
  const from = Math.max(0, range.startRow);
  const to = Math.min(range.endRow, totalRows - 1);
  const rowNodeAt = (row: number): HTMLElement | null =>
    container.querySelector<HTMLElement>(`.slick-row[data-row="${row}"]`);
  // A selected row scrolled out of range or hidden in a collapsed group hands the tab stop to the
  // first rendered row.
  let tabbableRow = Math.max(selectedRow, 0);
  if (tabbableRow < from || tabbableRow > to || rowNodeAt(tabbableRow) === null) {
    tabbableRow = -1;
    for (let row = from; row <= to; row++) {
      if (rowNodeAt(row) !== null) {
        tabbableRow = row;
        break;
      }
    }
  }

  for (let row = from; row <= to; row++) {
    const rowNode = rowNodeAt(row);
    if (!rowNode) continue;

    const isSelected = row === selectedRow;
    rowNode.setAttribute('aria-selected', isSelected ? 'true' : 'false');
    rowNode.tabIndex = row === tabbableRow ? 0 : -1;

    // A placeholder has `aria-expanded="false"` and `aria-label` = its message text; no single
    // commit for `composeRowLabel`.
    const entry = plan().entryAt(row);
    if (entry.kind === 'collapsed') {
      rowNode.setAttribute('aria-expanded', 'false');
      rowNode.setAttribute(
        'aria-label',
        collapsedMessageText(entry.hiddenCount, groupLabelFor(entry.groupIndex)),
      );
    } else {
      rowNode.removeAttribute('aria-expanded');
      const commit = props.graphView.store.commitAt(entry.storeRow);
      const dateText =
        props.dateFormat === 'absolute'
          ? formatAbsoluteUtc(commit.author.timestamp)
          : formatAgeCompact(commit.author.timestamp, Date.now());
      rowNode.setAttribute('aria-label', composeRowLabel(commit, dateText));
    }

    rowNode.querySelector('.kira-cell-graph')?.setAttribute('aria-hidden', 'true');

    // `preventScroll`: a re-appended row sits at the DOM end by `transform`, so a bare `.focus()`
    // scrolls and `cleanupRows()` evicts it.
    const wasPendingFocus = pendingFocusRow === row;
    if (wasPendingFocus) pendingFocusRow = null;
    if (wasPendingFocus) {
      rowNode.focus({ preventScroll: true });
    } else if (row === focusedRowIndex) {
      rowNode.focus({ preventScroll: true });
    }
  }
  if (focusedRowIndex !== null && rowNodeAt(focusedRowIndex) === null) parkFocus();
}

/** A removed row drops focus to `<body>`, out of reach of the grid's key handler. */
function parkFocus(): void {
  if (!grid || document.activeElement !== document.body) return;
  const canvas = grid.getCanvasNode();
  canvas.tabIndex = -1;
  canvas.classList.add('outline-none');
  canvas.focus({ preventScroll: true });
}

/** Applies persisted `initialScrollRow` once; `displayRowOf` `-1` means the plan lags: wait for
 * coverage, or clamp once loading settles. */
function applyInitialScrollRow(row: number): void {
  if (initialScrollApplied || !grid) return;
  const currentPlan = plan();
  if (row >= 0 && row < currentPlan.storeLength) {
    grid.scrollRowIntoView(currentPlan.displayRowOf(row));
    initialScrollApplied = true;
    return;
  }
  // Still streaming: `loading` can read `'idle'` while the plan lags; only `storeLength` reaching
  // `store.rowCount` means no relayout is in flight.
  if (props.graphView.loading.value !== 'idle') return;
  if (currentPlan.storeLength < props.graphView.store.rowCount) return;
  const storeLength = currentPlan.storeLength;
  if (storeLength <= 0) return; // nothing loaded yet, or an empty repo
  const clamped = Math.min(Math.max(row, 0), storeLength - 1);
  grid.scrollRowIntoView(currentPlan.containingDisplayRow(clamped));
  initialScrollApplied = true;
}

useEventListener(host, 'contextmenu', handleContextMenu);
useEventListener(document, 'focusin', handleFocusIn);
useResizeObserver(host, scheduleResize);

onMounted(() => {
  if (!host.value) return;
  tokenReader.watch();

  remeasureDateWidth();
  if (props.initialScrollRow === undefined) {
    // `initialScrollRow` is passed only with persisted state; absent means a first mount, the
    // seed's one case.
    const seeded = Math.max(DEFAULT_COLUMN_WIDTHS.date, measuredDateWidth.value);
    if (seeded !== widths.value.date) widths.value = { ...widths.value, date: seeded };
    graphAuto = true;
  }
  raiseLaneFloor();

  const dataView = createCommitDataView({
    store: props.graphView.store,
    plan,
    isSelected: (row) => props.selection.row.value === row,
    expandedRowHeight: () => rowHeightPx(tokenReader),
    changeRequestsFor: (sha) => props.changeRequests?.changeRequestsHeadedAt(sha),
  });

  const instance = new SlickGrid<CommitRecord>(host.value, dataView, currentColumns(), {
    // Compact is the default; `getItemMetadata` asks for the taller height on decorated rows.
    rowHeight: compactRowHeightPx(tokenReader),
    enableVariableRowHeight: true,
    enableCellNavigation: false, // navigates rows, not cells (see handleKeyDown's doc comment)
    enableColumnReorder: false,
    enableHtmlRendering: false, // formatters return elements; no innerHTML, nothing to sanitize
    showColumnHeader: false,
    enableTextSelectionOnCells: true, // subjects/authors are meant to be selectable text
    explicitInitialization: false,
    minRowBuffer: 3,
    scrollRenderThrottling: 10, // slickgrid 6 defaults to 0 (synchronous); keep the v5 behaviour
  });
  grid = instance;
  // A vertical scrollbar shrinks the viewport content box with no host resize; the viewport
  // observer catches it.
  useResizeObserver(instance.getViewportNode(), scheduleResize);

  // Remove SlickGrid's focus-sink `tabindex="0"` (not `.tabIndex = -1`): axe's
  // `aria-required-children` rejects explicit-tabindex children.
  for (const el of instance.getContainerNode().querySelectorAll<HTMLElement>('[tabindex="0"]')) {
    el.removeAttribute('tabindex');
  }

  instance.onRendered.subscribe((_event, args: OnRenderedEventArgs) => applyAccessibility(args));
  const initialRange = instance.getRenderedRange();
  applyAccessibility({ startRow: initialRange.top, endRow: initialRange.bottom });

  instance.onClick.subscribe((event, args) => {
    const nativeEvent = event.getNativeEvent<MouseEvent>();
    const prNumber = changeRequestNumberFromClick(nativeEvent);
    if (prNumber !== undefined) {
      emit('openChangeRequest', prNumber);
      return;
    }
    handleClick(args.row);
  });
  instance.onScroll.subscribe(() => {
    if (scrollRaf !== 0) return;
    scrollRaf = requestAnimationFrame(() => {
      scrollRaf = 0;
      const top = grid?.getViewport().top;
      if (top !== undefined && top < plan().length) emit('scroll', plan().storeRowAt(top));
    });
  });
  // `stopImmediatePropagation()` only for a key `handleKeyDown` claimed: claiming every key blocked
  // `Tab` once a row held focus.
  instance.onKeyDown.subscribe((event) => {
    const handled = handleKeyDown(event.getNativeEvent<KeyboardEvent>());
    if (handled) event.stopImmediatePropagation();
  });

  // `document`, not `host.value`: focus on a non-row (resize handles) must clear `focusedRowIndex`.

  unsubscribeLayout = props.graphView.onPlanPublished(handlePlanPublished);

  unsubscribeTokens = tokenReader.onChange(() => {
    // A font change can change the date format's width; re-measure so the date column's minimum
    // stays honest.
    remeasureDateWidth();
    if (!grid) return;
    grid.setOptions({ rowHeight: compactRowHeightPx(tokenReader) });
    grid.invalidateRowHeights();
    grid.invalidateAllRows();
    grid.render();
  });

  updateHandlePositions();
  emitGraphWidth();
  // Translate the persisted store row to a display row; `applyInitialScrollRow` defers to the
  // `plan`/`loading` watchers if uncovered.
  if (props.initialScrollRow !== undefined) {
    applyInitialScrollRow(props.initialScrollRow);
  }
  previousSelectedRow = props.selection.row.value;
});

// Plan data arrives through `onPlanPublished`, not a `watch()` on scalars; `SelectionState.row` is
// watched because `selectBySha` after a re-walk changes it from outside.
watch(
  () => props.selection.row.value,
  (row) => {
    if (!grid) return;
    const rows = [previousSelectedRow, row]
      .filter((value) => value >= 0)
      .map((value) => plan().displayRowOf(value))
      .filter((value) => value >= 0);
    if (rows.length > 0) grid.invalidateRows(rows);
    grid.render();
    previousSelectedRow = row;
  },
);
watch(
  () => props.graphView.loadedRows.value,
  () => {
    // Row count crossing the vertical-scrollbar threshold can shrink `availableWidth()` with no
    // host resize.
    scheduleResize();
    // Newly loaded rows can be ancestors of a resolved PR tip; without this they show no badge
    // until `pr.generation` bumps.
    if (props.changeRequests) scheduleAncestryRebuild();
  },
);
// A plan rebuild need not accompany the last chunk (`loading` flips to `'idle'` alone); this lets
// `applyInitialScrollRow` clamp.
watch(
  () => props.graphView.loading.value,
  () => {
    if (props.initialScrollRow !== undefined) applyInitialScrollRow(props.initialScrollRow);
  },
);
watch(
  () => props.graphView.generation.value,
  () => {
    // The grid repaints inside every publish, which accompanies every reset; a bump while
    // backgrounded marks the rebuild owed.
    if (!graphVisible.value) {
      pendingRebuildOnVisible = true;
      return;
    }
    if (props.changeRequests) scheduleAncestryRebuild();
  },
);
// A new `searchGeneration` may change the highlight source, so every formatter re-runs; row count
// is unchanged.
watch(
  () => props.search?.searchGeneration.value,
  () => {
    if (!graphVisible.value) {
      pendingRebuildOnVisible = true;
      return;
    }
    grid?.invalidateAllRows();
    grid?.render();
  },
);
// A PR resolution never changes the row count; it only marks the dirty flag (`resolveBranch` bumps
// `generation` once per response, not per branch).
watch(
  () => props.changeRequests?.generation.value,
  () => {
    if (!graphVisible.value) {
      pendingRebuildOnVisible = true;
      return;
    }
    scheduleAncestryRebuild();
  },
);
// Replays what the watchers deferred while backgrounded; idempotent invalidate/render make the
// union safe.
watch(graphVisible, (visible) => {
  if (!visible || !pendingRebuildOnVisible) return;
  pendingRebuildOnVisible = false;
  if (props.changeRequests) props.changeRequests.rebuildAncestry(props.graphView.store);
  raiseLaneFloor();
  grid?.invalidateRowHeights();
  grid?.invalidateAllRows();
  grid?.updateRowCount();
  grid?.render();
});
// The detail pane changes the column model: full `rebuildColumns()`; `flush: 'post'` reads
// `host.clientWidth` after Vue applies the width.
watch(
  () => props.detailOpen,
  () => rebuildColumns(),
  { flush: 'post' },
);
watch(
  () => props.dateFormat,
  () => {
    grid?.invalidateAllRows();
    grid?.render();
  },
);
onBeforeUnmount(() => {
  if (resizeRaf !== 0) cancelAnimationFrame(resizeRaf);
  if (scrollRaf !== 0) cancelAnimationFrame(scrollRaf);
  unsubscribeLayout?.();
  unsubscribeTokens?.();
  tokenReader.dispose();
  grid?.destroy();
  grid = undefined;
});

/** Resolves the selected sha after a refresh re-walk: expands a hidden row's group first; bails
 * on a stale-plan row (`>= storeLength`) around the await. */
async function scrollToRow(row: number): Promise<void> {
  if (row < 0 || row >= plan().storeLength) return;
  if (plan().displayRowOf(row) < 0) {
    const key = plan().groupKeyAt(plan().containingDisplayRow(row));
    props.order.toggleGroup(key);
    await props.graphView.rebuildOrder();
    if (row >= plan().storeLength) return;
  }
  const displayRow = plan().displayRowOf(row);
  if (displayRow < 0) return;
  grid?.scrollRowIntoView(displayRow);
}

/** Auto-refresh restore: pins `row` to the viewport top, beating `scrollRowIntoView`; uncovered
 * rows use the nearest group, else bail. */
function scrollToTopRow(row: number): void {
  if (!grid || row < 0 || row >= plan().storeLength) return;
  const displayRow = plan().displayRowOf(row);
  grid.scrollRowToTop(displayRow >= 0 ? displayRow : plan().containingDisplayRow(row));
}

function getViewportTop(): number | undefined {
  const top = grid?.getViewport().top;
  return top === undefined || top >= plan().length ? undefined : plan().storeRowAt(top);
}

/** A second `Escape` in `SearchBox.vue` refocuses the grid; a same-value `select` no-ops, so
 * invalidate and render to run `applyAccessibility`. */
function focusGrid(): void {
  if (!grid || plan().length === 0) return;
  const selectedStoreRow = props.selection.row.value;
  const selectedDisplayRow = selectedStoreRow >= 0 ? plan().displayRowOf(selectedStoreRow) : -1;
  const row = Math.max(selectedDisplayRow, 0);
  grid.scrollRowIntoView(row);
  pendingFocusRow = row;
  grid.invalidateRows([row]);
  grid.render();
}

defineExpose({ scrollToRow, focusGrid, scrollToTopRow, getViewportTop });
</script>

<template>
  <div
    class="kira-commit-grid relative h-full w-full min-h-graph-row-compact overflow-hidden text-graph-md text-fg font-ui"
    data-testid="commit-grid"
  >
    <!-- `init()` wipes SlickGrid's container, so `host` is its exclusive DOM; resize handles are
         absolutely positioned siblings. -->
    <div data-testid="grid-host" ref="host" class="h-full w-full"></div>
    <!-- Ref and PR badges (`refBadges.ts`) write `data-kira-tip` on plain DOM built outside Vue;
         one hoisted trigger beside `host` covers every badge. -->
    <AttributeTooltip :container="host" />
    <!-- Off-screen probe with `.kira-cell-date`'s font rules, so `remeasureDateWidth` can read a
         computed `font` shorthand. -->
    <span
      ref="dateWidthProbe"
      class="kira-cell-date tabular-nums absolute invisible pointer-events-none whitespace-nowrap"
      aria-hidden="true"
    ></span>
    <ResizeHandle
      class="absolute inset-y-0 -ml-px z-2"
      :style="{ left: `${handleLeftGraph}px` }"
      :label="t('git.grid.resizeGraph.label')"
      :size="effectiveWidths.graph"
      :min="minWidthFor('graph')"
      :max="maxGraph"
      @live="(w) => setColumnWidth('graph', w)"
    />
    <ResizeHandle
      v-if="!detailOpen"
      class="absolute inset-y-0 -ml-px z-2"
      :style="{ left: `${handleLeftAuthor}px` }"
      :label="t('git.grid.resizeAuthor.label')"
      direction="reverse"
      :size="effectiveWidths.author"
      :min="MIN_COLUMN_WIDTH"
      :max="maxAuthor"
      @live="(w) => setColumnWidth('author', w)"
    />
    <ResizeHandle
      v-if="!detailOpen"
      class="absolute inset-y-0 -ml-px z-2"
      :style="{ left: `${handleLeftDate}px` }"
      :label="t('git.grid.resizeDate.label')"
      direction="reverse"
      :size="effectiveWidths.date"
      :min="minWidthFor('date')"
      :max="maxDate"
      @live="(w) => setColumnWidth('date', w)"
    />
  </div>
</template>
