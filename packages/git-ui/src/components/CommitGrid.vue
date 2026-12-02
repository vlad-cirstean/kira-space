<script setup lang="ts">
/**
 * The SlickGrid host: a single `<div ref="host">`; every column, row and cell exists because
 * SlickGrid put it there, never because a Vue `v-for` iterated the commit set. Below the template:
 * `onMounted` construction, `onBeforeUnmount` teardown, and the wires between
 * `GraphViewState`/`SelectionState` and the grid instance.
 *
 * The grid (`grid`) is a plain `markRaw`'d variable, not a `ref()`: Vue's reactivity proxy would
 * wrap every DOM node the grid owns.
 *
 * Selection is `SelectionState`, not SlickGrid's `RowSelectionModel` (multi-select and cell ranges
 * this app does not want). `getItemMetadata`'s `cssClasses` (`columns.ts`) paints a selected row;
 * a selection change invalidates exactly the two affected rows (`#watchSelection`).
 */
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
  /** The collapse/expand half of the grouped layout: `handleClick`'s placeholder branch and
   *  `scrollToRow`'s auto-expand call `toggleGroup` on this, then `graphView.rebuildOrder()`.
   *  Required (unlike `search`/`pr`): every mount threads the same `GraphOrderState` `App.vue`
   *  gives `graphView`. */
  order: GraphOrderState;
  selection: SelectionState;
  columnWidths: ColumnWidths;
  dateFormat: DateFormat;
  /** A persisted scroll target (`viewState.scrollRow`), applied once after the first paint. Absent
   *  on a first-ever mount. */
  initialScrollRow?: number;
  /** The message column's highlight source; optional, defaulting to plain subjects (see
   *  `columns.ts`'s `MessageSearchContext`). */
  search?: SearchState;
  /** The graph indicator's PR source; optional, defaulting to a badge-free message column. */
  changeRequests?: ChangeRequestState;
  /** The detail pane's open state, from `App.vue`'s `detailOpen`. `true` drops `author`/`date` to
   *  `compact: true` (`columns.ts`) and reflows their width into `message`; the pane already shows
   *  what they show. */
  detailOpen: boolean;
}>();

const emit = defineEmits<{
  (e: 'update:columnWidths', widths: ColumnWidths): void;
  /** Drawn graph column width, for the uncommitted strip's matching cell. Not persisted. */
  (e: 'graphWidth', px: number): void;
  /** The top loaded row currently in view — what `viewState.scrollRow` should hold (a row
   *  index, not a pixel offset: it survives a re-walk, a pixel offset does not). */
  (e: 'scroll', row: number): void;
  /** A selected row was clicked again, or `Enter`: toggle the detail pane (App.vue owns its state). */
  (e: 'toggleDetail'): void;
  /** An unselected row's first click: opens the detail pane, never closes it. */
  (e: 'openDetail'): void;
  /** `Esc`: close the detail pane unconditionally. */
  (e: 'closeDetail'): void;
  /** `F5` while this grid has focus. */
  (e: 'refresh'): void;
  /** A right-click, `Shift+F10` or the Menu key on a row. `App.vue` owns the menu
   *  (`useSectionMenu`); this only reports which row and where, like `scroll`/`toggleDetail`. */
  (e: 'contextMenu', detail: { row: number; x: number; y: number }): void;
  /** A right-click on a ref badge (`refBadges.ts`'s `data-ref-kind`/`data-ref-name`): `App.vue`
   *  opens the branch-scoped menu. The row is still selected; fires *instead of* `contextMenu`. */
  (
    e: 'refContextMenu',
    detail: { kind: 'branch' | 'remoteBranch'; name: string; x: number; y: number },
  ): void;
  /** The stash counterpart of `refContextMenu` (`refKind: "stash"`). A row index, not a parsed
   *  `stash@{N}`/sha: the row is the stash commit, so `App.vue` reads both from the store. */
  (e: 'stashContextMenu', detail: { row: number; x: number; y: number }): void;
  /** A click on the inline PR badge (`data-change-request-number`), reported as a PR number
   *  (report, don't act, like the menu events). Never fires alongside `openDetail`/`toggleDetail`:
   *  `handleClick`'s hit-test returns first. */
  (e: 'openChangeRequest', number: number): void;
}>();

const MIN_COLUMN_WIDTH = 40;
const MIN_MESSAGE_WIDTH = 120;
// G21 D6b: mirrors `.slick-cell`'s own horizontal padding (`px-2` on `.slick-cell` in git.css, 8px) — one
// side; `measureAbsoluteDateWidth`'s own caller doubles it for both sides of the cell.
const CELL_PADDING_PX = 8;

const host = ref<HTMLDivElement | null>(null);
const dateWidthProbe = ref<HTMLSpanElement | null>(null);
let grid: SlickGrid<CommitRecord> | undefined;
const tokenReader = new TokenReader();

// The graph column never sits below its drag minimum; the row SVG clips lanes past the column's
// right edge, so a narrower persisted width hides every lane.
const widths = ref<ColumnWidths>({
  ...props.columnWidths,
  graph: Math.max(MIN_COLUMN_WIDTH, props.columnWidths.graph),
});
// Grow-only high-water of the lanes' width for this mount (0 until the first lane-aware layout; a
// repo switch remounts). The column never renders below it, so no drawn node clips. `graphAuto`: a
// first-ever mount tracks the floor, even below the stored width, until the user drags the handle.
const laneFloor = ref(0);
let graphAuto = false;

/** The pixel width the absolute date format needs at the current font/zoom; `0` until the probe
 *  resolves (synchronous in practice). Seeds a first-ever mount and is the date column's minimum
 *  drag width (`minWidthFor`), replacing the global `MIN_COLUMN_WIDTH` for that column. */
const measuredDateWidth = ref(0);

function remeasureDateWidth(): void {
  const probe = dateWidthProbe.value;
  if (!probe) return;
  const font = getComputedStyle(probe).font;
  measuredDateWidth.value = Math.ceil(measureAbsoluteDateWidth(font) + 2 * CELL_PADDING_PX);
}

/** Every column but `date` keeps the global floor; `date`'s measured minimum (once known) replaces
 *  it, and `Math.max` falls back to the global floor while it is `0`. */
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

/** SlickGrid rows (`instance.onClick`, `getViewport()`, `data-row`) are *display* rows;
 *  `props.selection.row`/`viewState.scrollRow`/`scrollToRow`/`scrollToTopRow` stay *store* rows
 *  (identical positions for a caller with no `GraphOrderState`). An accessor, so a plan rebuild
 *  only invalidates the grid (the `plan` watcher), never rebuilds the component. */
function plan(): RowPlan {
  return props.graphView.plan.value;
}

// Built once per mounted grid; closes over this instance's LayoutStore/CommitStore (props.graphView
// is stable for one CommitGrid; a repo switch remounts) and per-row height accessors (decorated
// rows are taller; the fallback only covers a call racing construction). The node sits
// `compactRowHeight / 2` above the row bottom, on the subject line.
const graphFormatter = createGraphFormatter(
  props.graphView.layout,
  props.graphView.store,
  plan,
  () => props.graphView.layoutCurrent,
  (row) => grid?.getRowHeight(row) ?? compactRowHeightPx(tokenReader),
  () => compactRowHeightPx(tokenReader),
  graphWidth,
);

// Positions of the two drag handles (message|author, author|date), recomputed when the widths
// behind them change (`updateHandlePositions`).
const handleLeftAuthor = ref(0);
const handleLeftDate = ref(0);
// graph|message renders in compact mode too (compact drops author/date but keeps the graph
// column), so it has no `!detailOpen` gate.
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
// `initialScrollRow` applies once: set when a plan covers it (or, once loading settles with the row
// uncovered, clamped to the nearest valid row). See `applyInitialScrollRow`.
let initialScrollApplied = false;

// `false` while a kept-mounted host is hidden (RepoGraphView.vue's `active` prop, via main.ts's
// `setVisible`). The four generation watchers skip their rebuild while hidden and mark one owed;
// the catch-up watch replays it once, combined, on becoming visible.
const graphVisible = useGraphVisible();
let pendingRebuildOnVisible = false;

// The row a click or keyboard move just selected, so the accessibility pass can move DOM focus onto
// it when it next renders (selection scrolls into view first, focuses second). Never set for a
// selection changed by something else (e.g. App.vue re-resolving by sha after a refresh): those
// must not steal focus.
let pendingFocusRow: number | null = null;

// The row that genuinely holds DOM focus, independent of `pendingFocusRow`. A row's DOM node is
// recreated by any `invalidateRows`/`render()` touching it, including `handlePlanPublished`
// (layout worker chunks, async to selection). While the worker still delivers chunks, one can touch
// the row the user just tabbed onto, recreating its node after `applyAccessibility` focused it; the
// browser then reverts focus to `<body>` (a removal fires no `focusin`). `pendingFocusRow` is
// consumed by the first render after a selection change and cannot catch that. `focusedRowIndex`
// persists, is refreshed by every genuine `focusin` (`handleFocusIn`) and cleared only when focus
// lands on a non-row. `applyAccessibility` re-focuses it on every render that recreates it. A row's
// own div is its only focusable element.
let focusedRowIndex: number | null = null;

function handleFocusIn(event: FocusEvent): void {
  const target = event.target;
  if (!(target instanceof HTMLElement)) return;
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

/** `undefined` when there is nothing to highlight: no `search` prop, an empty/invalid query, or
 *  `scope: "refs"` (its field list never includes `subject`). Re-read per render by `columns.ts`'s
 *  `messageFormatter`, so a pattern change only needs a re-render (the `search.searchGeneration`
 *  watcher), not a column rebuild. */
function searchPattern(): RegExp | undefined {
  const search = props.search;
  if (search === undefined || search.scope.value === 'refs') return undefined;
  const compiled = search.compiled.value;
  return compiled.kind === 'ok' ? compiled.pattern : undefined;
}

/** Turns a `RowPlanEntry.groupIndex` into the branch name for a placeholder's "N more commits on X"
 *  text and `aria-label`; `RowPlan.groupKeyAt` only exposes the raw key. `undefined` for the
 *  synthetic `other` group (index `order.tips.length`, no `TipRef`). */
function groupLabelFor(groupIndex: number): string | undefined {
  return props.order.tips[groupIndex]?.label;
}

/** The width the column model must sum to: SlickGrid's viewport content box, not the host's.
 *  `clientWidth` excludes the vertical scrollbar gutter; `host.clientWidth` does not, and the
 *  difference is a permanent horizontal scrollbar (`getCanvasWidth()` sums the column widths, so
 *  `.grid-canvas` is wider than the viewport by that gutter, plus up to 1px of rounding). Floored to
 *  match the canvas's whole-pixel sizing. `host` is the fallback for the one call before the grid
 *  exists. */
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
      // `undefined` (not an empty array) is "nothing resolved yet" vs "resolved, no PR"; both
      // render nothing. Badge only the commit a PR's head points at; the detail pane keeps the
      // ancestry answer.
      changeRequestsFor: (sha) => props.changeRequests?.changeRequestsHeadedAt(sha),
    },
    { compact: props.detailOpen },
    { plan, labelFor: groupLabelFor },
  );
}

function updateHandlePositions(): void {
  // graph|message renders in compact mode too; author/date handles stay gated.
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

// The width `rebuildColumns()` last ran against (`-1` until the first call). `scheduleResize`
// skips a rebuild that would repeat one another caller (usually the `detailOpen` watcher) already
// did at the same width. Without it, closing the detail pane triggered two full `setColumns()`
// passes (the watcher's synchronous one at the final width, and a redundant one a frame later from
// the ResizeObserver), each tearing down and recreating every row's DOM (`invalidateAllRows()`);
// under load that widens the window where a test or `applyAccessibility`'s focus restore catches a
// row mid-teardown with a stale zero-width cell. Uses `availableWidth()`, not `host.clientWidth`.
let lastRebuiltWidth = -1;
/** The host height SlickGrid's canvas was last sized to: a height-only change (a toolbar row
 *  unmounting below the grid) needs `resizeCanvas()`, or rows past the old viewport never render. */
let lastResizedHeight = -1;

let lastEmittedGraphWidth = -1;

function emitGraphWidth(): void {
  const px = graphWidth();
  if (px === lastEmittedGraphWidth) return;
  lastEmittedGraphWidth = px;
  emit('graphWidth', px);
}

function rebuildColumns(): void {
  // resizeCanvas() BEFORE setColumns(): SlickGrid's cached canvas width must reflect the host's
  // current size before the new column offsets are written, or columns lay out against a stale
  // width (setColumns alone at the pane-open width, then a ResizeObserver rebuild a frame later,
  // read as columns sliding into place).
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
    // Leaving auto mode changes the drawn width (lane floor to stored) with no stored change.
    if (column === 'graph' && graphWidth() !== drawnBefore) rebuildColumns();
    return;
  }
  widths.value = { ...widths.value, [column]: clamped };
  rebuildColumns();
  emit('update:columnWidths', widths.value);
}

/** A placeholder's click/Enter/Space activation: expands its group (session-only,
 *  `GraphOrderState.toggleGroup`) and rebuilds the plan like `App.vue`'s tips watcher
 *  (fire-and-forget; the `plan` watcher picks up the result). `scrollToRow`'s auto-expand calls it
 *  too. */
function toggleGroup(displayRow: number): void {
  props.order.toggleGroup(plan().groupKeyAt(displayRow));
  void props.graphView.rebuildOrder();
}

/** A click on an unselected row opens the detail pane on the FIRST click; clicking the selected row
 *  toggles it closed (the only mouse-only way to close it, agreeing with `Esc` and the
 *  narrow-breakpoint drawer). A collapsed placeholder is never "selected" (no sha): a click expands
 *  its group, never reaching `selection.select` or the detail-pane emits. */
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

/** A click on the inline PR badge (`data-change-request-number`, a real `<button>`) opens that PR
 *  instead of selecting the row, the same hit-test-ahead shape as `handleContextMenu`'s
 *  `data-ref-kind` check. Returns the PR number when it claimed the click, `undefined` to fall
 *  through to `handleClick`. */
function changeRequestNumberFromClick(event: MouseEvent | undefined): number | undefined {
  const badgeEl =
    event?.target instanceof Element
      ? event.target.closest<HTMLElement>('[data-change-request-number]')
      : null;
  const raw = badgeEl?.dataset.changeRequestNumber;
  return raw !== undefined ? Number(raw) : undefined;
}

/** Right-click selects the row first, then opens the shared context menu at the click point (the
 *  native menu is suppressed). A click on a ref badge (`data-ref-kind`) opens the branch-scoped
 *  menu instead; the row is still selected. A click beside a badge falls through to the commit
 *  menu. */
function handleContextMenu(event: MouseEvent): void {
  event.preventDefault();
  const cell = grid?.getCellFromEvent(event);
  if (!cell || cell.row >= plan().length) return;
  // A collapsed row is never "selected", right-click included: its store row is a hidden
  // (contracted) one, so selecting it and opening a commit menu would be wrong.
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

/** `Shift+F10`/Menu key: the same menu as `handleContextMenu`, anchored to the selected row's
 *  bounding rect. `row` (parameter and emit) is a *store* row, per `contextMenu`'s contract; only
 *  the DOM lookup needs the display row `data-row` is keyed by. */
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

/** `displayRow` walks display rows: arrow/Home/End/Page nav moves one row on screen, not one store
 *  row (they differ after grouping and collapse). A collapsed placeholder is never selected (no sha)
 *  but navigation still lands *focus* on it (a keyboard user must reach it to `Enter`/`Space`), so
 *  `pendingFocusRow` and the scroll still happen; only `selection.select` is skipped. */
function moveSelection(displayRow: number): void {
  const length = plan().length;
  if (length === 0) return;
  const clampedDisplay = Math.max(0, Math.min(displayRow, length - 1));
  const entry = plan().entryAt(clampedDisplay);
  pendingFocusRow = clampedDisplay;
  grid?.scrollRowIntoView(clampedDisplay);
  if (entry.kind === 'collapsed') {
    // No `selection.select` means the `selection.row` watch never fires (as `focusGrid`: a
    // same-value `select()` is a no-op): force the render `applyAccessibility` needs.
    grid?.invalidateRows([clampedDisplay]);
    grid?.render();
    return;
  }
  props.selection.select(entry.storeRow);
}

// Everything `handleKeyDown`'s branches need, built once (function declarations are hoisted);
// `focusedRowIndex` is a getter since it is a plain `let` that must be read fresh.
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

/**
 * The keyboard model, wired through `grid.onKeyDown` (not a `host` DOM listener): SlickGrid's
 * `handleKeyDown` is bound to its focus sink *and* the canvas every row lives in (so it also runs
 * when a row holds focus). It intercepts `PageUp`/`PageDown` unconditionally (`handled = true`,
 * `stopPropagation()`), so those never reach a `host` listener; `enableCellNavigation: false`
 * spares every other key its switch would claim, `Tab`/`Shift+Tab` included.
 *
 * Returns whether it acted on the key: the subscription calls `event.stopImmediatePropagation()`
 * only then. SlickGrid calls `preventDefault()` whenever `handled` ends up `true`, so claiming an
 * unhandled key would block the browser default (`Tab` leaving the grid, most of all). The
 * branches live in gridKeyboard.ts's `handleGridKeyDown`.
 */
function handleKeyDown(event: KeyboardEvent): boolean {
  return handleGridKeyDown(event, keyboardDeps);
}

// `kira:layout-complete` fires once, the first time a `LayoutChunk` is applied and re-rendered.
let layoutCompleteMarked = false;

// Every ancestry-affecting signal (`pr.generation`, the graph window growing/resetting via
// `graphView.loadedRows`/`generation`) only sets this flag; `nextTick` drains it into one
// `rebuildAncestry` plus one grid invalidate/render per tick, however many signals fired. Running
// per signal skipped the rebuild on window growth (desync) or ran N rebuilds for N branches in one
// burst.
let ancestryRebuildPending = false;

function scheduleAncestryRebuild(): void {
  if (ancestryRebuildPending) return;
  ancestryRebuildPending = true;
  void nextTick().then(() => {
    ancestryRebuildPending = false;
    // Rebuilds the ancestry derivation the detail pane's `changeRequestForCommit` reads.
    if (props.changeRequests) props.changeRequests.rebuildAncestry(props.graphView.store);
    // A PR resolution can flip a row's height (`rowHasBadges` reads `changeRequestsFor`); rebuild the index.
    grid?.invalidateRowHeights();
    grid?.invalidateAllRows();
    grid?.render();
  });
}

/** Raises the lane floor as later chunks and pages raise `laneCount`. Never emitted or persisted:
 *  only a user drag writes a width. */
function raiseLaneFloor(): void {
  const lanes = props.graphView.laneCount.value;
  if (lanes === 0) return;
  const before = graphWidth();
  laneFloor.value = Math.max(laneFloor.value, graphColumnWidth(lanes));
  if (graphWidth() !== before) rebuildColumns();
}

/** `GraphViewState` published a plan with its layout, synchronously: the grid repaints here, so a
 *  click or scroll in the same task never meets a grid sized for the previous plan.
 *  `raiseLaneFloor` widens the graph column if the lanes need it; `invalidate()` takes the new row
 *  count, row-height index and every rendered row, since a grouped plan can move any display row. */
function handlePlanPublished(): void {
  if (!grid) return;
  // Backgrounded: a hidden grid takes no input; the catch-up watch below replays the repaint.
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
    // A kept-mounted host (RepoGraphView.vue, v-show) shrinks to 0x0 on hide, and the
    // ResizeObserver fires for that too; without a guard `resizeCanvas()`/`rebuildColumns()` would
    // lay out a grid nobody sees. Inferring "hidden" from a 0x0 read also matched a transient 0x0
    // during initial mount (layout unsettled when the rAF ran), and the observer never fires again
    // once the host settles unchanged, leaving the columns unlaid. `graphVisible` is the real
    // signal: `RepoGraphView.vue`'s `active` watch sets it `false` synchronously, before the 0x0
    // resize reaches this callback (`graphVisibility.ts`), and it stays `true` through every plain
    // mount/resize.
    if (!graphVisible.value) return;
    // Skip a rebuild that would repeat one already done at this width (see `lastRebuiltWidth`).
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

/**
 * Called from `onRendered({startRow, endRow})` for the rows in that range: counts, selection,
 * roving focus and each row's composed accessible name, from state this component holds. Cheap: it
 * touches only rows SlickGrid just built, never the whole history. Rendered-row lookups go through
 * `grid.getContainerNode()` (the same element as `host.value`) so it only touches DOM the library
 * rendered.
 */
function applyAccessibility(range: { startRow: number; endRow: number }): void {
  if (!grid) return;
  const container = grid.getContainerNode();
  const totalRows = plan().length;
  const columns = grid.getColumns();
  container.setAttribute('aria-colcount', String(columns.length));

  // `props.selection.row` is a store row; every `row` here is a display row (`data-row`, `range`):
  // translated once, not per row.
  const selectedStoreRow = props.selection.row.value;
  const selectedRow = selectedStoreRow >= 0 ? plan().displayRowOf(selectedStoreRow) : -1;
  // No row selected yet: row 0, if it exists, is the one tab stop into the grid (the ARIA grid
  // pattern); a plain `Tab` must land somewhere once `_focusSink`/`_focusSink2` leave the tab order.
  const from = Math.max(0, range.startRow);
  const to = Math.min(range.endRow, totalRows - 1);
  const rowNodeAt = (row: number): HTMLElement | null =>
    container.querySelector<HTMLElement>(`.slick-row[data-row="${row}"]`);
  // When that row is scrolled out of the rendered range (or hidden in a collapsed group), the
  // first rendered row takes the tab stop instead, so a keyboard user can always reach the grid.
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

    // A placeholder has `aria-expanded="false"` and `aria-label` = the message text; it has no
    // single commit to read `composeRowLabel` from (`store.commitAt` reads only its first
    // contracted row, a shape for `getItem`).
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

    // The graph column carries nothing the row's aria-label does not (§7.9): lane colour is
    // decorative, and HEAD/stash/branch-vs-tag are named in the label.
    rowNode.querySelector('.kira-cell-graph')?.setAttribute('aria-hidden', 'true');

    // Focus a *new* node when the row was just selected (`pendingFocusRow`, the row div itself) or
    // is the row the user was on (`focusedRowIndex`) and this render recreated its node.
    // `{ preventScroll: true }` is load-bearing: a re-appended row goes to the *end* of its DOM
    // sibling list and is only visually placed by `transform: translateY(...)`. A bare `.focus()`
    // triggers an implicit scroll-into-view that uses the row's untransformed *layout* position
    // (seen via a `Node.prototype.removeChild` trace), scrolling to wherever the row landed in raw
    // DOM order. That fires SlickGrid's `handleScroll`, whose `cleanupRows()` against the wrong
    // scroll position evicts the row just focused: on `hugeRepo`-sized scenarios no later
    // `onRendered` recovers it and focus strands on `<body>`. `moveSelection`'s
    // `grid.scrollRowIntoView` already scrolled correctly before this runs.
    const wasPendingFocus = pendingFocusRow === row;
    if (wasPendingFocus) pendingFocusRow = null;
    if (wasPendingFocus) {
      rowNode.focus({ preventScroll: true });
    } else if (row === focusedRowIndex) {
      rowNode.focus({ preventScroll: true });
    }
  }
}

/** `initialScrollRow` is a persisted *store* row (`viewState.scrollRow`), applied once after mount,
 *  but the plan can lag it: a cold boot mounts before the first chunk lands (`plan()` still
 *  `identityRowPlan(0)`), and a restart-at-zero refresh can leave a stale plan over the old, larger
 *  history. `displayRowOf` returns `-1` for "not covered"; this waits for a plan that covers the
 *  row or, once loading settles with it still uncovered, clamps to the last existing row. Called
 *  at mount, then from the `plan`/`loading` watchers until it succeeds. */
function applyInitialScrollRow(row: number): void {
  if (initialScrollApplied || !grid) return;
  const currentPlan = plan();
  if (row >= 0 && row < currentPlan.storeLength) {
    grid.scrollRowIntoView(currentPlan.displayRowOf(row));
    initialScrollApplied = true;
    return;
  }
  // Still streaming: more rows may yet cover `row`, so do not clamp early. Both signals are
  // required: `loading` covers the fetch, but `#applyChunk` (`graphView.ts`) folds a chunk into the
  // store and returns without awaiting its relayout, so `loading` can read `'idle'` while the plan
  // is behind. Only `storeLength` reaching `store.rowCount` means no relayout is in flight.
  if (props.graphView.loading.value !== 'idle') return;
  if (currentPlan.storeLength < props.graphView.store.rowCount) return;
  const storeLength = currentPlan.storeLength;
  if (storeLength <= 0) return; // nothing loaded at all yet (or an empty repo) — nothing to clamp to.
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

  // G21 D6b: measured before the grid's first column build, so a first-ever mount's seed is
  // right from the very first paint rather than only after a later rebuild.
  remeasureDateWidth();
  if (props.initialScrollRow === undefined) {
    // `initialScrollRow` is passed only when `App.vue` found persisted state, so absent means a
    // first-ever mount, the one case the seed is for. A persisted width (even one equal to
    // `DEFAULT_COLUMN_WIDTHS.date`) is never overridden.
    const seeded = Math.max(DEFAULT_COLUMN_WIDTHS.date, measuredDateWidth.value);
    if (seeded !== widths.value.date) widths.value = { ...widths.value, date: seeded };
    graphAuto = true;
  }
  raiseLaneFloor();

  const dataView = createCommitDataView({
    store: props.graphView.store,
    plan,
    // `row` here is already a store row — `rowMetadata` (columns.ts) translates the incoming
    // display row before calling this.
    isSelected: (row) => props.selection.row.value === row,
    // A row with a ref/PR badge gets the taller height (`rowHasBadges`, columns.ts).
    expandedRowHeight: () => rowHeightPx(tokenReader),
    changeRequestsFor: (sha) => props.changeRequests?.changeRequestsHeadedAt(sha),
  });

  const instance = new SlickGrid<CommitRecord>(host.value, dataView, currentColumns(), {
    // Compact height is the default; `getItemMetadata` asks for the taller one on decorated rows.
    rowHeight: compactRowHeightPx(tokenReader), // §6.1 — never a literal in this file
    enableVariableRowHeight: true,
    enableCellNavigation: false, // §6.6 navigates rows, not cells (see handleKeyDown's doc comment)
    enableColumnReorder: false, // §6.2: resizable, not reorderable
    enableHtmlRendering: false, // formatters return elements; no innerHTML, nothing to sanitize
    showColumnHeader: false, // §6.1 — the workbench list this mirrors has no header row
    enableTextSelectionOnCells: true, // subjects/authors are meant to be selectable text
    explicitInitialization: false, // the constructor rendering immediately is what we want here
    minRowBuffer: 3, // render-ahead buffer above/below the viewport, not the whole history
    scrollRenderThrottling: 10, // slickgrid 6 defaults to 0 (synchronous); keep the v5 behaviour
  });
  grid = instance;
  // The vertical scrollbar appearing (history streaming past the viewport height) shrinks the
  // viewport's content box with no host resize; observing it catches that either way.
  useResizeObserver(instance.getViewportNode(), scheduleResize);

  // SlickGrid's `_focusSink`/`_focusSink2` (invisible fixed divs its keyboard handling binds to)
  // are created with a literal `tabindex="0"` (slickgrid 6 `initialize()`, confirmed against the
  // source; the `.d.ts` types them `protected`). The row-level roving `tabindex` that
  // `applyAccessibility` maintains is the real tab stop; this sweep removes the structural ones,
  // once after construction and before any row has a `tabindex`. A script `.focus()` still reaches
  // them, but this grid never calls `grid.focus()`. Remove the attribute (not `.tabIndex = -1`,
  // which leaves `tabindex="-1"`): axe's `aria-required-children` check for `role="grid"` treats
  // any child with an explicit `tabindex` as non-transparent, which these wrapper divs are not.
  for (const el of instance.getContainerNode().querySelectorAll<HTMLElement>('[tabindex="0"]')) {
    el.removeAttribute('tabindex');
  }

  instance.onRendered.subscribe((_event, args: OnRenderedEventArgs) => applyAccessibility(args));
  // The constructor already rendered once (`explicitInitialization: false`), before this
  // subscription; `onRendered` is not replayed, so apply the accessibility attributes explicitly.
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
      // `scroll`'s own contract (`viewState.scrollRow`) is a store row — `getViewport().top` is
      // SlickGrid's own display row.
      const top = grid?.getViewport().top;
      if (top !== undefined && top < plan().length) emit('scroll', plan().storeRowAt(top));
    });
  });
  // `stopImmediatePropagation()` only for a key `handleKeyDown` claimed. Claiming every key
  // blocked `Tab`: SlickGrid calls `e.preventDefault()` whenever `handled` ends up `true`, so an
  // unconditional claim blocked the browser's `Tab` focus navigation once a row (not the inert
  // `_focusSink`) held focus: a keyboard trap.
  instance.onKeyDown.subscribe((event) => {
    const handled = handleKeyDown(event.getNativeEvent<KeyboardEvent>());
    if (handled) event.stopImmediatePropagation();
  });

  // `document`, not `host.value`: `focusedRowIndex` must see focus land anywhere that is not a row,
  // including the resize handles (siblings of `host`) and every other focusable in the panel.

  unsubscribeLayout = props.graphView.onPlanPublished(handlePlanPublished);

  unsubscribeTokens = tokenReader.onChange(() => {
    // A font-size/family change (tracked beside row-height, readTokens.ts) can change the absolute
    // date format's width; re-measure so the date column's minimum drag width stays honest. A
    // user-narrowed relative-format column keeps its width (`.kira-cell-date`'s ellipsis covers it).
    remeasureDateWidth();
    if (!grid) return;
    grid.setOptions({ rowHeight: compactRowHeightPx(tokenReader) });
    // Token change alters heights without a row-count change; rebuild the index.
    grid.invalidateRowHeights();
    grid.invalidateAllRows();
    grid.render();
  });

  updateHandlePositions();
  emitGraphWidth();
  // `initialScrollRow` is a persisted store row: translate to this plan's display row.
  // `applyInitialScrollRow` defers to the `plan`/`loading` watchers if the plan does not cover it.
  if (props.initialScrollRow !== undefined) {
    applyInitialScrollRow(props.initialScrollRow);
  }
  previousSelectedRow = props.selection.row.value;
});

// `GraphViewState` data changes arrive through `onPlanPublished` (registered in `onMounted`), not a
// `watch()` on its scalars: one path for "new rows landed". `SelectionState.row` is watched here
// because it can change from outside (`selectBySha` re-resolving after a refresh's re-walk), so it
// needs its own always-on two-row invalidation.
watch(
  () => props.selection.row.value,
  (row) => {
    if (!grid) return;
    // `invalidateRows` takes SlickGrid's own display rows — `previousSelectedRow`/`row` are both
    // store rows (matching `SelectionState`'s own coordinate system), translated here.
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
    // The row count crossing the "needs a vertical scrollbar" threshold is the one thing that can
    // shrink `availableWidth()` with no host resize and no detailOpen toggle. Without this, a
    // history streaming past it keeps column widths computed at the pre-scrollbar width.
    // `scheduleResize` dedupes against `lastRebuiltWidth`.
    scheduleResize();
    // Newly loaded rows (`graph.loadMore`) can be ancestors of an already-resolved PR tip; without
    // this they show no badge until `pr.generation` bumps again. No-op via
    // `scheduleAncestryRebuild`'s guard with no `pr` source.
    if (props.changeRequests) scheduleAncestryRebuild();
  },
);
// A plan rebuild does not necessarily accompany the LAST chunk (`loading` flips to `'idle'` with no
// further plan change); this lets `applyInitialScrollRow` clamp a genuinely uncovered row once
// loading settles.
watch(
  () => props.graphView.loading.value,
  () => {
    if (props.initialScrollRow !== undefined) applyInitialScrollRow(props.initialScrollRow);
  },
);
watch(
  () => props.graphView.generation.value,
  () => {
    // The grid repaints inside every publish (`handlePlanPublished`), which accompanies every
    // reset. A generation bump while backgrounded marks the rebuild owed; the catch-up watch
    // replays it on reactivate.
    if (!graphVisible.value) {
      pendingRebuildOnVisible = true;
      return;
    }
    // A restart-at-row-0 re-walk is the other shape of "the loaded window changed" (see the
    // `loadedRows` watcher).
    if (props.changeRequests) scheduleAncestryRebuild();
  },
);
// A new `searchGeneration` may change the message column's highlight source (`searchPattern`), so
// every row's formatter re-runs; no `updateRowCount()`, since a search never changes the row count.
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
// Mirrors the `search.searchGeneration` watcher. A new PR resolution never changes the row count.
// Only marks the shared dirty flag (`scheduleAncestryRebuild`): `ChangeRequestState.resolveBranch`
// bumps `generation` once per `branch.resolveChangeRequest` response, so warming N branches in one
// burst (e.g. entering Refs search scope, `search.ts`) would otherwise run N full rebuilds and
// re-renders for the same final state.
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
// Replays what the four watchers above deferred while backgrounded, once, combined. Running the
// union of their effects is safe: `invalidateAllRows`/`render` are idempotent, and
// `rebuildAncestry`/`invalidateRowHeights` are the same "make everything current" calls. No
// `rebuildColumns()`: the graph column's width no longer depends on `laneCount`.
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
// The detail pane opening/closing changes the column model (compact vs full): a full
// `rebuildColumns()`, not an invalidate/render. `flush: 'post'`: it must run AFTER Vue applies the
// pane's width change to the DOM (App.vue's `detailWidthPx`/pane unmount), so `host.clientWidth`
// (read in `rebuildColumns()`) is the final width.
watch(
  () => props.detailOpen,
  () => rebuildColumns(),
  { flush: 'post' },
);
// The date format is a Display setting (`RepoSettingsDialog.vue`); mirrors the watchers above.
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

/** `App.vue` calls this once a refresh's re-walk re-resolves a previously selected sha to a
 *  (possibly different) row. `initialScrollRow` only applies at mount, so a later refresh needs this
 *  imperative path to `scrollRowIntoView`.
 *
 *  When `row` is hidden (`displayRowOf` returns `-1`, `RowPlan`'s contract for a contracted
 *  member), a search reveal expands its group first (`containingDisplayRow` finds the placeholder
 *  row, `groupKeyAt` its key) and awaits the rebuild before scrolling against the NEW plan.
 *  `async`; callers (`App.vue`) discard the return value.
 *
 *  `row` can also be one the plan does not cover at all (`row >= storeLength`), e.g. a stale plan
 *  mid-rebuild after a restart-at-zero refresh. Guarded before `containingDisplayRow` (which
 *  asserts in range) and re-checked after `rebuildOrder()`'s await, since another rebuild or repo
 *  switch can land meanwhile. Either way it bails rather than scroll to the wrong place. */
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

/** An auto-refresh's viewport restore: `App.vue` captures `getViewport().top` before a background
 *  refresh and calls this afterward, so the user's scroll position wins over the selection's
 *  `scrollRowIntoView`. Unlike `scrollToRow`, it pins the row to the viewport's top.
 *
 *  `row` was captured *before* the refresh reset/rebuilt the plan; a smaller history can leave it
 *  uncovered. Falls back to the nearest covered group's display row (`containingDisplayRow`, safe
 *  once `row` is checked in range); entirely uncovered bails, as `scrollToRow`. */
function scrollToTopRow(row: number): void {
  if (!grid || row < 0 || row >= plan().storeLength) return;
  const displayRow = plan().displayRowOf(row);
  grid.scrollRowToTop(displayRow >= 0 ? displayRow : plan().containingDisplayRow(row));
}

/** The row pinned at the viewport's top: the capture half of the auto-refresh restore, paired with
 *  `scrollToTopRow`. A store row. */
function getViewportTop(): number | undefined {
  const top = grid?.getViewport().top;
  return top === undefined || top >= plan().length ? undefined : plan().storeRowAt(top);
}

/** `SearchBox.vue`'s second-stage `Escape` moves DOM focus back onto the grid: the row
 *  `applyAccessibility`'s roving tabindex made the tab stop (the selected row, or row 0), scrolled
 *  into view first. Unlike `moveSelection`, the row is likely already selected, and a same-value
 *  `props.selection.select(row)` is a no-op, so `invalidateRows`/`render()` are called directly to
 *  run `onRendered` and `applyAccessibility` so `pendingFocusRow` takes effect. No-op with nothing
 *  loaded (`plan().length === 0`).
 *
 *  `selection.row` can briefly hold a row a just-reset plan no longer covers (a restart-at-zero
 *  refresh's pre-flush watcher order); `displayRowOf` returning `-1` falls back to row 0, as with
 *  no selection. */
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
    <!-- SlickGrid's `init()` (`Utils.emptyElement(this._container)`) wipes its container on
         construction, so `host` is SlickGrid's *exclusive* DOM: the resize handles are its
         siblings, absolutely positioned over it via `.kira-commit-grid`'s `position: relative`. -->
    <div data-testid="grid-host" ref="host" class="h-full w-full"></div>
    <!-- Ref and PR badges (refBadges.ts) write `data-kira-tip` on plain DOM built outside Vue; this
         one hoisted trigger, a sibling of `host`, covers every badge in every cell. -->
    <AttributeTooltip :container="host" />
    <!-- Off-screen probe carrying .kira-cell-date's font-affecting rules, so `remeasureDateWidth`
         can read a computed `font` shorthand; never shown. -->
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
