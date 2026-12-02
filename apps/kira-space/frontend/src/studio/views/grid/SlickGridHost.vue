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

// Vue host for SlickGrid, same shape as `CodeMirrorHost.vue`: one ref root div, the instance in a
// plain `let` (never ref/shallowRef/reactive: Vue must not proxy the grid, its rowsCache or DOM),
// constructed in onMounted, destroyed in onUnmounted.
const props = defineProps<{ tabId: string }>();

// `Column<T>`'s `field` is a recursive PathsToStringProps<T> that RowHandle cannot satisfy for
// arbitrary db column names; widened to `any` like the grid class.
// biome-ignore lint/suspicious/noExplicitAny: see comment above.
type KiraColumn = Column<any>;

function tab() {
  return tabsStore.findDataTab(props.tabId);
}

const { single: rowHeight } = useRowHeight();

// Plain non-reactive read at mount and on explicit page reload, not a live `watch` on search state.
function currentDisplayRows(): number[] | null {
  return matchedRows(props.tabId);
}

const GUTTER_FIELD = '__kira_gutter';

// Read fresh by the gutter formatter per cell. A plain object the host reassigns, never a Vue ref:
// the formatter runs during SlickGrid's render.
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

// Plain string for the common case (-> textContent). NULL and truncated fold into the cell's own
// className via SlickGrid's `FormatterResultWithText.addClasses`, so `.cell-null`/`.cell-truncated`
// land on `.slick-cell` itself and `.toolTip` becomes its `title`. `value` is what the grid's
// `dataItemColumnValueExtractor` returned: the CellView from the decode/cache/staged-edit
// pipeline, never re-derived here.
function cellFormatter(
  _row: number,
  _cell: number,
  value: unknown,
  columnDef: KiraColumn,
  dataContext: RowHandle,
): string | FormatterResultWithText | HTMLElement {
  const view = value as { text: string; isNull: boolean; truncated: boolean; masked?: boolean };
  // Only formatter that returns DOM, bounded to the insert region (typically 1-5 rows). Every
  // keystroke stages into pendingChanges via the root's delegated `input` listener (onMounted),
  // never back through this formatter, so a value survives a rebuild from the same staged state.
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
  // Cheap precheck only (a Set lookup, not the full `cellNavEntry` computed lazily by
  // `navEntryAt`): is the column fk-or-pk and the cell non-NULL. `.has-nav` tells
  // `placeNavButtonsForRenderedCells` which cells get a button; `.fk` only picks the icon glyph.
  const name = String(columnDef.field);
  const isFk = !view.isNull && navColumns.fk.has(name);
  const hasNav = isFk || (!view.isNull && navColumns.pk.has(name));
  const navClasses = hasNav ? (isFk ? 'fk has-nav' : 'has-nav') : '';
  if (view.isNull) return { text: nullCellText(), addClasses: 'cell-null' };
  // Keeps a user from misreading the preview as real data: `.cell-masked` mutes the `#TAG` suffix.
  // `view.masked` is true only from maskPreview.ts's transform, so this is a no-op with preview off.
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

// Writability/identity predicates for row-shortcut/copy/paste; plain functions, not `computed`s:
// every call site is an event handler outside the render path.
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
// This tab's masking preview toggle. Plain function for the same reason as `hasPrimaryKey`.
function maskPreviewOn(): boolean {
  return !!rt()?.maskPreview;
}

// Gates double-click/Enter inline edit. The toolbar's add/preview/commit/discard buttons gate on
// writability alone, never on hasPrimaryKey.
//
// `&& !maskPreviewOn()` is the whole edit lockout: committing a masked value into the database
// is the worst bug here. Every write path routes through this predicate: the `editable` grid
// option, `SelectedCell.onEdit`/`onRevert`, `cellFormatter`'s insert-row `<input>`, and `onPaste`.
// A stale page (connection lost, read under another session) locks the same paths through
// isWritable(); staged edits survive.
function canEditTable(): boolean {
  return isWritable() && hasPrimaryKey() && !!caps()?.canUpdate && !maskPreviewOn();
}
// Separate from canEditTable: an engine can offer one of canUpdate/canDelete without the other.
// `&& !maskPreviewOn()`: a row delete is a write against rows the user cannot read clearly.
function canDeleteRows(): boolean {
  return isWritable() && hasPrimaryKey() && !!caps()?.canDelete && !maskPreviewOn();
}

// A `computed` only to trigger the `editable` sync watch via `grid.setOptions`; canEditTable()
// stays a plain function (event-handler call sites). `pageVersion.n` is read explicitly because
// `page/store.ts`'s `pages` is a plain `Map`, and `pageVersion.n` is its reactive "page set/dropped"
// signal. Without it a grid mounted before its first page arrives (connect, then load) would stay
// `editable: false`.
const canEditTableReactive = computed(() => {
  void pageVersion.n;
  return canEditTable();
});

// Two empty states, overlaid as absolutely-positioned siblings over the always-mounted grid root:
// SlickGrid holds references to that root, so `v-if`-ing it away would unmount it mid-life.
// `computed`s are fine here: the template is outside SlickGrid's render path. `pageVersion.n` is
// read explicitly because `getPage()` is not reactive.
const showNoRows = computed(() => {
  void pageVersion.n;
  const p = getPage(props.tabId);
  return !!p && p.rowCount === 0;
});
// Zero matches is distinct from an empty table, but a pending insert row is work in progress, so
// it keeps the grid on screen even with zero real matches.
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

// Built locally from the path, never round-tripped to the engine; same as `qualifiedNameForPath`.
const QUALIFIED_KINDS = new Set(['schema', 'table', 'view', 'matview']);
function qualifiedName(): string {
  const t = tab();
  if (!t?.connectionId) return '';
  return decodePath(t.connectionId, t.path)
    .segments.filter((s) => QUALIFIED_KINDS.has(s.kind))
    .map((s) => s.name)
    .join('.');
}

// Current display column order, read fresh (not a computed: no Vue dependency may re-enter
// SlickGrid's imperative calls). Menu/clipboard/nav functions take it as a plain parameter.
function currentOrder(): string[] {
  const p = getPage(props.tabId);
  return p ? displayOrder(p) : [];
}

function displayOrder(p: TabularPage): string[] {
  return resolveColumnOrder(p, tab()?.state.columnOrder ?? null);
}

// Bind tabId/page/order to rowValues.ts's pure functions.
//
// The one place `displayCell` masks: every call site (SelectedCell publish watch, so the editor
// panel shows masked text; context-menu `text`/copy paths, so "copy follows display") reads
// through here, so a new call site inherits the rule. A staged edit (`view.staged`) is never
// masked: the toggle is disabled while `hasPending`, but the early return does not rely on that.
function displayCell(row: number, displayCol: number): DisplayCellView {
  const view = rvDisplayCell(props.tabId, getPage(props.tabId), currentOrder(), row, displayCol);
  if (view.staged || !maskPreviewOn() || maskRulesByColumn.size === 0) return view;
  const field = currentOrder()[displayCol];
  if (!field) return view;
  const masked = maskTransform(view, field);
  return { ...view, text: masked.text, isNull: masked.isNull, truncated: masked.truncated };
}
// "Copy follows display": row copy must not paste real values while the preview shows masked ones.
// Applies `displayCell`'s transform to rvRowSnapshot's values. `duplicateAsInsert` reads `cell()`
// directly but never runs while masked (`menu.ts`'s `disabled: !ctx.canEdit`).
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

// rowsForColumnOps/columnValuesFor bound to this file's displayRows/tabId/page/order.
function rowsForColumnOps(rowCount: number): number[] {
  return rvRowsForColumnOps(currentDisplayRows(), rowCount);
}
// "Copy follows display" for copy-column-values: rvColumnValuesFor reads rowValues.ts's unmasked
// `displayCell`, not this file's masking-aware wrapper.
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

// PK/FK stated as a label, never inferred from colour alone. A Set built once per buildColumns
// call, not per column.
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

// headerCellAttrs is a static attribute bag: `tooltipAttrs` writes the shape AttributeTooltip.vue's
// bridge reads by hand (`data-kira-tip` plain a11y text, `data-kira-tip-parts` structured JSON,
// `aria-label`), since no Vue component tree mounts over SlickGrid-owned DOM.

// DESCRIBE-derived dataType (meta.columns) when loaded, else the page's ColumnDescriptor, so the
// header tooltip never shows two type strings for one column.
function dataTypeFor(
  name: string,
  descriptor: ColumnDescriptor | undefined,
  metaByName: Map<string, ColumnMeta>,
): string {
  return metaByName.get(name)?.dataType ?? descriptor?.dataType ?? '';
}

/** Colour and alignment are per-column and static: a `tc-<category>` class plus
 *  `kira-align-right` for numeric descriptors. Nine categories collapse to the five
 *  `categoryForTypeClass` returns; slickTheme.css carries all five. */
function buildColumns(
  page: ReturnType<typeof getPage>,
  order: string[],
  storedWidths: Record<string, number>,
  settledWidths: Record<string, number>,
  meta: ObjectMeta | null,
): KiraColumn[] {
  // The gutter must satisfy `canCellBeActive(row, 0)`: row-select-on-gutter needs it
  // (`handleClick`'s row branch). Side effect: Tab/Left-arrow can land on the gutter (editing
  // there is vetoed; a gutter active cell becomes a row selection).
  // cellAttrs/headerCellAttrs are per-column static attribute bags applied once per cell/header
  // build, never per retained row. Only the row's `data-row` correction (`tagRenderedRows`) needs
  // a per-render pass.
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
    // Per-column floor matching the header's furniture: padding, sort indicator and PK/FK badge
    // (same `keyLabelFor` call as `onHeaderCellRendered`). Feeds both `width` and `minWidth`:
    // fixing only the initial width would let a drag crop the header again.
    const floor = headerAwareMinWidth(name, {
      padding: 16,
      sortControl: 16, // P28 D4 — was 22; see HeaderChrome.sortControl's own comment.
      keyBadge: keyLabel ? 20 : 0,
    });
    cols.push({
      id: name,
      field: name,
      name,
      // Clamped to `floor` even for a stored width: a persisted pre-floor width (as narrow as one
      // character) would otherwise survive every reload.
      width: Math.max(floor, storedWidths[name] ?? settledWidths[name] ?? DEFAULT_COLUMN_WIDTH),
      // Resize floor; onColumnsResized persists the drag. Header-aware, not the flat columns.ts
      // MIN_WIDTH, which let a drag crop header text.
      minWidth: floor,
      resizable: true,
      // Creates the sort indicator divs; the grid's tristate sort options cycle asc, desc, none.
      sortable: true,
      cssClass: classes.join(' '),
      formatter: cellFormatter,
      // Always present, gated by onBeforeEditCell's veto: a column that cannot be written now needs
      // the editor class once writability changes (caps probe resolving after mount) without a rebuild.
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

// Shape and cost: `GridDataSourceState.rowColumns` in dataSource.ts. Built once per column-order
// rebuild.
function insertRowColumns(order: readonly string[]): NonNullable<ItemMetadata['columns']> {
  const columns: NonNullable<ItemMetadata['columns']> = {};
  for (const name of order) columns[name] = { editor: null, focusable: false };
  return columns;
}

// This tab's folded mask rules (by lowercased column name) and precomputed tag cache. Plain
// `let`s, not `ref`/`reactive`: `dataSourceState` reads them synchronously on the render path.
// The two async refresh functions below are the only writers (resolving the key and computing HMAC
// tags are async) and always follow with `setState` + `invalidateAllRows` + `render`; never
// awaited inline from `dataSourceState`.
let maskRulesByColumn = new Map<string, MaskingRule>();
let maskTagCache = new Map<string, string>();
// One shared transform per (maskRulesByColumn, maskTagCache) pair, rebuilt only here and in
// refreshMaskTagCache, instead of per displayCell/rowSnapshot/columnValuesFor/dataSourceState call
// (displayCell runs once per visible cell per render).
let maskTransform = createMaskPreviewTransform(maskRulesByColumn, maskTagCache);

// Sole reactive trigger for a refold. Enabled eagerly so `refreshMaskFolding()` has data the moment
// preview turns on; TanStack Query's cache spares a remounting tab a re-fetch. `foldMaskRulesOnly`
// reads via the plain `maskRulesFor`; only the watch needs this ref's reactivity.
const maskRulesQuery = useQuery(() => ({
  queryKey: maskRulesQueryKey(tab()?.connectionId ?? ''),
  queryFn: () => loadMaskRules(tab()?.connectionId ?? ''),
  enabled: !!tab()?.connectionId,
}));

// Re-resolves maskRulesByColumn from this tab's connection (cached, no IPC when loaded). Split out
// so a caller that also rebuilds maskTagCache (which reassigns maskTransform) does not build a
// transform here only to discard it.
function foldMaskRulesOnly(): void {
  const connectionId = tab()?.connectionId;
  maskRulesByColumn = connectionId ? foldRulesByColumn(maskRulesFor(connectionId)) : new Map();
}

function refreshMaskFolding(): void {
  foldMaskRulesOnly();
  maskTransform = createMaskPreviewTransform(maskRulesByColumn, maskTagCache);
}

// Rebuilds the tag cache for the CURRENT page against the CURRENT folding: tags per page, not per
// render. Async (key resolve, signing); callers re-render after. A page with nothing to correlate
// clears the cache rather than keeping a prior page's tags.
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

// `correlationKeyFor` can reject (IPC failure); unhandled, that "fails open": the preview stays on
// but the dataSource never applies the mask, since the render tail after the await never runs.
// On failure turn preview off (`setMaskPreview`; its pending-changes guard is irrelevant when
// turning OFF), surface it via `setActionError`, and still re-render so the toggle-off state
// reaches the grid.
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

// `GridDataSourceState` builder shared by the pageVersion watch (rebuild on reload) and the
// insert-count change. `p`/`order` are passed in: call sites have already resolved them.
function dataSourceState(p: ReturnType<typeof getPage>, order: string[]): GridDataSourceState {
  const inserts = pendingChangesStore.pendingFor(props.tabId)?.inserts ?? [];
  const insertColumns = inserts.length > 0 ? insertRowColumns(order) : undefined;
  // `undefined` when mask preview is off or the tab has no masked columns.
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

// Open preview popover for this tab, `v-if`'d in the template. A plain ref outside
// `runtime[tabId]`: transient overlay, never persisted, never read outside this file.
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

// Never ref/shallowRef/reactive (see CodeMirrorHost.vue).
let grid: KiraSlickGrid | null = null;
let eventHandler: SlickEventHandler | null = null;
let dataSource: ReturnType<typeof createGridDataSource> | null = null;
let viewportEl: HTMLElement | null = null;
// Grid root captured at mount for the insert region's delegated listeners' teardown;
// `rootRef.value` may no longer point at the mounted element by `onUnmounted`.
let gridRootEl: HTMLElement | null = null;
// Never ref/shallowRef/reactive, same as `grid`.
let selectionModel: SlickHybridSelectionModel | null = null;
// AttributeTooltip.vue's `container` prop: a ref so its `useEventListener` re-binds once this is
// set after init()'s synchronous header build. slickgrid 6 has one header (`_headerL`); an array
// because `useEventListener` takes `Arrayable<HTMLElement>`.
const headerRowEls = ref<HTMLElement[]>([]);
// SlickGrid never observes its container's size (`resizeCanvas()` is the caller's job). Opening or
// closing the cell-editor dock (a sibling flex item that shrinks `.grid-area`) otherwise leaves
// `.slick-content-root`/`.slick-viewport` at a stale height, overlapping the dock and
// intercepting its clicks (the `cell-editor.spec.ts` "Target page ... has been closed" timeouts).
// Not VueUse `useResizeObserver`: onUnmounted tears down in a hand-ordered sequence
// (resizeObserver.disconnect() before grid.destroy(), listeners in a fixed order) that a
// composable's onScopeDispose cleanup cannot slot into.
let resizeObserver: ResizeObserver | null = null;
// One-shot flag set by the header select zone just before it pushes ranges into the model.
let pendingSelectionKind: 'column' | null = null;
// The corner's select-all paints via the `.kira-select-all` host class, not the model's range.
const selectAllActive = ref(false);
// Shift-range anchor for the header select zone's click cycle; a plain variable, nothing renders
// from it.
let colAnchor: number | null = null;

// Cheap precheck Set, cached across the meta lifetime and recomputed only where `rt()?.meta`'s
// watch rebuilds columns (`rebuildAndSetColumns`), never per cell or hover.
let navColumns: NavColumns = navColumnsFor(null);

// Incremented by every native `scroll` event on the viewport and read by KiraSlickGrid's
// per-frame chase gate (`scheduleChase`). A counter, not a timestamp: a wall-clock gate cannot tell
// "no scroll drives this frame" from "the scroll driving it arrived in the previous, long, frame".
let scrollEventSeq = 0;
// Gesture-onset fix and its dedupe/seed plumbing live in views/shared/slick/scrollVelocity.ts,
// shared with ConsoleSlickGrid.vue.
const scrollVelocityTracker = createScrollVelocityTracker(() => viewportEl);

// The host's viewport scroll listener. The test-only scroll-work mark lives in KiraSlickGrid's
// `render()` override: `scrollRenderThrottling` defers a far-jump render past this listener, so a
// mark here would time the throttle wait. Render timing comes from `scrollTrace.noteRenderMs()`
// there, not from getRenderedRange, which runs before the work it would time.
function onViewportScroll(): void {
  const el = viewportEl;
  if (!el) return;
  // The preview popover is anchored to a viewport point over a virtualized row; a scroll
  // invalidates it. Reuses this listener.
  if (fkPreview.value) closeFkPreview();
  const now = performance.now();
  scrollTrace.noteScrollEvent(el.scrollTop, now);
  scrollEventSeq++;
  // Other sampler driver; a no-op when velocity() already pulled this position from inside the
  // render this event drove.
  scrollVelocityTracker.recordOffsetSample(el.scrollTop, now);
}

// `cancel()` in onUnmounted. TIMING.scrollPersist, not TIMING.persist: the patch landing
// mid-scroll at 150 ms breaks cell-editor.spec's column scan.
const persistScroll = useDebounceFn(() => {
  const el = viewportEl;
  if (!el) return;
  tabsStore.patchDataTabState(props.tabId, { scrollTop: el.scrollTop, scrollLeft: el.scrollLeft });
}, TIMING.scrollPersist);
function onViewportScrollPersist(): void {
  void persistScroll();
}

// The visible-window report drives pruning. `KiraSlickGrid.lastRenderedRowBounds` is the rendered
// (overscanned) range, wider than the visible `{startRow, endRow}` of `grid.onRendered`; a row
// still inside the runway keeps its decode cache alive.
// The one per-render DOM pass: SlickGrid writes the display position to a row's `data-row`, which
// must become the page row every other subsystem addresses (selection, pending changes, search,
// gutter number). They differ only while a search filter hides rows.
//
// Idempotent: a `.slick-row` already carrying `data-kira-row-tagged` is skipped, so a sub-row
// scroll touches nothing (`slick-grid.spec.ts`'s zero-mutation gate). A row SlickGrid rebuilds
// (`invalidateRow`) comes back untagged and is re-tagged from its fresh `data-row`.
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
      // `cellAttrs` is a per-column constant; an insert row's cells are the one place a per-row
      // cell pass is needed (`data-testid="grid-cell-insert"`).
      for (const cellEl of el.querySelectorAll<HTMLElement>(
        '.slick-cell[data-testid="grid-cell"]',
      )) {
        cellEl.dataset.testid = 'grid-cell-insert';
      }
    }
  }
}

// Display column index -> SlickGrid column id (field name), the key `setCellCssStyles` wants.
// `getColumns()` includes the gutter at index 0, hence the +1.
function fieldAtDisplayCol(displayCol: number): string | undefined {
  const c = grid?.getColumns()[displayCol + 1];
  return c ? String(c.field) : undefined;
}

// Live visual feedback for a cell-range drag. SlickHybridSelectionModel's `handleCellRangeSelected`
// no-ops for a CELL-mode `onCellRangeSelecting` (only the drag-end `onCellRangeSelected` calls
// `setSelectedRanges`, to avoid cell-editor dock flicker), and `dragToSelect: true` zeroes the
// stock `SlickCellRangeDecorator` border, so nothing paints during a cell-range drag until mouseup.
//
// Paints the same fill/edge layers as the committed selection from the in-progress `SlickRange`
// (via `selectionFromRanges`/`toPageRowSelection`), but never touches `rt().selection` or the dock:
// writing it per drag tick makes a drag passing back over its anchor look like a completed
// one-cell selection and flash the dock. `onSelectedRangesChanged` supersedes every layer on drop.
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

/** Bounded by what the user staged (`pendingFor(tabId).edits`, a handful of rows), clipped to the
 *  rendered range like the edges layer. */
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

// The `kira-search` row: "every match", not clipped to the rendered range (a search result is not
// bounded like staged rows), so it recomputes only on result/current-match change or a live filter
// shifting display positions. With 10 000 matches a selection change must stay inside the 150 ms
// bound; the fallback is a rendered-range +- hysteresis band.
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

// The rendered row band leaving the previous one is the edges layer's second trigger beside a
// selection change (a sub-row scroll mounts nothing new). Folded into onGridRendered, which already
// reads lastRenderedRowBounds.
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
  // Runs on every render: a render can rebuild the cell node a button lives in (`invalidateRow`),
  // so it re-scans rather than run once.
  placeNavButtonsForRenderedCells();
}

// `pos`/`cellIdx` are SlickGrid's display position / column index (gutter at 0), not page-row /
// display-col; translated only here, for `rowValues.ts`'s `cellNavEntry`.
function navEntryAt(pos: number, cellIdx: number): CellNavEntry | null {
  if (!dataSource || cellIdx === 0) return null; // the gutter itself is never navigable
  const handle = dataSource.getItem(pos);
  if (handle.insertId !== undefined) return null; // D9's insert region has no real row to jump to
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

// One real <button> per rendered nav-eligible cell, built once and left until its row is rebuilt.
// Bounded by the rendered window's rows x nav-eligible columns, never the whole table.
// `cellNavEntry`'s row-value lookup (a referencedBy query, `navEntryAt`) runs only on click; this
// uses the cheap column-level precheck `cellFormatter` classes cells with (`.fk`/`.has-nav`), so a
// PK cell in a nav-eligible column always gets a button, even if the row turns out to have no
// referencing rows (the click then no-ops harmlessly).
// `onGridRendered` fires per render (per scroll frame during a fling, plus self-scheduled chase
// renders), so the `:not([data-kira-nav-placed])` selector makes a sub-row scroll match zero
// elements, instead of a per-frame `querySelectorAll` sweep over the grid subtree
// (docs/PERF.md §2.1a/§2.1c).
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

// A click on `.cell-nav-btn` (a child of its `.slick-cell`) resolves via SlickGrid's
// `getCellFromEvent` like any cell click, so `args.row`/`args.cell` name the right cell;
// `stopImmediatePropagation` (checked by `handleClick`) keeps the click from also moving the active
// cell. An FK click (an outbound edge) opens the preview popover; a PK click ("Referenced by")
// names *tables*, with no single record to preview. `entry.items` is already the enabled-edges-only
// list; `fkEdgesFor` re-derives the `meta.foreignKeys` filter `foreignKeyNavItems` uses so each
// item maps back to its raw `ForeignKeyMeta` by id (`go-to-referenced-<fk.name>`); the popover
// needs the raw edge (referencedPath/columns), not the MenuItem.
function fkEdgesFor(meta: ObjectMeta | null, columnName: string): ForeignKeyMeta[] {
  return meta?.foreignKeys.filter((fk) => fk.columns.includes(columnName)) ?? [];
}
function fkEdgeForItem(edges: ForeignKeyMeta[], item: MenuItem): ForeignKeyMeta | null {
  if (item.type !== 'item') return null;
  return edges.find((fk) => `go-to-referenced-${fk.name}` === item.id) ?? null;
}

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
    // One candidate opens the preview directly; more open the right-click cell menu's ContextMenu
    // popup, each item opening the preview for its edge ("Open in new tab" is one click further).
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

  // kind === 'pk' ("Referenced by"): one candidate navigates immediately; more open the same
  // ContextMenu popup.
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

// Re-measuring on every reload resized columns the user never dragged; measure only when the
// page's column set changes.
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

// The PK/FK badge and header select zone are header DOM SlickGrid's Column shape cannot express
// (a static `name` string), so they are appended once per header cell BUILD.
// `onHeaderCellRendered` fires per column per `setColumns` (headers are not virtualized).
function onHeaderCellRendered(_e: unknown, args: OnHeaderCellRenderedEventArgs): void {
  const name = String(args.column.field ?? '');
  if (name === GUTTER_FIELD) return;
  // Fresh-render half of the `data-sort` mirror; `syncSortIndicators` writes directly for a plain
  // sort change (`setSortColumns` toggles indicator classes without a rebuild). This half covers a
  // rebuild (page reload, meta/appearance change) that discards the node's attribute.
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
  // Left-click on a header body selects the column; right-click also selects it
  // (`onHeaderContextMenuHandler`); sorting is only via the dedicated arrow control. The zone
  // covers the ENTIRE header cell (`inset: 0`) and stops propagation, so a body click never
  // reaches SlickGrid's native `handleHeaderClick`/`setupColumnSort` delegated listener (still
  // wired, reads `column.sortable`). The arrow button stops propagation in its own listener too:
  // the zone is only a lower sibling by z-index, not later in the listener chain.
  // Not useEventListener: `zone` (and `sortIndicator`) is a node SlickGrid creates and destroys per
  // header-cell render, long after setup()'s effect scope is captured; its destruction tears the
  // listener down.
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

  // Dedicated sort control. SlickGrid builds a `.slick-sort-indicator` div per column regardless
  // of sort state, so this reuses it as the click target: it already sits at the header cell's
  // right edge and `setSortColumns` drives its `-asc`/`-desc` glyph classes (syncSortIndicators).
  // `slickTheme.css` gives it a small permanent width so an inactive column's invisible arrow still
  // has a hit target.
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

// Nothing to clean up beyond the header cell's subtree; subscribed so a listener registered
// outside this node has an obvious place to land.
function onBeforeHeaderCellDestroy(_e: unknown, _args: OnBeforeHeaderCellDestroyEventArgs): void {}

// The asc -> desc -> none cycle, mirrored from `sortTerms`/tab.state.sort (text-sort parse
// included) into SlickGrid's indicator DOM via setSortColumns, which redraws only the header. Called
// from a watch callback, not a computed: it makes an imperative call into the grid.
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
  // Direct-write half of the `data-sort` mirror (see `onHeaderCellRendered`): `setSortColumns` only
  // toggles the chevron's CSS classes and never rebuilds the header cell.
  for (const col of grid.getColumns()) {
    if (col.id === GUTTER_FIELD) continue;
    const node = grid.getHeaderColumn(col.id as string);
    if (!node) continue;
    const term = terms.find((t) => t.column === col.id);
    if (term) node.dataset.sort = term.direction;
    else delete node.dataset.sort;
  }
}

// Single-column asc -> desc -> none cycle for the dedicated sort-arrow control, computed from
// `currentSortTerms()` (the source `syncSortIndicators` reads). A header body click no longer
// reaches SlickGrid's native click-to-sort (the select zone stops propagation), so `grid.onSort`
// cannot fire from a click; the header context menu's Sort items (menu.ts) call `setSort` directly.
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

// The corner cell selects everything as a single `range` (never a `row` selection, which
// `isSelected` resolves with O(rows) `Array.includes`). Pushing the full range through the model
// cost 80-130 ms on spike_grid (1 000 x 61) in SlickGrid's O(rows x cols) `kira-cell-selected`
// hash, against the 150 ms gate. So the model holds no range: `rt().selection` owns the meaning
// and `.kira-select-all` on the host root paints every cell.
function onSelectAll(): void {
  if (!grid || !selectionModel) return;
  // Display row count, not the page's: `SlickRange` is position-space, and the two coincide only
  // when nothing is filtered. Under a search filter the page count runs the range past the last
  // displayed row into the pending-insert address space (`rowAtDisplayPosition` maps it to
  // `pageRowCount + (pos - count)`), adding spurious lines on copy.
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

// SlickGrid drags the handle and persists nothing; this reads the widths off getColumns() and
// patches tab state. The echo guard stops the columnWidths watch from calling setColumns and
// rebuilding every header and rendered row mid-drag.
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

// `selectionFromRanges`/`rangesFromSelection` (shared/slick/selection.ts) are row-space-agnostic;
// these two functions translate between a `SlickRange`'s display-position rows and `Selection`'s
// page rows via rowAtDisplayPosition/displayPositionOf (identity while unfiltered).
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

// `selectedCellCssClass: 'kira-cell-selected'` makes SlickGrid paint the highlight from the model's
// `SlickRange[]`, in DISPLAY-POSITION space and recomputed only in `setSelectedRanges`. The
// filter-toggle watch swaps the data source and re-renders, but a range built under the OLD filter
// then points at whatever page row sits at that position under the NEW one: the highlight lands on
// the wrong row while `rt().selection` (page-row space) still targets the right one, so Ctrl+C or
// Delete hits the right data while the highlight lies. Same defect class as ConsoleSlickGrid's
// `refreshSelectionLayer`; here the model owns the geometry, so re-push translated ranges.
//
// A row/corner that fell out of the filter (`isRowVisible`, never `displayPositionOf`'s
// nearest-match fallback) drops out of a 'row' selection, or clears a 'cell'/'range' selection (a
// 'range' with an invisible anchor or focus cannot be one rectangle in the new space). 'column'
// selections span every display row and need no check.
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
  // Both `setSelectedRanges` calls fire `onSelectedRangesChanged`, which re-derives
  // `rt().selection`; only the geometry needs pushing.
  selectionModel.setSelectedRanges(
    visibleSel
      ? rangesFromSelection(toPositionSelection(visibleSel), displayRowCount, colCount)
      : [],
  );
}

// The model owns the geometry, `rt().selection` the meaning. Fires on every `setSelectedRanges`: a
// click, a drag frame (cell mode: only drag END, `handleCellRangeSelected` returns early for
// `onCellRangeSelecting`), shift/ctrl accumulation, keyboard extension, and the header select zone.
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

// Header select zone click: shift extends a contiguous range from the last anchor, ctrl/cmd toggles
// one column into a disjoint set, a plain click replaces the selection with that column. Pushes the
// range(s) into the model (via the pendingKind flag) so model and `rt().selection` cannot disagree.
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
  // Display row count, not the page's: `setSelectedRanges` is position-space.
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

// This tab's `focusRequest.ts` registry entry, registered in onMounted; called immediately by
// `requestCellFocus` (host mounted with a matching page) or from the `pageVersion` watch once a
// fresh filtered page lands. Not `startEditCell`: its `setActiveCell` suppresses
// `onActiveCellChanged`, fine for the menu's "Edit" on an already selected cell but wrong for the
// FIRST selection of a new tab, where the event must fire so
// `SlickHybridSelectionModel.handleActiveCellChange` populates `rt().selection` (the publish watch
// reads only that; suppressed, the cell editor dock never appears). `onBeforeEditCell`'s veto still
// gates `editActiveCell`.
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

// The cell menu's `Edit` item (`disabled: editDisabled`, menu.ts) and this veto share one rule:
// not writable, row deleted, value truncated, the gutter column, a pending-insert row.
function onBeforeEditCell(_e: SlickEventData, args: OnBeforeEditCellEventArgs): boolean {
  if (args.column.id === GUTTER_FIELD) return false;
  const item = args.item as RowHandle | undefined;
  if (item?.insertId !== undefined) return false;
  const row = item?.row ?? args.row ?? -1;
  if (!canEditTable() || isDeleted(row)) return false;
  const order = currentOrder();
  const displayCol = order.indexOf(String(args.column.field));
  if (displayCol < 0) return false;
  // The server computes a generated column's value; an UPDATE into one is refused at commit
  // (Postgres/MySQL). Insert paths skip generated columns too.
  const p = getPage(props.tabId);
  const pageCol = p ? pageColumnIndexFor(p, order, displayCol) : -1;
  if (pageCol >= 0 && p?.columns[pageCol]?.generated) return false;
  // An engine-truncated value is not editable: committing the buffer verbatim would overwrite the
  // real value with truncated text.
  if (displayCell(row, displayCol).truncated) return false;
  return true;
}

// One delegated listener each on the grid root for the insert region's `<input>`s, not one per
// element. `data-column` is on the cell (`cellAttrs`) and `data-insert-id` on the row
// (`tagRenderedRows`), so the input needs no extra attribute beyond the delegating testid.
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

// Right-clicking a row in the selection acts on the whole selection; outside it, the selection is
// first replaced with that row. Cell/header menus have no multi-target actions and collapse to a
// single-item selection. Pushed via `grid.setActiveCell` on the gutter column, not
// `setSelectedRanges`: landing on a `rowSelectColumnIds` column makes
// `SlickHybridSelectionModel` compute and notify the single-row range (`selectActiveRow` branch)
// and keeps `_activeSelectionIsRow` (so `onSelectedRangesChanged`'s `rowMode`) correct. Calling
// `setSelectedRanges` directly would leave the previous selection's mode.
function onGutterContextMenu(row: number, e: MouseEvent): void {
  const p = getPage(props.tabId);
  if (!p || row >= p.rowCount) return; // pending insert rows have no row menu yet (D9/C9)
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

// `setActiveCell` below is not cosmetic: `SlickHybridSelectionModel.handleActiveCellChange` turns
// any active-cell change into `setSelectedRanges([one cell])`, wiping the selection, so the
// toolbar's copy/delete would act on one cell instead of the rows the user picked.

function onCellContextMenu(row: number, displayCol: number, e: MouseEvent): void {
  const order = currentOrder();
  const priorSel = rt()?.selection;
  const covers = selectionCovers(priorSel, row, displayCol);
  // Only when the click lands OUTSIDE the current selection; a click inside must not discard it.
  if (grid && dataSource && !covers) {
    const idx = {
      displayRows: currentDisplayRows(),
      pageRowCount: getPage(props.tabId)?.rowCount ?? 0,
    };
    grid.setActiveCell(displayPositionOf(idx, row), displayCol + 1, false, false, false);
  } else if (priorSel && priorSel.kind !== 'cell') {
    // The click landed inside a selection covering more than one cell (multi-row 'range', gutter
    // 'row', 'column'): act on the whole selection via the same rowMenu() the gutter right-click
    // and Delete/Duplicate shortcuts build from `rowsForSelection` (slick/rowValues.ts), never the
    // single cell under the pointer. Opening cellMenu() here would copy or delete one cell/row.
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
  // Raw (non-masked) values for the filter/FK literals this menu builds; `dc` (masking-aware)
  // stays the source for `text`/`isNull` (Copy).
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

// Unlike a body-cell/gutter right-click, a header right-click does not replace the selection:
// headerMenu()'s items (sort/hide/copy) close over `displayCol` and read no selection state, and
// pushing a range would wipe the user's selection for a highlight nobody asked for.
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

// TSV if tab, else CSV, applied column by column from the selection anchor across the display
// column order: existing rows become stageEdit calls, rows past the loaded page become pending
// inserts (reusing one already staged at that row, else a fresh addInsertRow).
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
  // The readText await can outlast a reload, selection change, mask toggle or tab close; staging
  // by the captured page-row indices would then hit the wrong record.
  if (!grid || getPage(props.tabId) !== p || rt()?.selection !== sel || !canEditTable()) return;

  const parsed = parseDelimited(clipboardText);
  const columns = currentOrder();
  const target = resolvePasteTarget(sel, p, currentDisplayRows(), parsed.length);
  const insertRows = applyPastedCells(props.tabId, p, columns, target, parsed);

  // A paste into an existing staged insert row updates its `values` via `stageInsertValue`, which
  // leaves `inserts.length` unchanged and never reaches the insert-count watch, so that row's
  // `<input>` would keep its pre-paste text. The change comes from outside the grid, and no input
  // can hold focus during a paste, so invalidating is safe. `dataSource.setState` covers the tab's
  // first insert, created by `addInsertRow` above, whose `state.inserts` this closure captured as
  // a plain `[]` before its reactive `TabPending` existed.
  if (insertRows.size > 0 && grid && dataSource) {
    dataSource.setState(dataSourceState(p, currentOrder()));
    grid.updateRowCount();
    const idx = { displayRows: currentDisplayRows(), pageRowCount: p.rowCount };
    for (const row of insertRows) grid.invalidateRow(displayPositionOf(idx, row));
    grid.render();
  }
}

// `handleKeyDown` triggers `onKeyDown` first and honours `stopImmediatePropagation`, so this
// handler runs before SlickGrid's default key handling and wins by calling it on branches it owns.
// `enableCellNavigation: true` gives arrow-key/Enter-to-edit for free.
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

function onKeydown(e: SlickEventData): void {
  const runtimeEntry = rt();
  if (!runtimeEntry) return;

  const _key = (e.key ?? '').toLowerCase();
  // The cell editor and insert-row inputs sit under SlickGrid's keydown handler; copy and paste
  // there stay native.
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

  // shortcutFor's `matchesShortcut` (keys.ts) reads `.code` for a single-letter chord (Option+letter
  // on macOS composes a different `.key`). SlickEventData's constructor copies `key`/`ctrlKey`/
  // `metaKey`/etc. but not `code`, so a plain reinterpretation of `e` leaves `.code` undefined and
  // letter shortcuts through this path (grid.duplicateRows) never match. `getNativeEvent()`
  // returns the real KeyboardEvent, `.code` included.
  const nativeLike = e.getNativeEvent<KeyboardEvent>();

  // Dispatched through rowMenu() (the builder the row/gutter context menu uses) so the printed
  // shortcut and executed action cannot drift, and `disabled: !canEdit` applies. Duplicate stays
  // row-selection-only: only a gutter/row selection names an unambiguous set of rows.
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

  // `rowsForSelection` (slick/rowValues.ts) covers every Selection kind in one place, shared with
  // `onGridContextMenu`'s routing, so the Delete shortcut and right-click Delete cannot disagree
  // on the rows acted on. Without it a 'column' selection (header click) reached neither block.
  const deleteShortcut = shortcutFor(nativeLike, ['grid.deleteRows']);
  const sel = runtimeEntry.selection;
  // Delete on cells (not on whole rows) clears them to NULL, like Set NULL in the cell menu; a NOT
  // NULL column is refused with a visible reason instead of staging a value the server rejects.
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
  // Meta may already be loaded at mount (reopened tab); the `rt()?.meta` watch fires only on a
  // change.
  navColumns = navColumnsFor(rt()?.meta ?? null);

  // This component remounts on every tab switch (`:key="activeTab.id"` in MainView.vue), resetting
  // the component-scoped maskRulesByColumn/maskTagCache/maskTransform. Without this call
  // `dataSourceState()` below would bake in `undefined` for activeMaskTransform even with mask
  // preview on, rendering real values under an "on" toggle. Cheap: state/maskRules.ts's in-memory
  // store already holds the rules, so it is a synchronous re-fold.
  refreshMaskFolding();

  dataSource = createGridDataSource(dataSourceState(p, order));

  // slickTheme.css's `.slick-header-column` reads this custom property for `height`/`line-height`;
  // set here and in the `rowHeight` watch so the header tracks the 28px/22px density toggle. Set on
  // `el` (SlickGrid's mount) so CSS custom-property inheritance reaches every header column.
  el.style.setProperty('--kira-header-row-height', `${rowHeight.value}px`);

  // editor.ts's reassigned plain object: a grid-constructed `KiraCellEditor` cannot close over
  // tabId/displayCell. Both callbacks re-resolve state per call, so this is correct for the tab's
  // lifetime (no captured-closure trap, no pageVersion-watch counterpart).
  editorCtx.readValue = (row, name) => displayCell(row, currentOrder().indexOf(name));
  editorCtx.commit = (row, name, value) =>
    pendingChangesStore.stageEdit(props.tabId, row, name, value);

  // `getCellValue`'s return type is a compatibility shim only (never the render path), so it
  // returns `unknown` rather than CustomDataView<RowHandle>'s narrower `T[keyof T]`; the cast
  // reflects that. dataItemColumnValueExtractor is bound to `dataSource.extractValue`, not a
  // captured closure: the option is fixed at construction, so a closure would keep reading the
  // original (often `page === null`) extractor after the first reload (see GridDataSourceState).
  grid = new KiraSlickGrid(
    el,
    dataSource as CustomDataView<RowHandle>,
    buildColumns(p, order, currentWidths(), settledWidthsFor(p), rt()?.meta ?? null),
    {
      rowHeight: rowHeight.value,
      // tristateMultiColumnSort + multiColumnSort: false is the header click cycle
      // (asc -> desc -> none); numberedMultiColumnSort + sortColNumberInSeparateSpan renders the
      // order badge for the ORDER BY box's multi-term sort.
      tristateMultiColumnSort: true,
      multiColumnSort: false,
      numberedMultiColumnSort: true,
      sortColNumberInSeparateSpan: true,
      // Columns reorder via ColumnsMenu.vue, never by header drag (slickgrid 6 has native header
      // drag), so it stays off.
      enableColumnReorder: false,
      // Cell text is untrusted database content; this removes the innerHTML branch.
      enableHtmlRendering: false,
      // Widths are measured by columns.ts (canvas-based initialWidths); leaving autosizeColumns()
      // unused also keeps getCellValue off the render path.
      autosizeColsMode: GridAutosizeColsMode.LegacyOff,
      // SlickGrid's selection-highlight layer is the selection paint (its O(area) hash cost is
      // gated, not avoided).
      selectedCellCssClass: 'kira-cell-selected',
      // Ctrl/shift disjoint *row* selection in SlickHybridSelectionModel's row branch; the default,
      // stated explicitly.
      multiSelect: true,
      // slickgrid 6 renders large vertical jumps synchronously (0); keep v5's 10 ms throttle
      // (budgets.spec.ts, debugHooks.ts far-jump behaviour). The sticky row-number gutter is a
      // per-row `position: sticky` cell (gridHostShared.ts, slickTheme.css), not v6 pinning.
      scrollRenderThrottling: 10,
      // SlickGrid's wheel handler quantizes every tick to `deltaY * rowHeight` in JS, discarding
      // WebKit's native momentum (the fluid trackpad scroll on macOS). The native `overflow:auto`
      // plus the native `scroll` listener suffice; velocity/runway logic runs off native scroll.
      enableMouseWheelScrollHandler: false,
      // `false`: forcing every large-delta scroll to render() immediately would run
      // `getRenderedRange`'s batch on every such frame, and real-macOS testing found that coupling
      // main-thread render work to every native scroll tick during a fling stutters. SlickGrid's
      // default defers to a 10 ms `scrollThrottle` when a frame's delta exceeds one viewport height;
      // kiraSlickGrid.ts's batch cap alone bounds a single render(). Construction-time only.
      forceSyncScrolling: false,
      // Display-position-correct arrows for free: the data source already indexes display
      // positions; navigateUp/Down/Left/Right and Enter -> edit come from this option.
      enableCellNavigation: true,
      enableAddRow: false,
      // Bound to canEditTable() at construction; the `editable` watch keeps it live via
      // `grid.setOptions` (a caps probe can resolve post-mount). `isCellPotentiallyEditable`/
      // `makeActiveCellEditable` read `this._options.editable` fresh per edit attempt, so
      // `setOptions` alone suffices: no `invalidateAllRows`/`render()`.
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
  // No grid.onSort subscription: a header body click cannot reach SlickGrid's native click-to-sort
  // (see cycleSortFor), and the header context menu's sort items call `setSort` directly.
  eventHandler.subscribe(grid.onHeaderClick, onHeaderClick);
  eventHandler.subscribe(grid.onContextMenu, onGridContextMenu);
  eventHandler.subscribe(grid.onHeaderContextMenu, onGridHeaderContextMenu);
  eventHandler.subscribe(grid.onColumnsResized, onColumnsResized);
  eventHandler.subscribe(grid.onKeyDown, onKeydown);
  eventHandler.subscribe(grid.onBeforeEditCell, onBeforeEditCell);
  eventHandler.subscribe(grid.onClick, onGridClick);
  eventHandler.subscribe(selectionModel.onSelectedRangesChanged, onSelectedRangesChanged);
  subscribeRangeSelecting(eventHandler, selectionModel, onCellRangeSelecting);

  // Explicit init: the header build fires onHeaderCellRendered, so it must run after the
  // subscriptions above or the first header set misses its badges and select zones.
  grid.init();

  headerRowEls.value = Array.from(el.querySelectorAll<HTMLElement>('.slick-header-columns'));

  viewportEl = grid.getViewportNode() ?? null;
  if (viewportEl && t) {
    viewportEl.scrollTop = t.state.scrollTop;
    viewportEl.scrollLeft = t.state.scrollLeft;
  }
  if (viewportEl) {
    // Seed the sampler's baseline after the restored scroll position and before the first render,
    // so a tab's first gesture has a `prev` sample. Otherwise `prevOffsetT` is 0 when that
    // gesture's first render pulls, velocity() takes its `!prevOffsetT` branch and the defect
    // survives once per tab. `grid.render()` below pulls the same position and dedupes.
    scrollVelocityTracker.seed(viewportEl.scrollTop, performance.now());
  }
  grid.render();
  syncSortIndicators();
  // A tab switch can remount this host onto a tab with a completed search from before it was
  // hidden (searchState clears only on tab close); it needs the same initial sync the other CSS
  // layers get from `grid.render()` above.
  refreshSearchLayer();

  // Not useEventListener, here and below: registration order against SlickGrid's internal scroll
  // listener is load-bearing for the velocity sampler (see recordOffsetSample), and onUnmounted
  // removes these in a hand-ordered position relative to resizeObserver/eventHandler/
  // grid.destroy(). Same reason as `resizeObserver`.
  if (viewportEl) {
    scrollTrace.registerGrid(viewportEl, '.grid-canvas .slick-row');
    viewportEl.addEventListener('scroll', onViewportScroll, { passive: true });
    viewportEl.addEventListener('scroll', onViewportScrollPersist, { passive: true });
  }

  // The insert region's delegated listeners sit on the grid root, not the viewport: an insert row's
  // `<input>` needs `keydown` at any scroll position, and `el` is stable across a reload while
  // `viewportEl` is reassigned from `grid.getViewportNode()`. Not useEventListener: removal is
  // part of onUnmounted's hand-ordered teardown (see above).
  el.addEventListener('input', onInsertGridInput);
  el.addEventListener('keydown', onInsertGridKeydown);

  // See `resizeObserver`. `el` (`.slick-grid-mount`) is the container SlickGrid measures itself
  // against, so observe it rather than `.grid-area`. `resizeCanvas()` is cheap, guarded by
  // SlickGrid (`!this.initialized` returns), and needs no debounce: a ResizeObserver coalesces to
  // one notification per frame.
  resizeObserver = new ResizeObserver(() => {
    grid?.resizeCanvas();
  });
  resizeObserver.observe(el);

  // Registers this tab's focus-request apply; a pending editReferencedRow() request (menu.ts) may
  // already wait for this tab. A new tab's first load is triggered by `editReferencedRow`'s
  // `setFilter`; DataView.vue's mount-time `load()` is skipped because `ensureRuntime` already
  // created `runtime[tabId]`. So no second load fires the `pageVersion` watch for a request pending
  // at mount (`requestCellFocus` ran before `registerGridHost`, found no host). Consuming it here,
  // after the synchronous `grid.render()`, closes the gap; if the page is not loaded yet,
  // `applyCellFocusRequest` returns false and the request goes back to pending for the watch.
  registerGridHost(props.tabId, applyCellFocusRequest);
  registerOpenEditFlush(props.tabId, () => grid?.getEditorLock().commitCurrentEdit());
  const pendingFocus = consumeCellFocus(props.tabId);
  if (pendingFocus && !applyCellFocusRequest(pendingFocus) && !getPage(props.tabId)) {
    requestCellFocus(props.tabId, pendingFocus);
  }

  // refreshMaskFolding() fixes the synchronous fold, but a correlating rule's tags need this
  // connection's key and a fresh HMAC pass over the page (the remount emptied maskTagCache). Same
  // async tail as the pageVersion watch: render now (correct, tag-less), fill tags when the pass
  // resolves; refreshMaskTagsAndRerender turns preview off on a correlation-key failure.
  if (maskPreviewOn()) refreshMaskTagsAndRerender();
});

onUnmounted(() => {
  // Order matters: stop everything that could fire into a half-torn-down grid first. An open
  // preview popover has nothing left to anchor to.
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
  // `true` also nulls SlickGrid's ~60 internal element references; destroy() unbinds every
  // listener, unregisters plugins and cancels an in-flight edit. Column rules live in
  // kiraSlickGrid.ts's shared append-only sheet, so no per-grid <style> leaks.
  grid?.destroy(true);
  grid = null;
  dataSource = null;
  viewportEl = null;
  // `editorCtx` (editor.ts) is a module-level singleton; reset so this mount's closures are not
  // retained after the last data tab closes.
  editorCtx.readValue = () => ({ text: '', isNull: true });
  editorCtx.commit = () => {};
});

// Rebuild core of the `pageVersion` watch. Returns whether it rebuilt: pageVersion counts every
// tab's loads and closes, and rebuilding for another tab's would destroy an open inline editor and
// mis-consume a pending focus request.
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
  // The rendered band can coincidentally equal the pre-reload band (a reload often lands at
  // scrollTop 0), fooling onGridRendered's band-change check into skipping a needed refresh; the
  // sentinel forces it.
  lastCssLayerBand = { start: 0, end: -1 };
  grid.render();
  syncSortIndicators();
  refreshSearchLayer();
  return true;
}

// The Columns menu commits a drag reorder without reloading the page, so columns rebuild here.
// setColumns destroys an open inline editor (stage it first); display column ranges would point at
// other columns afterwards.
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
    // A freshly loaded page is rendered and its columns built: a pending focus request (host not
    // yet registered, or no matching page at request time) can now be satisfied.
    const pendingFocus = consumeCellFocus(props.tabId);
    // A page that landed without the referenced row (deleted) drops the request so a later load
    // cannot consume it.
    if (pendingFocus && !applyCellFocusRequest(pendingFocus) && !getPage(props.tabId)) {
      requestCellFocus(props.tabId, pendingFocus);
    }

    // Every pageVersion bump while preview is on: a new page has different distinct values, so the
    // old tag cache is stale. The redaction already rendered tag-less; this fills tags after the
    // async HMAC pass. refreshMaskTagsAndRerender turns preview off on a correlation-key failure.
    if (maskPreviewOn()) refreshMaskTagsAndRerender();
  },
);

// The filter is the data source: `matchedRows(tabId)` (via `currentDisplayRows()`, what
// `dataSourceState()`'s `index.displayRows` reads) tracks the search scan result and "filter to
// matches" toggle reactively, so the getter just calls it. The state swap does the rest
// (`dataSource.ts`), the same calls as the `pageVersion` watch minus rebuilding columns. Match
// positions shift under a live filter, and `kira-search` is not band-scoped, so it needs its own
// refresh here: `onGridRendered`'s band-change check (forced by the `lastCssLayerBand` sentinel)
// would miss it.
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
    // The model's display-position ranges go stale when the filter renumbers rows; re-push (or
    // clear) before anything reads `rt().selection`/the painted highlight in the new space.
    refreshSelectionForFilterChange();
  },
);

// `kira-search` trigger: a scan publishing a result, or goNext/goPrev moving the current match.
// The signature is result identity + current index + pending, not the matches; rebuilding the hash
// is `computeSearchHashes`' job.
watch(
  () => {
    const entry = searchState[props.tabId];
    return entry ? `${entry.matches.length}:${entry.index}:${entry.pending ? 1 : 0}` : '';
  },
  () => refreshSearchLayer(),
);

// An insert row count changes independent of `pageVersion` (Add Row, discard, bulk paste past the
// page end, `duplicateAsInsert`). Fully invalidating the touched region is safe: `stageInsertValue`
// (every keystroke into an insert input) mutates `values` in place and never `p.inserts`, so this
// watch never fires mid-typing, and `inserts.length` only changes from a user action outside any
// insert input.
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
    // The insert is staged at the end of the virtual list, past the loaded page; on a page taller
    // than the viewport an added row would be invisible. Safe here because `inserts.length`
    // changes only on a deliberate user action, never from typing in an insert row. Growth only: a
    // discard shrinks the count and must not scroll.
    if (count > lastInsertCountBefore) grid.scrollRowIntoView(end);
  },
);

subscribeRowHeight(rowHeight, () => grid, rootRef);

// Keeps the grid's `editable` option live across a post-mount writability change (caps probe
// resolving, connection flipping read-only). No invalidate/render: SlickGrid reads
// `this._options.editable` fresh per edit attempt.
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

// The mask preview toggle. `runtime` is a real `reactive()` map, so `rt()?.maskPreview` needs no
// `pageVersion.n` read (unlike plain-`Map` page state). `dataSource.setState` swaps the extractor
// closure; `invalidateAllRows` + `render` must follow it (dataSource.ts). The page store is never
// touched: masking is display-layer only.
//
// Also watches `maskRulesQuery.data` (this connection's `['maskRules', connectionId]` entry):
// marking or un-marking a column PII via the header menu while preview is on would otherwise leave
// `maskRulesByColumn` stale (a newly-masked column showing real values, a newly-unmasked one
// bulleted output). `loadMaskRules` writes a fresh array per write, so watching the data ref
// catches every upsert/remove without a deep watch.
watch([() => rt()?.maskPreview, () => maskRulesQuery.data.value], async () => {
  foldMaskRulesOnly();
  try {
    await refreshMaskTagCache();
  } catch (err) {
    // A correlation-key fetch failure must not leave preview claiming "on" while the grid never
    // applied it (fail-open): turn it off, surface why, and fall through to the render so the
    // toggle-off state reaches the grid. setMaskPreview(false) is unguarded (its pending-changes
    // guard only blocks turning preview ON); this watch fires at most once more.
    gridViewStore.setMaskPreview(props.tabId, false);
    gridViewStore.setActionError(props.tabId, errorText(err));
  }
  if (!grid || !dataSource) return;
  const p = getPage(props.tabId);
  dataSource.setState(dataSourceState(p, currentOrder()));
  grid.invalidateAllRows();
  grid.render();
});

// The cell editor dock's target. `onSelectedRangesChanged`/`onGridActiveCellChanged` keep
// `rt().selection` current for the visual layer but never tell the dock
// (`state/cellSelection.ts`) what is selected. Reads only `rt()?.selection`.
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
  // `rt()?.maskPreview` republishes the selection (its `masked` flag/`value`) when preview toggles.
  // The pending-delete source republishes when a selected row is marked/unmarked for delete without
  // the selection moving (the row menu's/toolbar's stageDelete/discardRowChange touch neither
  // `selection` nor `pageVersion`); otherwise the dock keeps offering Save against a refused row.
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
    // `displayCell()` already masks when preview is on, so `view.text` is the masked text; the
    // panel only needs the `masked` flag.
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
      // Same eligibility as inline edit: writable connection, a primary key, row not staged for
      // delete. Stages into the same pending-change set, so panel save and inline edit cannot
      // disagree on a cell's value. `canEditTable()` folds in `!maskPreviewOn()`, so onEdit/onRevert
      // are undefined while `masked`. `!column.generated` is defense in depth beside
      // `readOnlyReasonFor`.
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

// A columnWidths change not from this host's resize drag (echo guard in onColumnsResized) rebuilds
// the width bag; loadMeta (state.ts) resolves after the page, so header tooltip/PK-FK badges need
// their own watch, independent of pageVersion.
// `flush: 'sync'` is load-bearing for the echo guard: `patchDataTabState` mutates reactive state
// inside onColumnsResized's `suppressWidthEcho = true; ...; suppressWidthEcho = false` bracket, and
// a default-flush watcher runs after that reset, so the guard would always read `false` and every
// resize drag would rebuild the grid (setColumns, header/CSS rebuild, resizeCanvas, closing an
// open editor) per echoed patch. Sync flush runs inside that same Object.assign.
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
    // Recomputed on a meta change only (not per cell/hover). `navColumnsFor` is plain, so this is
    // the one call site; the appearance/columnWidths watches do not change what is navigable.
    navColumns = navColumnsFor(rt()?.meta ?? null);
    rebuildAndSetColumns();
    grid?.render();
  },
);

// Every row this watch has seen staged (edited or marked for delete), so a discard (which clears
// `p.edits`/`p.deletes` outside any SlickGrid commit path) knows which previously staged rows to
// invalidate back to page values/rails.
let lastPendingRows = new Set<number>();

// The `kira-staged` layer trigger: a cell staged or un-staged, and `p.deletes` too, since
// `pendingRowClasses` rails/strike-through need the same re-render; `stageDelete` keeps edits and
// deletes mutually exclusive per row. `pendingFor(tabId)?.edits`/`.deletes` are a reactive
// Map/Set (`pendingState`), so both track without the TabPending reference-identity trap (created
// once per tab, mutated in place). The signature must be value-aware, not row -> staged column
// count: this watch also drives `grid.invalidateRow()`/`grid.render()`, which repaints cell text.
// Re-editing a staged cell (same column) is a Map `.set()` on an existing key; a count-only
// signature is unchanged, `watch()` skips the callback and the grid shows the old staged value.
// Keying on `JSON.stringify(edit.changes)` makes any staged-value change differ.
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
    // `dataItemColumnValueExtractor` merges `stagedValue` over the page, so a committed edit renders
    // for free (`commitCurrentEdit` calls `updateRow`). A discard, a delete toggle or a reload-free
    // commit change `pendingRowClasses` outside any edit-commit path, so without this the row keeps
    // stale rails/strike-through/text. Invalidate the union of newly and previously staged state
    // (a discard's new set is empty) and re-render.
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
  // `row` is a *page* row index, `col` a *display* column index. SlickGrid's scrollCellIntoView
  // wants a display *position* and a column index counting the gutter in slot 0.
  // `displayPositionOf` is identity while unfiltered.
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
  <!-- The outer div is the empty states' positioning context (`.no-rows { position: absolute;
       inset: 0 }`) and carries `data-testid="data-grid"`; `rootRef` is the inner `.slick-grid-mount`,
       the one div SlickGrid touches, so an overlaid empty state is never wiped by its DOM writes.
       The rowColoring class is Vue reactivity on a template binding (settingsStore is reactive), not
       a watch. -->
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
