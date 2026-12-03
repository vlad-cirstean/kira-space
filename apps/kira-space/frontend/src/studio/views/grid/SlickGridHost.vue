<script setup lang="ts">
import { foldRulesByColumn, type MaskingRule } from '@shared/domain/mask';
import type { ColumnMeta, ForeignKeyMeta, ObjectMeta } from '@shared/domain/tree';
import { decodePath } from '@shared/domain/tree';
import type { ColumnDescriptor, TabularPage } from '@shared/protocol/page';
import { useQuery } from '@tanstack/vue-query';
import AttributeTooltip from '@theme/components/AttributeTooltip.vue';
import EmptyState from '@theme/components/EmptyState.vue';
import { buttonVariants } from '@theme/components/ui/button';
import { t } from '@theme/i18n';
import { wrapSelectionOnType } from '@theme/wrapSelection';
import { useDebounceFn } from '@vueuse/core';
import { copyAndAnnounce, readClipboardText } from '@workbench/behaviour/clipboard';
import { TIMING } from '@workbench/behaviour/timing';
import { errorText } from '@workbench/bridge/codedError';
import { useRowHeight } from '@workbench/lib/rowHeight';
import { shortcutFor } from '@workbench/shortcuts/keys';
import { type MenuItem, runMenuShortcut, useContextMenuStore } from '@workbench/state/contextMenu';
import type {
  Column,
  CustomDataView,
  FormatterResultWithText,
  ItemMetadata,
  OnBeforeEditCellEventArgs,
  OnBeforeHeaderCellDestroyEventArgs,
  OnClickEventArgs,
  OnHeaderCellRenderedEventArgs,
  OnHeaderClickEventArgs,
  SlickEventData,
} from 'slickgrid';
import {
  GridAutosizeColsMode,
  SlickEventHandler,
  type SlickHybridSelectionModel,
  SlickRange,
} from 'slickgrid';
import { computed, onMounted, onUnmounted, ref, watch } from 'vue';
import { useSettingsStore } from '../../../state/settings';
import { useTabsStore } from '../../../state/tabs';
import { type SelectedCell, useCellSelectionStore } from '../../state/cellSelection';
import { useConnectionsStore } from '../../state/connections';
import {
  correlationKeyFor,
  loadMaskRules,
  maskRulesFor,
  maskRulesQueryKey,
} from '../../state/maskRules';
import { classesFrom } from '../../theme/cellClass';
import { categoryForTypeClass } from '../../theme/icons';
import { parseDelimited, type RowSnapshot } from '../shared/clipboardFormats';
import { nullCellText, truncatedCellTip } from '../shared/page/cellText';
import {
  alignmentFor,
  columnHeaderTooltip,
  DEFAULT_COLUMN_WIDTH,
  headerAwareMinWidth,
  initialWidths,
  pageColumnIndexFor,
  resetMeasureCtx,
  resolveColumnOrder,
  tooltipAttrs,
} from '../shared/page/columns';
import { displayText } from '../shared/page/display';
import SearchFilterNotice from '../shared/page/SearchFilterNotice.vue';
import { type EdgeHash, searchCellLayers } from '../shared/slick/cssLayers';
import {
  computeCellFillHash,
  gutterColumn,
  renderedPageRowBand,
  subscribeRangeSelecting,
  subscribeRowHeight,
} from '../shared/slick/gridHostShared';
import { KiraSlickGrid } from '../shared/slick/kiraSlickGrid';
import { createScrollVelocityTracker } from '../shared/slick/scrollVelocity';
import { attachScrollProbes, createHybridSelectionModel } from '../shared/slick/selectionModel';
import { sqlDialectFor } from '../shared/sqlIdent';
import FkPreviewPopover from './FkPreviewPopover.vue';
import {
  type CellFocusRequest,
  consumeCellFocus,
  registerGridHost,
  requestCellFocus,
  unregisterGridHost,
} from './focusRequest';
import { buildMaskTagCache, createMaskPreviewTransform } from './maskPreview';
import { cellMenu, type FkNavContext, headerMenu, rowMenu } from './menu';
import { flushOpenEdit, registerOpenEditFlush, unregisterOpenEditFlush } from './openEdit';
import { applyPastedCells, resolvePasteTarget } from './paste';
import { usePendingChangesStore } from './pendingChanges';
import { matchedRows, searchState } from './search';
import {
  createDisplayValueExtractor,
  createGridDataSource,
  displayPositionOf,
  type GridDataSourceState,
  isRowVisible,
  pendingRowClasses,
  type RowHandle,
  rowAtDisplayPosition,
} from './slick/dataSource';
import { editorCtx, KiraCellEditor } from './slick/editor';
import {
  type CellNavEntry,
  type DisplayCellView,
  type NavColumns,
  navColumnsFor,
  navValuesFor,
  numericNavColumns,
  rowsForSelection,
  cellNavEntry as rvCellNavEntry,
  columnValuesFor as rvColumnValuesFor,
  displayCell as rvDisplayCell,
  rowSnapshot as rvRowSnapshot,
  rowsForColumnOps as rvRowsForColumnOps,
  visibleRowsInSpan,
} from './slick/rowValues';
import '../shared/slick/slickTheme.css';
import 'slickgrid/dist/styles/css/slick.grid.css';
import { reportVisibleWindow } from '../shared/page/visibleRows';
import * as scrollTrace from '../shared/slick/scrollTrace';
import {
  rangesFromSelection,
  selectionCovers,
  selectionFromRanges,
} from '../shared/slick/selection';
import { type CopySource, selectionText, truncatedCellCount } from '../shared/slick/selectionCopy';
import { getPage, pageVersion, setVisibleWindow } from './page';
import { parseTextSortTerms } from './sortTerms';
import { type Selection, useGridViewStore } from './state';

const contextMenuStore = useContextMenuStore();
const cellSelectionStore = useCellSelectionStore();
const pendingChangesStore = usePendingChangesStore();
const connectionsStore = useConnectionsStore();
const tabsStore = useTabsStore();
const settingsStore = useSettingsStore();
const gridViewStore = useGridViewStore();

const props = defineProps<{ tabId: string }>();

// `Column<T>.field` is a recursive `PathsToStringProps<T>` RowHandle cannot satisfy for db column names.
// biome-ignore lint/suspicious/noExplicitAny: see comment above.
type KiraColumn = Column<any>;

function tab() {
  return tabsStore.findDataTab(props.tabId);
}

const { single: rowHeight } = useRowHeight();

// Plain read at mount and page reload, not a live `watch` on search state.
function currentDisplayRows(): number[] | null {
  return matchedRows(props.tabId);
}

const GUTTER_FIELD = '__kira_gutter';

// Plain object, not a ref: the gutter formatter reads it per cell during SlickGrid's render.
const formatterCtx = { rowNumberBase: 0 };

function gutterFormatter(
  _row: number,
  _cell: number,
  _value: unknown,
  _columnDef: KiraColumn,
  dataContext: RowHandle,
): string {
  if (dataContext.insertId !== undefined) return '+';
  return String(formatterCtx.rowNumberBase + dataContext.row + 1);
}

// NULL/truncated fold into the cell className (`.cell-null`/`.cell-truncated` land on `.slick-cell`); `.toolTip` becomes `title`.
function cellFormatter(
  _row: number,
  _cell: number,
  value: unknown,
  columnDef: KiraColumn,
  dataContext: RowHandle,
): string | FormatterResultWithText | HTMLElement {
  const view = value as { text: string; isNull: boolean; truncated: boolean; masked?: boolean };
  // Only formatter returning DOM. Keystrokes stage via the root's delegated `input` listener, so a value survives a rebuild.
  if (dataContext.insertId !== undefined) {
    const input = document.createElement('input');
    input.className = 'cell-input';
    input.dataset.testid = 'grid-cell-insert-input';
    input.value = view.isNull ? '' : view.text;
    if (pendingChangesStore.isCommitting(props.tabId) || gridViewStore.isStale(props.tabId)) {
      input.readOnly = true;
    }
    // The server computes generated columns; insert paths skip them.
    if (isGeneratedColumn(String(columnDef.field))) {
      input.readOnly = true;
      input.classList.add('cell-generated');
    }
    return input;
  }
  // Cheap precheck, a Set lookup not `cellNavEntry`: `.has-nav` cells get a button, `.fk` the icon glyph.
  const name = String(columnDef.field);
  const isFk = !view.isNull && navColumns.fk.has(name);
  const hasNav = isFk || (!view.isNull && navColumns.pk.has(name));
  const navClasses = hasNav ? (isFk ? 'fk has-nav' : 'has-nav') : '';
  if (view.isNull) return { text: nullCellText(), addClasses: 'cell-null' };
  // `.cell-masked` mutes the `#TAG` suffix so a preview is never read as real data; no-op with preview off.
  const maskedClass = view.masked ? 'cell-masked' : '';
  const classes = [navClasses, maskedClass].filter(Boolean).join(' ');
  if (view.truncated) {
    return {
      text: displayText(view.text),
      addClasses: classes ? `cell-truncated ${classes}` : 'cell-truncated',
      toolTip: truncatedCellTip(),
    };
  }
  return classes ? { text: displayText(view.text), addClasses: classes } : displayText(view.text);
}

function rt() {
  return gridViewStore.runtime[props.tabId];
}

// Plain functions, not `computed`s: every call site is an event handler outside the render path.
function hasPrimaryKey(): boolean {
  return pendingChangesStore.pageHasFullPrimaryKey(props.tabId);
}
function isWritable(): boolean {
  const t = tab();
  if (!t?.connectionId) return false;
  return (
    !connectionsStore.connectionRecord(t.connectionId)?.readOnly &&
    !pendingChangesStore.isCommitting(props.tabId) &&
    !gridViewStore.isStale(props.tabId)
  );
}
function caps() {
  const connectionId = tab()?.connectionId;
  return connectionId ? (connectionsStore.states[connectionId]?.caps ?? null) : null;
}
function maskPreviewOn(): boolean {
  return !!rt()?.maskPreview;
}

// Masked values must never commit: `!maskPreviewOn()` is the whole edit lockout.
function canEditTable(): boolean {
  return isWritable() && hasPrimaryKey() && !!caps()?.canUpdate && !maskPreviewOn();
}
// Separate from `canEditTable`: an engine can offer only one of canUpdate/canDelete.
function canDeleteRows(): boolean {
  return isWritable() && hasPrimaryKey() && !!caps()?.canDelete && !maskPreviewOn();
}

// Computed only to trigger the `editable` watch; reads `pageVersion.n` because `pages` is a plain `Map`.
const canEditTableReactive = computed(() => {
  void pageVersion.n;
  return canEditTable();
});

// Overlays the always-mounted grid root (`v-if` would unmount it). Reads `pageVersion.n`: `getPage()` is not reactive.
const showNoRows = computed(() => {
  void pageVersion.n;
  const p = getPage(props.tabId);
  return !!p && p.rowCount === 0;
});
// Zero matches differs from an empty table, but a pending insert row keeps the grid on screen.
const showNoMatchingRows = computed(() => {
  void pageVersion.n;
  const p = getPage(props.tabId);
  if (!p) return false;
  const rows = matchedRows(props.tabId);
  return (
    rows !== null &&
    rows.length === 0 &&
    (pendingChangesStore.pendingFor(props.tabId)?.inserts.length ?? 0) === 0
  );
});

// Built from the path, never round-tripped to the engine.
const QUALIFIED_KINDS = new Set(['schema', 'table', 'view', 'matview']);
function qualifiedName(): string {
  const t = tab();
  if (!t?.connectionId) return '';
  return decodePath(t.connectionId, t.path)
    .segments.filter((s) => QUALIFIED_KINDS.has(s.kind))
    .map((s) => s.name)
    .join('.');
}

// Read fresh, not a computed: no Vue dependency may re-enter SlickGrid's imperative calls.
function currentOrder(): string[] {
  const p = getPage(props.tabId);
  return p ? displayOrder(p) : [];
}

function displayOrder(p: TabularPage): string[] {
  return resolveColumnOrder(p, tab()?.state.columnOrder ?? null);
}

// The one masking point of `displayCell`; a staged edit (`view.staged`) is never masked.
function displayCell(row: number, displayCol: number): DisplayCellView {
  const view = rvDisplayCell(props.tabId, getPage(props.tabId), currentOrder(), row, displayCol);
  if (view.staged || !maskPreviewOn() || maskRulesByColumn.size === 0) return view;
  const field = currentOrder()[displayCol];
  if (!field) return view;
  const masked = maskTransform(view, field);
  return { ...view, text: masked.text, isNull: masked.isNull, truncated: masked.truncated };
}
// Copy follows display: preview must not leak real values.
function rowSnapshot(row: number): RowSnapshot {
  const snap = rvRowSnapshot(props.tabId, getPage(props.tabId), currentOrder(), row);
  if (!maskPreviewOn() || maskRulesByColumn.size === 0) return snap;
  const values: Record<string, string | null> = {};
  for (const name of snap.columns) {
    const raw = snap.values[name];
    if (raw === null) {
      values[name] = null;
      continue;
    }
    const masked = maskTransform(
      { text: raw, isNull: false, truncated: snap.truncated?.has(name) ?? false },
      name,
    );
    values[name] = masked.text;
  }
  return { ...snap, values };
}

function currentDialect() {
  return sqlDialectFor(connectionsStore.connectionRecord(tab()?.connectionId)?.kind);
}

function isDeleted(row: number): boolean {
  return pendingChangesStore.isPendingDelete(props.tabId, row);
}

function rowsForColumnOps(rowCount: number): number[] {
  return rvRowsForColumnOps(currentDisplayRows(), rowCount);
}
// Copy follows display: unmasked values from rowValues.ts, masked here.
function columnValuesFor(displayCol: number): string[] {
  const values = rvColumnValuesFor(
    props.tabId,
    getPage(props.tabId),
    currentOrder(),
    currentDisplayRows(),
    displayCol,
  );
  if (!maskPreviewOn() || maskRulesByColumn.size === 0) return values;
  const field = currentOrder()[displayCol];
  if (!field) return values;
  const rule = maskRulesByColumn.get(field.toLowerCase());
  if (!rule) return values;
  // rvColumnValuesFor already collapsed NULL to ''; masking an empty string is a no-op.
  return values.map((text) => maskTransform({ text, isNull: false, truncated: false }, field).text);
}

// A Set built once per `buildColumns` call, not per column.
function foreignKeyNamesFor(meta: ObjectMeta | null): Set<string> {
  const names = new Set<string>();
  for (const fk of meta?.foreignKeys ?? []) for (const c of fk.columns) names.add(c);
  return names;
}
function keyLabelFor(
  descriptor: ColumnDescriptor | undefined,
  name: string,
  foreignKeyNames: Set<string>,
): 'PK' | 'FK' | null {
  if (descriptor?.isPrimaryKey) return 'PK';
  if (foreignKeyNames.has(name)) return 'FK';
  return null;
}

// DESCRIBE-derived type when loaded, else the page descriptor's, so the tooltip never shows two type strings.
function dataTypeFor(
  name: string,
  descriptor: ColumnDescriptor | undefined,
  metaByName: Map<string, ColumnMeta>,
): string {
  return metaByName.get(name)?.dataType ?? descriptor?.dataType ?? '';
}

/** Static per column: a `tc-<category>` class, plus `kira-align-right` for numeric descriptors. */
function buildColumns(
  page: ReturnType<typeof getPage>,
  order: string[],
  storedWidths: Record<string, number>,
  settledWidths: Record<string, number>,
  meta: ObjectMeta | null,
): KiraColumn[] {
  // The gutter must satisfy `canCellBeActive(row, 0)` for row-select; Tab/Left can land on it, editing vetoed.
  const cols: KiraColumn[] = [
    gutterColumn(GUTTER_FIELD, gutterFormatter, 'grid-gutter-cell', {
      'data-testid': 'grid-select-all',
      role: 'button',
      'aria-label': t('studio.grid.selectAll.aria'),
    }),
  ];
  if (!page) return cols;
  const byName = new Map(page.columns.map((c) => [c.name, c]));
  const metaByName = new Map(meta?.columns.map((c) => [c.name, c]) ?? []);
  const fkNames = foreignKeyNamesFor(meta);
  order.forEach((name, displayIndex) => {
    const descriptor = byName.get(name);
    const classes = [`tc-${descriptor ? categoryForTypeClass(descriptor.typeClass) : 'other'}`];
    if (descriptor && alignmentFor(descriptor) === 'right') classes.push('kira-align-right');
    const keyLabel = keyLabelFor(descriptor, name, fkNames);
    const m = metaByName.get(name);
    const tooltip = columnHeaderTooltip(
      descriptor ?? { name, typeClass: 'other' },
      dataTypeFor(name, descriptor, metaByName),
      {
        comment: m?.comment,
        key: keyLabel,
        nullable: m?.nullable ?? null,
        generated: descriptor?.generated ?? false,
      },
    );
    // Header-furniture floor (padding, sort indicator, badge) for `width` and `minWidth`: a drag must not crop the header.
    const floor = headerAwareMinWidth(name, {
      padding: 16,
      sortControl: 16,
      keyBadge: keyLabel ? 20 : 0,
    });
    cols.push({
      id: name,
      field: name,
      name,
      // Clamped: a persisted pre-floor width would survive every reload.
      width: Math.max(floor, storedWidths[name] ?? settledWidths[name] ?? DEFAULT_COLUMN_WIDTH),
      minWidth: floor,
      resizable: true,
      // Creates the sort indicator divs.
      sortable: true,
      cssClass: classes.join(' '),
      formatter: cellFormatter,
      // Always set, gated by onBeforeEditCell: a column can turn writable after mount (caps probe) without a rebuild.
      editor: KiraCellEditor,
      cellAttrs: {
        'data-testid': 'grid-cell',
        'data-column': name,
        'data-col-index': String(displayIndex),
      },
      headerCellAttrs: {
        'data-testid': 'grid-header-cell',
        'data-column': name,
        'data-col-index': String(displayIndex),
        ...tooltipAttrs(tooltip),
      },
    });
  });
  return cols;
}

// Shape and cost: `GridDataSourceState.rowColumns` in dataSource.ts.
function insertRowColumns(order: readonly string[]): NonNullable<ItemMetadata['columns']> {
  const columns: NonNullable<ItemMetadata['columns']> = {};
  for (const name of order) columns[name] = { editor: null, focusable: false };
  return columns;
}

// Plain `let`s: `dataSourceState` reads them synchronously on the render path; only the async refreshes write.
let maskRulesByColumn = new Map<string, MaskingRule>();
let maskTagCache = new Map<string, string>();
// Shared transform, rebuilt only here and in `refreshMaskTagCache`; `displayCell` runs per visible cell.
let maskTransform = createMaskPreviewTransform(maskRulesByColumn, maskTagCache);

// Sole reactive trigger for a refold. Eager so `refreshMaskFolding()` has data when preview turns on.
const maskRulesQuery = useQuery(() => ({
  queryKey: maskRulesQueryKey(tab()?.connectionId ?? ''),
  queryFn: () => loadMaskRules(tab()?.connectionId ?? ''),
  enabled: !!tab()?.connectionId,
}));

// Split from the tag-cache rebuild, which reassigns `maskTransform`: skips a discarded transform.
function foldMaskRulesOnly(): void {
  const connectionId = tab()?.connectionId;
  maskRulesByColumn = connectionId ? foldRulesByColumn(maskRulesFor(connectionId)) : new Map();
}

function refreshMaskFolding(): void {
  foldMaskRulesOnly();
  maskTransform = createMaskPreviewTransform(maskRulesByColumn, maskTagCache);
}

// Async (key resolve, signing): callers re-render after.
let maskTagSeq = 0;
async function refreshMaskTagCache(): Promise<void> {
  const seq = ++maskTagSeq;
  const connectionId = tab()?.connectionId;
  const p = getPage(props.tabId);
  if (!connectionId || !p || maskRulesByColumn.size === 0) {
    maskTagCache = new Map();
    maskTransform = createMaskPreviewTransform(maskRulesByColumn, maskTagCache);
    return;
  }
  const key = await correlationKeyFor(connectionId);
  const cache = await buildMaskTagCache(p, maskRulesByColumn, key);
  // A later refresh or page swap owns the cache; installing this one would show old-page tags.
  if (seq !== maskTagSeq || getPage(props.tabId) !== p) return;
  maskTagCache = cache;
  maskTransform = createMaskPreviewTransform(maskRulesByColumn, maskTagCache);
}

// A `correlationKeyFor` rejection (IPC failure) must not leave preview on unmasked: turn it off, surface the error, re-render.
function refreshMaskTagsAndRerender(): void {
  void refreshMaskTagCache().then(
    () => {
      if (!grid || !dataSource) return;
      dataSource.setState(dataSourceState(getPage(props.tabId), currentOrder()));
      grid.invalidateAllRows();
      grid.render();
    },
    (err: unknown) => {
      gridViewStore.setMaskPreview(props.tabId, false);
      gridViewStore.setActionError(props.tabId, errorText(err));
      if (!grid || !dataSource) return;
      dataSource.setState(dataSourceState(getPage(props.tabId), currentOrder()));
      grid.invalidateAllRows();
      grid.render();
    },
  );
}

function dataSourceState(p: ReturnType<typeof getPage>, order: string[]): GridDataSourceState {
  const inserts = pendingChangesStore.pendingFor(props.tabId)?.inserts ?? [];
  const insertColumns = inserts.length > 0 ? insertRowColumns(order) : undefined;
  const activeMaskTransform =
    maskPreviewOn() && maskRulesByColumn.size > 0 ? maskTransform : undefined;
  return {
    index: { displayRows: currentDisplayRows(), pageRowCount: p?.rowCount ?? 0 },
    inserts,
    rowClasses: (row) => pendingRowClasses(props.tabId, row, p?.rowCount ?? 0),
    rowColumns: insertColumns
      ? (handle) => (handle.insertId !== undefined ? insertColumns : undefined)
      : undefined,
    extractValue: p
      ? createDisplayValueExtractor(props.tabId, p, order, activeMaskTransform)
      : () => ({ text: '', isNull: true, truncated: false }),
  };
}

const rootRef = ref<HTMLElement | null>(null);

// Transient overlay: a plain ref outside `runtime[tabId]`, never persisted.
interface FkPreviewOpen {
  x: number;
  y: number;
  entry: ForeignKeyMeta;
  ctx: FkNavContext;
  openInNewTab: () => void;
}
const fkPreview = ref<FkPreviewOpen | null>(null);
function closeFkPreview(): void {
  fkPreview.value = null;
}

// Never ref/shallowRef/reactive: Vue must not proxy the grid, its rowsCache or DOM (see CodeMirrorHost.vue).
let grid: KiraSlickGrid | null = null;
let eventHandler: SlickEventHandler | null = null;
let dataSource: ReturnType<typeof createGridDataSource> | null = null;
let viewportEl: HTMLElement | null = null;
// Captured at mount: `rootRef.value` may no longer point at the element by `onUnmounted`.
let gridRootEl: HTMLElement | null = null;
let selectionModel: SlickHybridSelectionModel | null = null;
// A ref so AttributeTooltip.vue's `useEventListener` re-binds once set after init()'s synchronous header build.
const headerRowEls = ref<HTMLElement[]>([]);
// SlickGrid never observes its container, so the dock opening leaves `.slick-viewport` stale-height.
// Not `useResizeObserver`: unmount tears down in a hand-ordered sequence.
let resizeObserver: ResizeObserver | null = null;
// One-shot flag set by the header select zone just before it pushes ranges into the model.
let pendingSelectionKind: 'column' | null = null;
// The corner's select-all paints via the `.kira-select-all` host class, not the model's range.
const selectAllActive = ref(false);
// Shift-range anchor for the header select zone; plain variable, nothing renders from it.
let colAnchor: number | null = null;

// Cheap precheck Set, recomputed only where `rt()?.meta`'s watch rebuilds columns.
let navColumns: NavColumns = navColumnsFor(null);

// Counter, not timestamp: a wall-clock gate cannot tell "no scroll drives this frame" from "scroll arrived in the
// previous, long, frame". Read by KiraSlickGrid's `scheduleChase`.
let scrollEventSeq = 0;
// Gesture-onset and dedupe/seed plumbing live in scrollVelocity.ts, shared with ConsoleSlickGrid.vue.
const scrollVelocityTracker = createScrollVelocityTracker(() => viewportEl);

// The scroll-work mark lives in KiraSlickGrid's `render()` override: `scrollRenderThrottling`
// defers far-jump renders past this listener, so a mark here would time the throttle wait.
function onViewportScroll(): void {
  const el = viewportEl;
  if (!el) return;
  // A scroll invalidates the preview popover, anchored to a viewport point over a virtualized row.
  if (fkPreview.value) closeFkPreview();
  const now = performance.now();
  scrollTrace.noteScrollEvent(el.scrollTop, now);
  scrollEventSeq++;
  // Other sampler driver; a no-op when velocity() already pulled this position from inside the render this event drove.
  scrollVelocityTracker.recordOffsetSample(el.scrollTop, now);
}

// `cancel()` in onUnmounted. TIMING.scrollPersist, not TIMING.persist: a patch landing
// mid-scroll at 150 ms breaks cell-editor.spec's column scan.
const persistScroll = useDebounceFn(() => {
  const el = viewportEl;
  if (!el) return;
  tabsStore.patchDataTabState(props.tabId, { scrollTop: el.scrollTop, scrollLeft: el.scrollLeft });
}, TIMING.scrollPersist);
function onViewportScrollPersist(): void {
  void persistScroll();
}

// Visible-window report drives pruning; overscanned `lastRenderedRowBounds` keeps runway rows' decode cache.
// The one per-render DOM pass: rewrites SlickGrid's display `data-row` to the page row (differs under a search filter).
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
    el.dataset.testid = handle.insertId !== undefined ? 'grid-row-insert' : 'grid-row';
    if (handle.insertId !== undefined) {
      el.dataset.insertId = handle.insertId;
      // `cellAttrs` is a per-column constant; an insert row's cells need a per-row pass (`data-testid="grid-cell-insert"`).
      for (const cellEl of el.querySelectorAll<HTMLElement>(
        '.slick-cell[data-testid="grid-cell"]',
      )) {
        cellEl.dataset.testid = 'grid-cell-insert';
      }
    }
  }
}

// Display column to SlickGrid column id (the `setCellCssStyles` key); `getColumns()` holds the gutter at 0, hence +1.
function fieldAtDisplayCol(displayCol: number): string | undefined {
  const c = grid?.getColumns()[displayCol + 1];
  return c ? String(c.field) : undefined;
}

// Live drag feedback: CELL-mode `onCellRangeSelecting` no-ops and `dragToSelect` zeroes the stock decorator, so nothing paints until mouseup.
// Never touches `rt().selection` or the dock: per-tick writes flash it.
function onCellRangeSelecting(_e: unknown, args: { range: SlickRange }): void {
  selectAllActive.value = false;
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
      fieldAtDisplayCol,
    ),
  );
}

/** Bounded by what the user staged, clipped to the rendered range like the edges layer. */
function computeStagedHash(): Record<number, Record<string, string>> {
  const hash: Record<number, Record<string, string>> = {};
  if (!grid || !dataSource) return hash;
  const { edits } = pendingChangesStore.pendingOnPage(props.tabId);
  if (edits.size === 0) return hash;
  const { start, end } = grid.lastRenderedRowBounds;
  if (end < start) return hash;
  const cls = classesFrom({ pendingEdit: true })[0] ?? 'pending-edit';
  for (let pos = start; pos <= end; pos++) {
    const pageRow = dataSource.getItem(pos).row;
    const changes = edits.get(pageRow);
    if (!changes) continue;
    const row: Record<string, string> = {};
    for (const column of Object.keys(changes)) row[column] = cls;
    hash[pos] = row;
  }
  return hash;
}

function refreshStagedLayer(): void {
  grid?.setCellCssStyles('kira-staged', computeStagedHash());
}

// The `kira-search` row: every match, not clipped to the rendered range, so it recomputes only on
// result/current-match change or a live filter shift. 10 000 matches must stay inside 150 ms.
function computeSearchHashes(): [EdgeHash, EdgeHash] {
  if (!grid || !dataSource) return [{}, {}];
  const entry = searchState[props.tabId];
  if (!entry || entry.matches.length === 0) return [{}, {}];
  const p = getPage(props.tabId);
  if (!p) return [{}, {}];
  const orderSet = new Set(currentOrder());
  const idx = { displayRows: currentDisplayRows(), pageRowCount: p.rowCount };
  return searchCellLayers(
    entry.matches,
    entry.index,
    (col) => p.columns[col]?.name,
    (name) => orderSet.has(name),
    (row) => displayPositionOf(idx, row),
    classesFrom({ searchMatch: true })[0] ?? 'search-match',
    classesFrom({ searchMatchCurrent: true })[0] ?? 'search-match-current',
  );
}

function refreshSearchLayer(): void {
  if (!grid) return;
  const [matchHash, currentHash] = computeSearchHashes();
  grid.setCellCssStyles('kira-search', matchHash);
  grid.setCellCssStyles('kira-search-current', currentHash);
}

// Edges layer triggers: selection change, or the rendered band moving (a sub-row scroll mounts nothing new).
let lastCssLayerBand = { start: 0, end: -1 };
let lastAppliedPage: ReturnType<typeof getPage> = null;
let lastAppliedOrderKey = '';

function onGridRendered(): void {
  if (!grid || !dataSource) return;
  const band = renderedPageRowBand(grid, dataSource);
  if (!band) return;
  reportVisibleWindow(props.tabId, band.lo, band.hi + 1, setVisibleWindow);

  if (band.start !== lastCssLayerBand.start || band.end !== lastCssLayerBand.end) {
    lastCssLayerBand = { start: band.start, end: band.end };
    refreshStagedLayer();
  }
  // A render can rebuild the cell node a button lives in (`invalidateRow`), so re-scan every render.
  placeNavButtonsForRenderedCells();
}

// `pos`/`cellIdx` are SlickGrid's display position and column index (gutter at 0), translated to page terms only here.
function navEntryAt(pos: number, cellIdx: number): CellNavEntry | null {
  if (!dataSource || cellIdx === 0) return null;
  const handle = dataSource.getItem(pos);
  if (handle.insertId !== undefined) return null; // the insert region has no real row to jump to
  return rvCellNavEntry(
    props.tabId,
    getPage(props.tabId),
    currentOrder(),
    rt()?.meta ?? null,
    tab()?.connectionId ?? null,
    currentDialect(),
    navColumns,
    handle.row,
    cellIdx - 1,
  );
}

// One real <button> per rendered nav-eligible cell, from a column-level precheck only.
// `navEntryAt` runs on click, so a PK cell with no referencing rows gets a no-op button.
function placeNavButtonsForRenderedCells(): void {
  const root = rootRef.value;
  if (!root) return;
  const cells = root.querySelectorAll<HTMLElement>(
    '.grid-canvas .slick-cell.has-nav:not([data-kira-nav-placed])',
  );
  for (const cellEl of cells) {
    cellEl.dataset.kiraNavPlaced = '1';
    const isFk = cellEl.classList.contains('fk');
    const btn = document.createElement('button');
    btn.type = 'button';
    btn.className = NAV_BTN_CLASS;
    btn.dataset.testid = 'cell-nav-button';
    btn.dataset.navKind = isFk ? 'fk' : 'pk';
    btn.setAttribute(
      'aria-label',
      isFk
        ? t('studio.grid.nav.goTo.aria')
        : t('studio.definition.constraint.type.referencedBy.label'),
    );
    const icon = document.createElement('span');
    icon.setAttribute('aria-hidden', 'true');
    // codicon.css is unlayered `.codicon { font }`; a font-size utility would lose to it.
    icon.style.fontSize = '13px';
    icon.className = `codicon codicon-${isFk ? 'arrow-right' : 'references'}`;
    btn.appendChild(icon);
    cellEl.appendChild(btn);
  }
}

// `cell-nav-btn`/`header-key` stay as marker names (click delegation, test selectors).
const NAV_BTN_CLASS = `cell-nav-btn absolute left-1 top-1/2 z-1 size-4 -translate-y-1/2 bg-elevated ${buttonVariants({ variant: 'toolbar', size: 'inline' })}`;
const HEADER_KEY_CLASS = 'header-key ml-1 shrink-0 font-data text-warn';
const HEADER_KEY_FK_CLASS = 'header-key is-fk ml-1 shrink-0 font-data text-info';

// Raw FK edges of a column: the popover needs them, and a PK click names tables, no single record.
function fkEdgesFor(meta: ObjectMeta | null, columnName: string): ForeignKeyMeta[] {
  return meta?.foreignKeys.filter((fk) => fk.columns.includes(columnName)) ?? [];
}
function fkEdgeForItem(edges: ForeignKeyMeta[], item: MenuItem): ForeignKeyMeta | null {
  if (item.type !== 'item') return null;
  return edges.find((fk) => `go-to-referenced-${fk.name}` === item.id) ?? null;
}

// `stopImmediatePropagation` keeps a `.cell-nav-btn` click from moving the active cell.
function onGridClick(e: SlickEventData, args: OnClickEventArgs): void {
  if (!e.target?.closest('.cell-nav-btn')) return;
  e.stopImmediatePropagation();
  const entry = navEntryAt(args.row, args.cell);
  if (!entry) return;
  const native = e.getNativeEvent<MouseEvent>();

  if (entry.kind === 'fk') {
    const order = currentOrder();
    const columnName = order[args.cell - 1] ?? '';
    const handle = dataSource?.getItem(args.row);
    const meta = rt()?.meta ?? null;
    const connectionId = tab()?.connectionId ?? null;
    if (handle === undefined || !connectionId) return;
    const ctx: FkNavContext = {
      connectionId,
      dialect: currentDialect(),
      rowValues: navValuesFor(props.tabId, getPage(props.tabId), order, navColumns, handle.row),
      numericColumns: numericNavColumns(getPage(props.tabId), navColumns),
    };
    const edges = fkEdgesFor(meta, columnName);
    const openPreview = (fk: ForeignKeyMeta, openInNewTab: () => void): void => {
      fkPreview.value = { x: native.clientX, y: native.clientY, entry: fk, ctx, openInNewTab };
    };
    if (entry.items.length === 1) {
      const item = entry.items[0];
      const fk = item ? fkEdgeForItem(edges, item) : null;
      if (item?.type === 'item' && fk) openPreview(fk, () => void item.run());
      return;
    }
    const previewItems: MenuItem[] = entry.items.map((item) => {
      const fk = fkEdgeForItem(edges, item);
      if (item.type !== 'item' || !fk) return item;
      return { ...item, run: () => openPreview(fk, () => void item.run()) };
    });
    contextMenuStore.openContextMenu(native, previewItems);
    return;
  }

  if (entry.items.length === 1) {
    const only = entry.items[0];
    if (only?.type === 'item') void only.run();
    return;
  }
  contextMenuStore.openContextMenu(native, entry.items);
}

function currentWidths(): Record<string, number> {
  return tab()?.state.columnWidths ?? {};
}

// Re-measuring on every reload resized columns the user never dragged; measure only when the column set changes.
function settledWidthsFor(page: ReturnType<typeof getPage>): Record<string, number> {
  if (!page) return {};
  const key = page.columns.map((c) => c.name).join('\u0000');
  const settled = gridViewStore.settledWidthsFor(props.tabId);
  if (settled?.key === key) return settled.widths;
  const measured = initialWidths(page);
  // An empty page measures headers only; settling on that would pin later data to it.
  if (page.rowCount > 0) gridViewStore.setSettledWidths(props.tabId, key, measured);
  return measured;
}

function rebuildAndSetColumns(): void {
  if (!grid) return;
  const p = getPage(props.tabId);
  const order = p ? displayOrder(p) : [];
  grid.setColumns(buildColumns(p, order, currentWidths(), settledWidthsFor(p), rt()?.meta ?? null));
  // setColumns rebuilds every header (sort indicator divs included); restore the sort chevrons.
  syncSortIndicators();
}

// PK/FK badge and select zone are header DOM Column's static `name` cannot express; appended once per header cell build.
function onHeaderCellRendered(_e: unknown, args: OnHeaderCellRenderedEventArgs): void {
  const name = String(args.column.field ?? '');
  if (name === GUTTER_FIELD) return;
  // Fresh-render half of the `data-sort` mirror (see `syncSortIndicators`): covers a rebuild that discards the attribute.
  const sortTerm = currentSortTerms().find((t) => t.column === name);
  if (sortTerm) args.node.dataset.sort = sortTerm.direction;
  const p = getPage(props.tabId);
  const descriptor = p?.columns.find((c) => c.name === name);
  const label = keyLabelFor(descriptor, name, foreignKeyNamesFor(rt()?.meta ?? null));
  if (label) {
    const badge = document.createElement('span');
    badge.className = label === 'FK' ? HEADER_KEY_FK_CLASS : HEADER_KEY_CLASS;
    badge.textContent = label;
    args.node.appendChild(badge);
  }
  // Header body click selects the column; sorting only via the arrow. Zone stops propagation so SlickGrid's header click never fires.
  // Not `useEventListener`: `zone` lives outside setup()'s effect scope.
  const zone = document.createElement('span');
  zone.className = 'header-select-zone absolute inset-0 z-0';
  zone.dataset.testid = 'grid-header-select';
  zone.dataset.column = name;
  zone.dataset.colIndex = args.node.dataset.colIndex ?? '';
  zone.setAttribute('role', 'button');
  zone.setAttribute('aria-label', t('studio.grid.selectColumn.aria'));
  zone.addEventListener('click', (ev) => {
    ev.stopPropagation();
    const displayCol = Number(zone.dataset.colIndex);
    if (Number.isInteger(displayCol)) onHeaderSelectClick(displayCol, ev as MouseEvent);
  });
  args.node.appendChild(zone);

  // Reuses SlickGrid's `.slick-sort-indicator` as the click target; slickTheme.css gives it a permanent width.
  const sortIndicator = args.node.querySelector<HTMLElement>('.slick-sort-indicator');
  if (sortIndicator) {
    sortIndicator.dataset.testid = 'grid-header-sort';
    sortIndicator.setAttribute('role', 'button');
    sortIndicator.setAttribute('aria-label', t('studio.grid.sortBy.aria', { name }));
    sortIndicator.tabIndex = 0;
    sortIndicator.addEventListener('click', (ev) => {
      ev.stopPropagation();
      cycleSortFor(name);
    });
  }
}

// Intentionally empty: nothing outlives the header cell's subtree.
function onBeforeHeaderCellDestroy(_e: unknown, _args: OnBeforeHeaderCellDestroyEventArgs): void {}

// Feeds `setSortColumns` from a watch, not a computed: imperative.
function currentSortTerms(): { column: string; direction: 'asc' | 'desc' }[] {
  const t = tab();
  const sort = t?.state.sort;
  if (!sort) return [];
  const p = getPage(props.tabId);
  const order = p ? resolveColumnOrder(p, t.state.columnOrder ?? null) : [];
  if (sort.kind === 'structured') return sort.terms;
  return parseTextSortTerms(sort.text, order);
}
function syncSortIndicators(): void {
  if (!grid) return;
  const terms = currentSortTerms();
  grid.setSortColumns(
    terms.map((term) => ({ columnId: term.column, sortAsc: term.direction === 'asc' })),
  );
  // Direct-write half of the `data-sort` mirror: `setSortColumns` only toggles chevron classes, never rebuilds the header cell.
  for (const col of grid.getColumns()) {
    if (col.id === GUTTER_FIELD) continue;
    const node = grid.getHeaderColumn(col.id as string);
    if (!node) continue;
    const term = terms.find((t) => t.column === col.id);
    if (term) node.dataset.sort = term.direction;
    else delete node.dataset.sort;
  }
}

// Header body clicks never reach SlickGrid's native sort, so `grid.onSort` cannot fire; menu Sort items call `setSort` directly.
function cycleSortFor(name: string): void {
  const current = currentSortTerms().find((t) => t.column === name);
  if (!current) {
    void gridViewStore.setSort(props.tabId, {
      kind: 'structured',
      terms: [{ column: name, direction: 'asc' }],
    });
  } else if (current.direction === 'asc') {
    void gridViewStore.setSort(props.tabId, {
      kind: 'structured',
      terms: [{ column: name, direction: 'desc' }],
    });
  } else {
    void gridViewStore.setSort(props.tabId, null);
  }
}

// Corner selects one `range`, never `row`s (`isSelected` is O(rows): pushing the full range cost 80-130 ms on 1 000 x 61).
function onSelectAll(): void {
  if (!grid || !selectionModel) return;
  // Display row count: `SlickRange` is position-space, and under a search filter the page count adds spurious lines on copy.
  const displayRowCount = currentDisplayRows()?.length ?? getPage(props.tabId)?.rowCount ?? 0;
  const colCount = grid.getColumns().length - 1; // minus the gutter
  if (displayRowCount <= 0 || colCount <= 0) return;
  // Clears the model's ranges, SlickGrid's fill hash and `rt().selection`; also resets the flag.
  selectionModel.setSelectedRanges([]);
  const all = selectionFromRanges(
    [new SlickRange(0, 1, displayRowCount - 1, colCount)],
    false,
    null,
  );
  const entry = rt();
  if (!entry || !all) return;
  entry.selection = toPageRowSelection(all);
  selectAllActive.value = true;
}

function onHeaderClick(_e: unknown, args: OnHeaderClickEventArgs): void {
  if (args.column.id === GUTTER_FIELD) onSelectAll();
}

// Echo guard stops the columnWidths watch from calling setColumns and rebuilding every header and row mid-drag.
let suppressWidthEcho = false;
function onColumnsResized(): void {
  if (!grid) return;
  const t = tab();
  if (!t) return;
  const widths: Record<string, number> = { ...t.state.columnWidths };
  for (const col of grid.getColumns()) {
    if (col.id === GUTTER_FIELD || col.width === undefined) continue;
    widths[String(col.id)] = col.width;
  }
  suppressWidthEcho = true;
  tabsStore.patchDataTabState(props.tabId, { columnWidths: widths });
  suppressWidthEcho = false;
}

function toPageRowSelection(sel: Selection): Selection {
  if (!dataSource) return sel;
  const idx = {
    displayRows: currentDisplayRows(),
    pageRowCount: getPage(props.tabId)?.rowCount ?? 0,
  };
  const toPageRow = (pos: number) => rowAtDisplayPosition(idx, Math.max(0, pos));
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
function toPositionSelection(sel: Selection): Selection {
  const idx = {
    displayRows: currentDisplayRows(),
    pageRowCount: getPage(props.tabId)?.rowCount ?? 0,
  };
  const toPos = (row: number) => displayPositionOf(idx, row);
  switch (sel.kind) {
    case 'cell':
      return { ...sel, row: toPos(sel.row) };
    case 'range':
      return { ...sel, anchorRow: toPos(sel.anchorRow), row: toPos(sel.row) };
    case 'row':
      return { ...sel, rows: sel.rows.map(toPos) };
    default:
      return sel;
  }
}

// `selectedCellCssClass` paints from ranges recomputed only in `setSelectedRanges`, so a filter toggle leaves the highlight stale.
// Re-push translated ranges; a row outside the filter drops from a 'row' selection, a cell/range clears.
function refreshSelectionForFilterChange(): void {
  if (!grid || !selectionModel) return;
  const runtimeEntry = rt();
  const sel = runtimeEntry?.selection ?? null;
  if (!sel) return;
  const idx = {
    displayRows: currentDisplayRows(),
    pageRowCount: getPage(props.tabId)?.rowCount ?? 0,
  };

  let visibleSel: Selection | null;
  switch (sel.kind) {
    case 'cell':
      visibleSel = isRowVisible(idx, sel.row) ? sel : null;
      break;
    case 'range':
      visibleSel = isRowVisible(idx, sel.anchorRow) && isRowVisible(idx, sel.row) ? sel : null;
      break;
    case 'row': {
      const rows = sel.rows.filter((row) => isRowVisible(idx, row));
      visibleSel = rows.length > 0 ? { kind: 'row', rows } : null;
      break;
    }
    default:
      visibleSel = sel;
  }

  const displayRowCount = currentDisplayRows()?.length ?? getPage(props.tabId)?.rowCount ?? 0;
  const colCount = grid.getColumns().length - 1; // minus the gutter
  pendingSelectionKind = visibleSel?.kind === 'column' ? 'column' : null;
  // Both `setSelectedRanges` calls fire `onSelectedRangesChanged`, which re-derives `rt().selection`; only geometry needs pushing.
  selectionModel.setSelectedRanges(
    visibleSel
      ? rangesFromSelection(toPositionSelection(visibleSel), displayRowCount, colCount)
      : [],
  );
}

// Model owns geometry, `rt().selection` the meaning; fires on every `setSelectedRanges`.
function onSelectedRangesChanged(_e: unknown, ranges: SlickRange[]): void {
  const runtimeEntry = rt();
  if (!runtimeEntry) return;
  selectAllActive.value = false;
  const rowMode = selectionModel?.currentSelectionModeIsRow() ?? false;
  const kind = pendingSelectionKind;
  pendingSelectionKind = null;
  const posSel = selectionFromRanges(ranges, rowMode, kind);
  runtimeEntry.selection = posSel ? toPageRowSelection(posSel) : null;
}

// Pushes via `pendingSelectionKind` so the model and `rt().selection` cannot disagree.
function onHeaderSelectClick(displayCol: number, e: MouseEvent): void {
  if (!grid || !selectionModel) return;
  const sel = rt()?.selection;
  let cols: number[];
  if (e.shiftKey && colAnchor !== null) {
    const [a, b] = [colAnchor, displayCol].sort((x, y) => x - y);
    cols = [];
    for (let c = a; c <= b; c++) cols.push(c);
  } else if ((e.ctrlKey || e.metaKey) && sel?.kind === 'column') {
    cols = sel.cols.includes(displayCol)
      ? sel.cols.filter((c) => c !== displayCol)
      : [...sel.cols, displayCol];
    colAnchor = displayCol;
  } else {
    cols = [displayCol];
    colAnchor = displayCol;
  }
  const displayRowCount = currentDisplayRows()?.length ?? getPage(props.tabId)?.rowCount ?? 0;
  const colCount = grid.getColumns().length - 1; // minus the gutter
  pendingSelectionKind = 'column';
  selectionModel.setSelectedRanges(
    rangesFromSelection({ kind: 'column', cols }, displayRowCount, colCount),
  );
}

// The cell menu's "Edit" item and double-click/Enter share one editor, gated by onBeforeEditCell.
function startEditCell(row: number, displayCol: number): void {
  if (!grid || !dataSource) return;
  const idx = {
    displayRows: currentDisplayRows(),
    pageRowCount: getPage(props.tabId)?.rowCount ?? 0,
  };
  const pos = displayPositionOf(idx, row);
  grid.setActiveCell(pos, displayCol + 1, false, false, true);
  grid.editActiveCell();
}

// Not `startEditCell`: its `setActiveCell` suppresses `onActiveCellChanged`, but a new tab's first selection must
// fire it or the dock never appears.
function applyCellFocusRequest(req: CellFocusRequest): boolean {
  const p = getPage(props.tabId);
  if (!grid || !p || req.row >= p.rowCount) return false;
  const order = currentOrder();
  let displayCol = 0;
  for (let i = 0; i < order.length; i++) {
    const pageCol = pageColumnIndexFor(p, order, i);
    const col = pageCol >= 0 ? p.columns[pageCol] : undefined;
    if (col && !col.isPrimaryKey) {
      displayCol = i;
      break;
    }
  }
  const idx = { displayRows: currentDisplayRows(), pageRowCount: p.rowCount };
  grid.setActiveCell(displayPositionOf(idx, req.row), displayCol + 1, false, false, false);
  if (req.edit) grid.editActiveCell();
  return true;
}

// Shares one rule with the cell menu's `Edit` item (`disabled: editDisabled`).
function onBeforeEditCell(_e: SlickEventData, args: OnBeforeEditCellEventArgs): boolean {
  if (args.column.id === GUTTER_FIELD) return false;
  const item = args.item as RowHandle | undefined;
  if (item?.insertId !== undefined) return false;
  const row = item?.row ?? args.row ?? -1;
  if (!canEditTable() || isDeleted(row)) return false;
  const order = currentOrder();
  const displayCol = order.indexOf(String(args.column.field));
  if (displayCol < 0) return false;
  // The server computes generated columns; an UPDATE into one is refused at commit (Postgres/MySQL).
  const p = getPage(props.tabId);
  const pageCol = p ? pageColumnIndexFor(p, order, displayCol) : -1;
  if (pageCol >= 0 && p?.columns[pageCol]?.generated) return false;
  // Engine-truncated value: committing the buffer verbatim would overwrite the real value.
  if (displayCell(row, displayCol).truncated) return false;
  return true;
}

// One delegated listener each on the grid root for the insert region's `<input>`s. `data-column` is
// on the cell (`cellAttrs`) and `data-insert-id` on the row (`tagRenderedRows`).
function insertInputTarget(
  e: Event,
): { insertId: string; column: string; input: HTMLInputElement } | null {
  const input = e.target;
  if (!(input instanceof HTMLInputElement) || input.dataset.testid !== 'grid-cell-insert-input') {
    return null;
  }
  const insertId = input.closest<HTMLElement>('[data-insert-id]')?.dataset.insertId;
  const column = input.closest<HTMLElement>('.slick-cell[data-column]')?.dataset.column;
  return insertId && column ? { insertId, column, input } : null;
}

// The dock stages by page-row index; after a reload that index names a different record.
function dockPageStale(published: ReturnType<typeof getPage>): boolean {
  if (getPage(props.tabId) === published) return false;
  gridViewStore.setActionError(props.tabId, t('studio.grid.editNotStaged.error'));
  return true;
}

function isGeneratedColumn(name: string): boolean {
  return getPage(props.tabId)?.columns.some((c) => c.name === name && c.generated) ?? false;
}

function onInsertGridInput(e: Event): void {
  const hit = insertInputTarget(e);
  if (!hit || isGeneratedColumn(hit.column)) return;
  pendingChangesStore.stageInsertValue(props.tabId, hit.insertId, hit.column, hit.input.value);
}

function onInsertGridKeydown(e: KeyboardEvent): void {
  if (!insertInputTarget(e)) return;
  wrapSelectionOnType(e);
}

// Right-click inside the selection acts on all of it; outside, it replaces the selection first.
// `setActiveCell` on the gutter lets the model compute the row range and keep `_activeSelectionIsRow` right.
function onGutterContextMenu(row: number, e: MouseEvent): void {
  const p = getPage(props.tabId);
  if (!p || row >= p.rowCount) return; // pending insert rows have no row menu yet
  const sel = rt()?.selection;
  const inSelection = sel?.kind === 'row' && sel.rows.includes(row);
  if (!inSelection && grid) {
    const idx = { displayRows: currentDisplayRows(), pageRowCount: p.rowCount };
    grid.setActiveCell(displayPositionOf(idx, row), 0, false, false, false);
  }
  const rows = inSelection && sel.kind === 'row' ? sel.rows : [row];
  contextMenuStore.openContextMenu(
    e,
    rowMenu({
      tabId: props.tabId,
      rows,
      qualifiedName: qualifiedName(),
      snapshot: rowSnapshot,
      canEdit: canEditTable(),
      canDelete: canDeleteRows(),
      dialect: currentDialect(),
      selectionKind: 'row',
    }),
  );
}

// `setActiveCell` is not cosmetic: `handleActiveCellChange` turns it into `setSelectedRanges([one cell])`, wiping the
// selection.

function onCellContextMenu(row: number, displayCol: number, e: MouseEvent): void {
  const order = currentOrder();
  const priorSel = rt()?.selection;
  const covers = selectionCovers(priorSel, row, displayCol);
  if (grid && dataSource && !covers) {
    const idx = {
      displayRows: currentDisplayRows(),
      pageRowCount: getPage(props.tabId)?.rowCount ?? 0,
    };
    grid.setActiveCell(displayPositionOf(idx, row), displayCol + 1, false, false, false);
  } else if (priorSel && priorSel.kind !== 'cell') {
    // Inside a multi-cell selection act on all of it via rowMenu(); cellMenu() would copy or delete one cell/row.
    contextMenuStore.openContextMenu(
      e,
      rowMenu({
        tabId: props.tabId,
        rows: rowsForSelection(priorSel, currentDisplayRows(), getPage(props.tabId)?.rowCount ?? 0),
        qualifiedName: qualifiedName(),
        snapshot: rowSnapshot,
        canEdit: canEditTable(),
        canDelete: canDeleteRows(),
        dialect: currentDialect(),
        selectionKind: priorSel.kind,
      }),
    );
    return;
  }
  const dc = displayCell(row, displayCol);
  // Raw (non-masked) values for the filter/FK literals this menu builds; `dc` (masking-aware) stays the source for Copy.
  const rawDc = rvDisplayCell(props.tabId, getPage(props.tabId), order, row, displayCol);
  const rawSnap = rvRowSnapshot(props.tabId, getPage(props.tabId), order, row);
  const name = order[displayCol] ?? '';
  const t = tab();
  const p = getPage(props.tabId);
  const pageCol = p ? pageColumnIndexFor(p, order, displayCol) : -1;
  contextMenuStore.openContextMenu(
    e,
    cellMenu({
      tabId: props.tabId,
      row,
      columnName: name,
      isNull: dc.isNull,
      text: dc.text,
      copy: (format) => selectionText({ kind: 'cell', row, col: displayCol }, format, copySource()),
      dialect: currentDialect(),
      canEdit: canEditTable(),
      canDelete: canDeleteRows(),
      isDeleted: isDeleted(row),
      isGenerated: pageCol >= 0 ? (p?.columns[pageCol]?.generated ?? false) : false,
      truncated: rawDc.truncated,
      startEdit: () => startEditCell(row, displayCol),
      onPaste: () => void onPaste(),
      meta: rt()?.meta ?? null,
      connectionId: t?.connectionId ?? '',
      rowValues: rawSnap.values,
      numericColumns: numericNavColumns(p, navColumns),
    }),
  );
}

// A header right-click keeps the selection: headerMenu() items read no selection state, and pushing a range would wipe it.
function onHeaderContextMenuHandler(displayCol: number, e: MouseEvent): void {
  const order = currentOrder();
  const name = order[displayCol] ?? '';
  contextMenuStore.openContextMenu(
    e,
    headerMenu({
      tabId: props.tabId,
      columnName: name,
      currentSort: currentSortTerms().find((t) => t.column === name)?.direction ?? null,
      currentProjection: tab()?.state.projection ?? null,
      allColumnNames: getPage(props.tabId)?.columns.map((c) => c.name) ?? [],
      columnValues: () => columnValuesFor(displayCol),
      connectionId: tab()?.connectionId ?? '',
    }),
  );
}

// `handleContextMenu` resolves nothing and does not prevent the native menu; args are `{}` (resolve
// the cell with getCellFromEvent). SlickGrid swallows a right-click on the cell being edited.
function onGridContextMenu(e: SlickEventData): void {
  if (!grid || !dataSource) return;
  const hit = grid.getCellFromEvent(e);
  if (!hit) return;
  e.preventDefault();
  const pageRow = dataSource.getItem(hit.row).row;
  const nativeLike = e as unknown as MouseEvent;
  if (hit.cell === 0) onGutterContextMenu(pageRow, nativeLike);
  else onCellContextMenu(pageRow, hit.cell - 1, nativeLike);
}

function onGridHeaderContextMenu(e: SlickEventData, args: { column: KiraColumn }): void {
  if (args.column.id === GUTTER_FIELD) return;
  e.preventDefault();
  const displayCol = currentOrder().indexOf(String(args.column.field));
  if (displayCol < 0) return;
  onHeaderContextMenuHandler(displayCol, e as unknown as MouseEvent);
}

// Keyboard copy and every Copy menu item read through this one source.
function copySource(): CopySource {
  const order = currentOrder();
  return {
    cellAt: displayCell,
    rowSnapshot,
    columnName: (col) => order[col] ?? '',
    rowsInSpan: (r0, r1) => visibleRowsInSpan(currentDisplayRows(), r0, r1),
    allRows: () => rowsForColumnOps(getPage(props.tabId)?.rowCount ?? 0),
    insertTarget: { qualifiedName: qualifiedName(), dialect: currentDialect() },
  };
}

// Local, DOM-focus-scoped copy/paste, never a native Electron accelerator.
function onCopy(): void {
  const sel = rt()?.selection;
  if (!sel || !getPage(props.tabId)) return;
  const source = copySource();
  const truncated = truncatedCellCount(sel, source);
  void copyAndAnnounce(
    selectionText(sel, 'tsv', source),
    truncated > 0
      ? t('studio.copy.truncated.announce', { count: truncated })
      : t('studio.copy.selection.announce'),
  );
}

// TSV if tab, else CSV, from the selection anchor across display column order. Rows past the loaded page become
// pending inserts (reusing one staged at that row).
async function onPaste(): Promise<void> {
  if (!canEditTable()) return;
  const sel = rt()?.selection;
  const p = getPage(props.tabId);
  if (!sel || !p) return;
  if (sel.kind !== 'cell' && sel.kind !== 'range' && sel.kind !== 'row') return;

  let clipboardText: string;
  try {
    clipboardText = await readClipboardText();
  } catch {
    return;
  }
  if (!clipboardText) return;
  // The readText await can outlast a reload, selection change, mask toggle or tab close; staging by
  // captured page-row indices would then hit the wrong record.
  if (!grid || getPage(props.tabId) !== p || rt()?.selection !== sel || !canEditTable()) return;

  const parsed = parseDelimited(clipboardText);
  const columns = currentOrder();
  const target = resolvePasteTarget(sel, p, currentDisplayRows(), parsed.length);
  const insertRows = applyPastedCells(props.tabId, p, columns, target, parsed);

  // Paste into a staged insert row updates `values` without changing `inserts.length`, so the count watch misses it.
  // Safe: no input holds focus. `setState` covers a tab's first insert (captured as a plain `[]`).
  if (insertRows.size > 0 && grid && dataSource) {
    dataSource.setState(dataSourceState(p, currentOrder()));
    grid.updateRowCount();
    const idx = { displayRows: currentDisplayRows(), pageRowCount: p.rowCount };
    for (const row of insertRows) grid.invalidateRow(displayPositionOf(idx, row));
    grid.render();
  }
}

function clearSelectedCells(sel: Selection): void {
  const page = getPage(props.tabId);
  if (!page || !canEditTable()) return;
  const order = currentOrder();
  const cols =
    sel.kind === 'cell'
      ? [sel.col]
      : sel.kind === 'range'
        ? Array.from({ length: sel.col - sel.anchorCol + 1 }, (_, i) => sel.anchorCol + i)
        : sel.kind === 'column'
          ? sel.cols
          : [];
  const rows = rowsForSelection(sel, currentDisplayRows(), page.rowCount);
  const refused = new Set<string>();
  for (const col of cols) {
    const name = order[col] ?? '';
    const descriptor = page.columns[pageColumnIndexFor(page, order, col)];
    if (!descriptor || descriptor.generated) continue;
    if (!descriptor.nullable) {
      refused.add(name);
      continue;
    }
    for (const row of rows) pendingChangesStore.stageNull(props.tabId, row, name);
  }
  if (refused.size > 0) {
    gridViewStore.setActionError(
      props.tabId,
      t('studio.grid.setNull.error', { columns: [...refused].join(', ') }),
    );
  }
}

// Runs before SlickGrid's default handling; wins via `stopImmediatePropagation` on branches it owns.
function onKeydown(e: SlickEventData): void {
  const runtimeEntry = rt();
  if (!runtimeEntry) return;

  const _key = (e.key ?? '').toLowerCase();
  // The cell editor and insert-row inputs sit under SlickGrid's keydown handler; copy and paste there stay native.
  const native = e.getNativeEvent<KeyboardEvent>();
  const target = native.target;
  const inTextControl =
    target instanceof HTMLInputElement ||
    target instanceof HTMLTextAreaElement ||
    (target instanceof HTMLElement && target.isContentEditable);
  if (shortcutFor(native, ['grid.copy']) !== null && !inTextControl) {
    e.preventDefault();
    e.stopImmediatePropagation();
    onCopy();
    return;
  }
  if (shortcutFor(native, ['grid.paste']) !== null && !inTextControl) {
    e.preventDefault();
    e.stopImmediatePropagation();
    void onPaste();
    return;
  }

  // `matchesShortcut` reads `.code`, which SlickEventData's constructor does not copy: test the native event.
  const nativeLike = e.getNativeEvent<KeyboardEvent>();

  // Via rowMenu() so the printed shortcut and the action cannot drift, `disabled: !canEdit` included.
  // Row selection only: only a gutter/row selection names unambiguous rows.
  const duplicateShortcut = shortcutFor(nativeLike, ['grid.duplicateRows']);
  if (duplicateShortcut && runtimeEntry.selection?.kind === 'row') {
    const { rows } = runtimeEntry.selection;
    const ran = runMenuShortcut(
      rowMenu({
        tabId: props.tabId,
        rows,
        qualifiedName: qualifiedName(),
        snapshot: rowSnapshot,
        canEdit: canEditTable(),
        canDelete: canDeleteRows(),
        dialect: currentDialect(),
        selectionKind: 'row',
      }),
      duplicateShortcut,
    );
    if (ran) {
      e.preventDefault();
      e.stopImmediatePropagation();
    }
    return;
  }

  // Shares `rowsForSelection` with `onGridContextMenu` so the Delete shortcut and right-click Delete cannot disagree.
  const deleteShortcut = shortcutFor(nativeLike, ['grid.deleteRows']);
  const sel = runtimeEntry.selection;
  // Delete on cells clears them to NULL like the cell menu's Set NULL;
  // a NOT NULL column is refused visibly instead of staging a value the server rejects.
  const plainDelete =
    (native.key === 'Delete' || native.key === 'Backspace') &&
    !native.ctrlKey &&
    !native.metaKey &&
    !native.altKey &&
    !native.shiftKey;
  if (plainDelete && sel && sel.kind !== 'row' && !inTextControl) {
    e.preventDefault();
    e.stopImmediatePropagation();
    clearSelectedCells(sel);
    return;
  }
  if (deleteShortcut && sel) {
    const rows = rowsForSelection(sel, currentDisplayRows(), getPage(props.tabId)?.rowCount ?? 0);
    if (rows.length === 0) return;
    const ran = runMenuShortcut(
      rowMenu({
        tabId: props.tabId,
        rows,
        qualifiedName: qualifiedName(),
        snapshot: rowSnapshot,
        canEdit: canEditTable(),
        canDelete: canDeleteRows(),
        dialect: currentDialect(),
        selectionKind: sel.kind,
      }),
      deleteShortcut,
    );
    if (ran) {
      e.preventDefault();
      e.stopImmediatePropagation();
    }
  }
}

onMounted(() => {
  const el = rootRef.value;
  if (!el) return;
  gridRootEl = el;

  const t = tab();
  const p = getPage(props.tabId);
  const order = p ? displayOrder(p) : [];
  lastAppliedPage = p;
  lastAppliedOrderKey = order.join('\u0000');
  formatterCtx.rowNumberBase = t ? t.state.pageIndex * t.state.pageSize : 0;
  // Meta may already be loaded at mount (reopened tab); the `rt()?.meta` watch fires only on a change.
  navColumns = navColumnsFor(rt()?.meta ?? null);

  // The host remounts on every tab switch, resetting mask state: re-fold synchronously or
  // `dataSourceState()` bakes in an `undefined` transform under an "on" toggle.
  refreshMaskFolding();

  dataSource = createGridDataSource(dataSourceState(p, order));

  // slickTheme.css's `.slick-header-column` reads it; set on `el` so every header inherits it.
  el.style.setProperty('--kira-header-row-height', `${rowHeight.value}px`);

  // A grid-constructed `KiraCellEditor` cannot close over tabId/displayCell, so both callbacks re-resolve state per call.
  editorCtx.readValue = (row, name) => displayCell(row, currentOrder().indexOf(name));
  editorCtx.commit = (row, name, value) =>
    pendingChangesStore.stageEdit(props.tabId, row, name, value);

  // Compat shim only. Bind to `dataSource.extractValue`, not a closure: the option is fixed at construction.
  grid = new KiraSlickGrid(
    el,
    dataSource as CustomDataView<RowHandle>,
    buildColumns(p, order, currentWidths(), settledWidthsFor(p), rt()?.meta ?? null),
    {
      rowHeight: rowHeight.value,
      // Tristate with `multiColumnSort: false` is the header click cycle; the separate span renders the ORDER BY badge.
      tristateMultiColumnSort: true,
      multiColumnSort: false,
      numberedMultiColumnSort: true,
      sortColNumberInSeparateSpan: true,
      // Reorder goes through ColumnsMenu.vue; slickgrid 6's native header drag stays off.
      enableColumnReorder: false,
      // Cell text is untrusted database content; this removes the innerHTML branch.
      enableHtmlRendering: false,
      // Widths come from columns.ts; leaving autosizeColumns() unused also keeps getCellValue off the render path.
      autosizeColsMode: GridAutosizeColsMode.LegacyOff,
      // SlickGrid's highlight layer is the selection paint; its O(area) hash cost is gated, not avoided.
      selectedCellCssClass: 'kira-cell-selected',
      // Ctrl/shift disjoint *row* selection (SlickHybridSelectionModel's row branch); the default, stated explicitly.
      multiSelect: true,
      // slickgrid 6 renders large jumps synchronously (0); keep v5's 10 ms throttle (budgets.spec.ts). The sticky
      // gutter is per-row `position: sticky`, not v6 pinning.
      scrollRenderThrottling: 10,
      // SlickGrid's wheel handler quantizes ticks to `deltaY * rowHeight`, discarding WebKit's native momentum;
      // native `overflow:auto` + `scroll` suffice.
      enableMouseWheelScrollHandler: false,
      // Immediate render per large-delta scroll tick stutters a macOS fling; the default defers to the 10 ms throttle.
      // Construction-time only.
      forceSyncScrolling: false,
      // The data source indexes display positions, so arrow navigation and Enter-to-edit come for free.
      enableCellNavigation: true,
      enableAddRow: false,
      // Live via `setOptions` alone: SlickGrid reads `_options.editable` per edit attempt, no invalidate/render needed.
      editable: canEditTable(),
      // Typing over a selected cell never opens its editor; only double-click or Enter does.
      autoEdit: false,
      autoCommitEdit: true,
      asyncEditorLoading: false,
      editorCellNavOnLRKeys: false,
      explicitInitialization: true,
      dataItemColumnValueExtractor: (item: RowHandle, columnDef: KiraColumn) =>
        dataSource?.extractValue(item, String(columnDef.field)),
    },
  );
  attachScrollProbes(grid, scrollVelocityTracker, () => scrollEventSeq);

  selectionModel = createHybridSelectionModel(GUTTER_FIELD);
  grid.setSelectionModel(selectionModel);

  eventHandler = new SlickEventHandler();
  eventHandler.subscribe(grid.onRendered, tagRenderedRows);
  eventHandler.subscribe(grid.onRendered, onGridRendered);
  eventHandler.subscribe(grid.onHeaderCellRendered, onHeaderCellRendered);
  eventHandler.subscribe(grid.onBeforeHeaderCellDestroy, onBeforeHeaderCellDestroy);
  // No `grid.onSort` subscription: sorting never goes through SlickGrid's native click-to-sort (see cycleSortFor).
  eventHandler.subscribe(grid.onHeaderClick, onHeaderClick);
  eventHandler.subscribe(grid.onContextMenu, onGridContextMenu);
  eventHandler.subscribe(grid.onHeaderContextMenu, onGridHeaderContextMenu);
  eventHandler.subscribe(grid.onColumnsResized, onColumnsResized);
  eventHandler.subscribe(grid.onKeyDown, onKeydown);
  eventHandler.subscribe(grid.onBeforeEditCell, onBeforeEditCell);
  eventHandler.subscribe(grid.onClick, onGridClick);
  eventHandler.subscribe(selectionModel.onSelectedRangesChanged, onSelectedRangesChanged);
  subscribeRangeSelecting(eventHandler, selectionModel, onCellRangeSelecting);

  // Explicit init after the subscriptions: the header build fires `onHeaderCellRendered`, or the first headers miss badges.
  grid.init();

  headerRowEls.value = Array.from(el.querySelectorAll<HTMLElement>('.slick-header-columns'));

  viewportEl = grid.getViewportNode() ?? null;
  if (viewportEl && t) {
    viewportEl.scrollTop = t.state.scrollTop;
    viewportEl.scrollLeft = t.state.scrollLeft;
  }
  if (viewportEl) {
    // Seed after the restored scroll position, before the first render: else `prevOffsetT` is 0 on a tab's first gesture
    // and velocity() takes its `!prevOffsetT` branch.
    scrollVelocityTracker.seed(viewportEl.scrollTop, performance.now());
  }
  grid.render();
  syncSortIndicators();
  // A remounted host may land on a tab with a completed search; it needs the initial sync other CSS layers get from `grid.render()`.
  refreshSearchLayer();

  // Not useEventListener here and below: registration order against SlickGrid's scroll listener is
  // load-bearing for the velocity sampler, and onUnmounted removes these in a hand-ordered position.
  if (viewportEl) {
    scrollTrace.registerGrid(viewportEl, '.grid-canvas .slick-row');
    viewportEl.addEventListener('scroll', onViewportScroll, { passive: true });
    viewportEl.addEventListener('scroll', onViewportScrollPersist, { passive: true });
  }

  // Delegated on the stable grid root (`viewportEl` is reassigned): an insert `<input>` needs `keydown` at any scroll position.
  el.addEventListener('input', onInsertGridInput);
  el.addEventListener('keydown', onInsertGridKeydown);

  // A ResizeObserver coalesces to one notification per frame and `resizeCanvas()` is cheap, so no debounce.
  resizeObserver = new ResizeObserver(() => {
    grid?.resizeCanvas();
  });
  resizeObserver.observe(el);

  // A pending editReferencedRow() request may wait for this tab: its first load comes from `setFilter`,
  // and DataView.vue's mount `load()` is skipped, so no `pageVersion` change fires.
  registerGridHost(props.tabId, applyCellFocusRequest);
  registerOpenEditFlush(props.tabId, () => grid?.getEditorLock().commitCurrentEdit());
  const pendingFocus = consumeCellFocus(props.tabId);
  if (pendingFocus && !applyCellFocusRequest(pendingFocus) && !getPage(props.tabId)) {
    requestCellFocus(props.tabId, pendingFocus);
  }

  // The remount emptied maskTagCache: render tag-less now, fill tags after the fresh HMAC pass.
  if (maskPreviewOn()) refreshMaskTagsAndRerender();
});

onUnmounted(() => {
  // Order matters: stop everything that could fire into a half-torn-down grid first.
  closeFkPreview();
  unregisterGridHost(props.tabId);
  unregisterOpenEditFlush(props.tabId);
  resizeObserver?.disconnect();
  resizeObserver = null;
  persistScroll.cancel();
  if (viewportEl) {
    viewportEl.removeEventListener('scroll', onViewportScroll);
    viewportEl.removeEventListener('scroll', onViewportScrollPersist);
    scrollTrace.unregisterGrid(viewportEl);
  }
  gridRootEl?.removeEventListener('input', onInsertGridInput);
  gridRootEl?.removeEventListener('keydown', onInsertGridKeydown);
  gridRootEl = null;
  headerRowEls.value = [];
  eventHandler?.unsubscribeAll();
  eventHandler = null;
  // `grid.destroy()` does not call `selectionModel?.destroy()` (only its registered `_selector`
  // plugin); its `_eventHandler.unsubscribeAll()` needs this call before the grid goes away.
  selectionModel?.destroy();
  selectionModel = null;
  // `true` nulls SlickGrid's ~60 internal element refs.
  grid?.destroy(true);
  grid = null;
  dataSource = null;
  viewportEl = null;
  // `editorCtx` (editor.ts) is a module-level singleton; reset so this mount's closures are not
  // retained after the last data tab closes.
  editorCtx.readValue = () => ({ text: '', isNull: true });
  editorCtx.commit = () => {};
});

// Returns whether it rebuilt: pageVersion counts every tab's loads and closes; rebuilding for another tab's would
// destroy an open editor and mis-consume a pending focus request.
function applyPageAndOrder(): boolean {
  if (!grid || !dataSource) return false;
  const p = getPage(props.tabId);
  const t = tab();
  const order = p ? displayOrder(p) : [];
  const orderKey = order.join('\u0000');
  if (p === lastAppliedPage && orderKey === lastAppliedOrderKey) return false;
  lastAppliedPage = p;
  lastAppliedOrderKey = orderKey;
  formatterCtx.rowNumberBase = t ? t.state.pageIndex * t.state.pageSize : 0;
  dataSource.setState(dataSourceState(p, order));
  grid.setColumns(buildColumns(p, order, currentWidths(), settledWidthsFor(p), rt()?.meta ?? null));
  grid.updateRowCount();
  grid.invalidateAllRows();
  // The rendered band can equal the pre-reload band (reload often lands at scrollTop 0), fooling onGridRendered's
  // band check; the sentinel forces a refresh.
  lastCssLayerBand = { start: 0, end: -1 };
  grid.render();
  syncSortIndicators();
  refreshSearchLayer();
  return true;
}

// Columns menu commits a reorder without reload. setColumns destroys an open inline editor (stage it first).
watch(
  () => tab()?.state.columnOrder,
  () => {
    flushOpenEdit(props.tabId);
    selectionModel?.setSelectedRanges([]);
    applyPageAndOrder();
  },
);

watch(
  () => pageVersion.n,
  () => {
    if (!applyPageAndOrder()) return;
    // A pending focus request (host unregistered, or no matching page at request time) can now be satisfied.
    const pendingFocus = consumeCellFocus(props.tabId);
    // A page without the referenced row (deleted) drops the request so a later load cannot consume it.
    if (pendingFocus && !applyCellFocusRequest(pendingFocus) && !getPage(props.tabId)) {
      requestCellFocus(props.tabId, pendingFocus);
    }

    // New page, new distinct values: the tag cache is stale; refill after the async HMAC pass.
    if (maskPreviewOn()) refreshMaskTagsAndRerender();
  },
);

// `kira-search` is not band-scoped, so a changed `matchedRows(tabId)` needs its own refresh beside the state swap.
watch(
  () => currentDisplayRows(),
  () => {
    if (!grid || !dataSource) return;
    const p = getPage(props.tabId);
    dataSource.setState(dataSourceState(p, currentOrder()));
    grid.updateRowCount();
    grid.invalidateAllRows();
    lastCssLayerBand = { start: 0, end: -1 };
    grid.render();
    refreshSearchLayer();
    // The model's ranges go stale when the filter renumbers rows; re-push before anything reads `rt().selection`.
    refreshSelectionForFilterChange();
  },
);

// `kira-search` trigger: result identity, current index and pending, not the matches (`computeSearchHashes` rebuilds the hash).
watch(
  () => {
    const entry = searchState[props.tabId];
    return entry ? `${entry.matches.length}:${entry.index}:${entry.pending ? 1 : 0}` : '';
  },
  () => refreshSearchLayer(),
);

// Insert count changes independent of `pageVersion`. Full invalidation is safe: `stageInsertValue` mutates `values`
// in place, never `p.inserts`, so this never fires mid-typing.
let lastInsertCount = 0;
watch(
  () => pendingChangesStore.pendingFor(props.tabId)?.inserts.length ?? 0,
  (count) => {
    if (!grid || !dataSource) return;
    const p = getPage(props.tabId);
    dataSource.setState(dataSourceState(p, currentOrder()));
    grid.updateRowCount();
    const base = currentDisplayRows()?.length ?? p?.rowCount ?? 0;
    const end = base + Math.max(count, lastInsertCount) - 1;
    const lastInsertCountBefore = lastInsertCount;
    lastInsertCount = count;
    for (let pos = base; pos <= end; pos++) grid.invalidateRow(pos);
    grid.render();
    // Scroll to a new insert past a tall loaded page; growth only, a discard must not scroll.
    if (count > lastInsertCountBefore) grid.scrollRowIntoView(end);
  },
);

subscribeRowHeight(rowHeight, () => grid, rootRef);

watch(canEditTableReactive, (editable) => {
  grid?.setOptions({ editable });
});
// Insert inputs are plain DOM the formatter built before the commit started.
watch(
  () => pendingChangesStore.isCommitting(props.tabId) || gridViewStore.isStale(props.tabId),
  (locked) => {
    for (const input of gridRootEl?.querySelectorAll<HTMLInputElement>(
      'input[data-testid="grid-cell-insert-input"]',
    ) ?? []) {
      const column = input.closest<HTMLElement>('.slick-cell[data-column]')?.dataset.column ?? '';
      input.readOnly = locked || isGeneratedColumn(column);
    }
  },
);

// `runtime` is reactive, so no `pageVersion.n` read. `setState` swaps the extractor; invalidate and render must follow.
// Watches `maskRulesQuery.data` too: marking a column PII during preview would leave `maskRulesByColumn` stale.
watch([() => rt()?.maskPreview, () => maskRulesQuery.data.value], async () => {
  foldMaskRulesOnly();
  try {
    await refreshMaskTagCache();
  } catch (err) {
    // Fail closed: turn preview off, surface why, still render. `setMaskPreview(false)` re-fires this watch once.
    gridViewStore.setMaskPreview(props.tabId, false);
    gridViewStore.setActionError(props.tabId, errorText(err));
  }
  if (!grid || !dataSource) return;
  const p = getPage(props.tabId);
  dataSource.setState(dataSourceState(p, currentOrder()));
  grid.invalidateAllRows();
  grid.render();
});

// Cell editor dock's target: the selection callbacks keep `rt().selection` current but never tell the dock (`state/cellSelection.ts`).
function selectionTarget(): { row: number; col: number } | null {
  const sel = rt()?.selection;
  if (!sel) return null;
  if (sel.kind === 'cell') return { row: sel.row, col: sel.col };
  if (sel.kind === 'range' && sel.anchorRow === sel.row && sel.anchorCol === sel.col) {
    return { row: sel.row, col: sel.col };
  }
  return null;
}
watch(
  // `maskPreview` and pending-delete republish the dock: else it offers Save against a refused row.
  [
    () => rt()?.selection,
    () => pageVersion.n,
    () => props.tabId,
    () => rt()?.maskPreview,
    () => {
      const t = selectionTarget();
      return t ? isDeleted(t.row) : false;
    },
    () => pendingChangesStore.isCommitting(props.tabId),
    () => gridViewStore.isStale(props.tabId),
    // Staging or discarding the selected cell republishes, so the dock's value and diff base follow it.
    () => {
      const p = getPage(props.tabId);
      const t = selectionTarget();
      if (!p || !t) return undefined;
      const column = p.columns[pageColumnIndexFor(p, currentOrder(), t.col)];
      return column ? pendingChangesStore.stagedValue(props.tabId, t.row, column.name) : undefined;
    },
  ],
  () => {
    const p = getPage(props.tabId);
    const t = tab();
    const target = selectionTarget();
    if (!p || !t || !target || target.row < 0 || target.row >= p.rowCount) {
      cellSelectionStore.clearSelectedCellFor(props.tabId);
      return;
    }
    const order = currentOrder();
    const pageCol = pageColumnIndexFor(p, order, target.col);
    if (pageCol < 0) {
      cellSelectionStore.clearSelectedCellFor(props.tabId);
      return;
    }
    const view = displayCell(target.row, target.col);
    const column = p.columns[pageCol];
    if (!column) {
      cellSelectionStore.clearSelectedCellFor(props.tabId);
      return;
    }
    const targetRow = target.row;
    // `displayCell()` already masks when preview is on, so `view.text` is masked; the panel only needs the `masked` flag.
    const masked =
      !view.isNull && maskPreviewOn() && maskRulesByColumn.has(column.name.toLowerCase());
    const selected: SelectedCell = {
      tabId: props.tabId,
      connectionId: t.connectionId,
      path: t.path,
      columnIndex: pageCol,
      column,
      row: targetRow,
      value: view.isNull ? null : view.text,
      original: masked
        ? undefined
        : pendingChangesStore.stagedOriginal(props.tabId, targetRow, column.name),
      truncated: view.truncated,
      masked,
      hasPrimaryKey: hasPrimaryKey(),
      // Generated column: readOnlyReasonFor blocks the dock as onBeforeEditCell blocks inline edit.
      generated: column.generated,
      pendingDelete: isDeleted(targetRow),
      stale: gridViewStore.isStale(props.tabId),
      // Same eligibility as inline edit; `!column.generated` is defense in depth.
      onEdit:
        canEditTable() && !isDeleted(targetRow) && !column.generated
          ? (newValue: string) => {
              if (dockPageStale(p)) return;
              pendingChangesStore.stageEdit(props.tabId, targetRow, column.name, newValue);
            }
          : undefined,
      onRevert:
        canEditTable() && !isDeleted(targetRow)
          ? () => {
              if (dockPageStale(p)) return;
              pendingChangesStore.discardCellEdit(props.tabId, targetRow, column.name);
            }
          : undefined,
    };
    cellSelectionStore.publishSelectedCell(selected);
  },
  { immediate: true },
);

watch(
  () => settingsStore.appearanceVersion.n,
  () => {
    resetMeasureCtx();
    rebuildAndSetColumns();
    grid?.render();
  },
);

// A non-drag columnWidths change rebuilds the width bag; loadMeta resolves after the page, so badges need their own watch.
// `flush: 'sync'` is load-bearing for the echo guard: a default-flush watcher runs after `suppressWidthEcho` resets.
watch(
  () => tab()?.state.columnWidths,
  () => {
    if (suppressWidthEcho) return;
    rebuildAndSetColumns();
    grid?.render();
  },
  { flush: 'sync' },
);
watch(
  () => rt()?.meta,
  () => {
    // Recomputed on a meta change only: the appearance/columnWidths watches do not change what is navigable.
    navColumns = navColumnsFor(rt()?.meta ?? null);
    rebuildAndSetColumns();
    grid?.render();
  },
);

// Every row seen staged, so a discard (which clears `p.edits`/`p.deletes` outside SlickGrid) knows
// which rows to invalidate back to page values.
let lastPendingRows = new Set<number>();

// The signature must be value-aware, not a count: re-editing a staged cell keeps the count and the grid shows the old value.
watch(
  () => {
    const { edits, deletes } = pendingChangesStore.pendingOnPage(props.tabId);
    let sig = '';
    for (const [row, changes] of edits) sig += `e${row}:${JSON.stringify(changes)};`;
    for (const row of deletes) sig += `d${row};`;
    return sig;
  },
  () => {
    refreshStagedLayer();
    // Extractor merges `stagedValue`; discard, delete toggle or reload-free commit changes `pendingRowClasses`
    // outside any commit path: invalidate newly and previously staged rows.
    if (!grid || !dataSource) return;
    const { edits, deletes } = pendingChangesStore.pendingOnPage(props.tabId);
    const rows = new Set<number>([...edits.keys(), ...deletes]);
    const touched = new Set<number>([...lastPendingRows, ...rows]);
    lastPendingRows = rows;
    if (touched.size === 0) return;
    const idx = {
      displayRows: currentDisplayRows(),
      pageRowCount: getPage(props.tabId)?.rowCount ?? 0,
    };
    for (const row of touched) grid.invalidateRow(displayPositionOf(idx, row));
    grid.render();
  },
);

defineExpose({
  /** Scrolls the grid to the named column. False when the grid does not render it. */
  revealColumn(name: string): boolean {
    const idx = currentOrder().indexOf(name);
    if (!grid || idx === -1) return false;
    grid.scrollColumnIntoView(idx + 1);
    return true;
  },
  /** `pageCol` is a page column index. False when that column is not rendered. */
  revealPageCell(row: number, pageCol: number): boolean {
    if (!grid) return false;
    const name = getPage(props.tabId)?.columns[pageCol]?.name;
    const idx = name === undefined ? -1 : currentOrder().indexOf(name);
    if (idx === -1) return false;
    const di = {
      displayRows: currentDisplayRows(),
      pageRowCount: getPage(props.tabId)?.rowCount ?? 0,
    };
    grid.scrollCellIntoView(displayPositionOf(di, row), idx + 1);
    return true;
  },
  // `row` is a page row index, `col` a display column index; scrollCellIntoView wants a display position and a column
  // index counting the gutter in slot 0.
  scrollCellIntoView(row: number, col: number): void {
    if (!grid) return;
    const idx = {
      displayRows: currentDisplayRows(),
      pageRowCount: getPage(props.tabId)?.rowCount ?? 0,
    };
    grid.scrollCellIntoView(displayPositionOf(idx, row), col + 1);
  },
});
</script>

<template>
  <!-- The outer div positions the empty states; `rootRef` (inner `.slick-grid-mount`) is the only div SlickGrid touches,
     so an overlaid empty state is never wiped by its DOM writes. -->
  <div
    class="slick-grid-host relative h-full font-data text-kira-md text-fg"
    data-testid="data-grid"
    :class="{
      'kira-grid--row-coloring': settingsStore.appearance.rowColoring,
      'kira-select-all': selectAllActive,
    }"
  >
    <div ref="rootRef" class="slick-grid-mount h-full w-full"></div>
    <AttributeTooltip :container="headerRowEls" />
    <EmptyState
      v-if="showNoRows"
      class="no-rows absolute inset-0"
      data-testid="grid-no-rows"
      icon="table"
      :title="t('studio.common.noRows.empty')"
    />
    <SearchFilterNotice
      v-else-if="showNoMatchingRows"
      class="no-rows absolute inset-0"
      data-testid="grid-no-matching-rows"
      :filter-key="props.tabId"
      show-all-testid="grid-show-all-rows"
    />
    <FkPreviewPopover
      v-if="fkPreview"
      :x="fkPreview.x"
      :y="fkPreview.y"
      :entry="fkPreview.entry"
      :ctx="fkPreview.ctx"
      :source-tab-id="props.tabId"
      :open-in-new-tab="fkPreview.openInNewTab"
      @close="closeFkPreview"
    />
  </div>
</template>
