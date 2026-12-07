<script setup lang="ts">
import type { ColumnDescriptor } from '@shared/protocol/page';
import type { VirtualItem } from '@tanstack/vue-virtual';
import EmptyState from '@theme/components/EmptyState.vue';
import { Alert, AlertDescription } from '@theme/components/ui/alert';
import { t } from '@theme/i18n';
import { ICON } from '@theme/icons';
import { rowVariants } from '@theme/lib/rowVariants';
import { cn } from '@theme/lib/utils';
import { useListNavigation } from '@workbench/behaviour/listNavigation';
import { useVirtualRows } from '@workbench/behaviour/virtualRows';
import { useRowHeight } from '@workbench/lib/rowHeight';
import { useContextMenuStore } from '@workbench/state/contextMenu';
import { computed, ref, watch } from 'vue';
import { type SelectedCell, useCellSelectionStore } from '../../state/cellSelection';
import { INLINE_CHARS, parseInline } from '../../workers/parse/client';
import { useParseWorker } from '../../workers/parse/useParseWorker';
import DocumentRow from '../shared/document/DocumentRow.vue';
import DocumentTree from '../shared/document/DocumentTree.vue';
import { type DocumentRowView, useDocumentRowsStore } from '../shared/document/rows';
import { datasetNumber } from '../shared/eventCoords';
import { displayText } from '../shared/page/display';
import { createMatchIndex } from '../shared/page/search';
import { pageRowWindow, reportVisibleWindow } from '../shared/page/visibleRows';
import ConsoleSlickGrid from './ConsoleSlickGrid.vue';
import type { CopyAllFormat } from './copyAll';
import { mongoDocumentRowMenu, rowAsJsonMenu } from './menu';
import {
  documentId,
  documentRow,
  getPage,
  keyValueRow,
  pageVersion,
  setVisibleWindow,
} from './resultPages';
import type { ResultViewState } from './resultViewState';
import { kvRowClass, virtualRowClass } from './rowLines';
import { type Match, matchedRows, searchState } from './search';
import { useConsoleViewStore } from './state';
import { useDocumentResultHeights } from './useDocumentResultHeights';
import { useResultScrollState } from './useResultScrollState';

const cellSelectionStore = useCellSelectionStore();
const contextMenuStore = useContextMenuStore();
const parse = useParseWorker();
const documentRowsStore = useDocumentRowsStore();
const consoleViewStore = useConsoleViewStore();

// Switch over a result's kind. Tabular uses ConsoleSlickGrid.vue; document and key-value use
// VirtualList. No write-back target, so `onEdit` is unset and the editor is read-only.
const props = defineProps<{
  pageKey: string;
  tabId: string;
  connectionId: string | null;
  path: string;
  /**
   * Opt-in view-state persistence (proof window): restored on mount, reported on scroll, click and
   * expansion. `undefined` for the console.
   */
  viewState?: ResultViewState | null;
  /** Proof window: documents open expanded on mount, key-value rows grow to content. */
  autoExpand?: boolean;
  /** Proof window: visible row and cell lines. */
  lined?: boolean;
}>();
const emit = defineEmits<{
  'update:viewState': [state: ResultViewState];
  ready: [];
}>();

const { single: rowHeight } = useRowHeight();

const page = computed(() => {
  // Establishes the reactive dependency: the page object is frozen and non-reactive.
  void pageVersion.n;
  return getPage(props.pageKey);
});

// ConsoleSlickGrid.vue's expose contract: not virtualized, no `scrollToIndex`.
const tabularGridRef = ref<{ goToMatch: (match: Match) => void } | null>(null);

const displayRows = computed<number[] | null>(() => matchedRows(props.tabId));
const rowIndices = computed(() => {
  void pageVersion.n;
  if (displayRows.value) return displayRows.value;
  return Array.from({ length: page.value?.rowCount ?? 0 }, (_, i) => i);
});

// Head-row/DocumentTree pair as the Mongo data tab, collapsed by default. Bounded by the rendered
// window: parsing a 10 000-document result froze the renderer.
const visibleDocRows = computed(() => {
  void pageVersion.n;
  void documentRowsStore.rowsVersion.n;
  const out: { vi: VirtualItem; view: DocumentRowView }[] = [];
  for (const vi of docVirtual.virtualItems.value) {
    const row = rowIndices.value[vi.index];
    const view = row === undefined ? null : documentRowsStore.rowView(props.pageKey, row);
    if (view) out.push({ vi, view });
  }
  return out;
});

function onToggleDocExpanded(id: string): void {
  consoleViewStore.toggleResultDocExpanded(props.tabId, props.pageKey, id);
  emitViewState();
}

const docScrollEl = ref<HTMLElement | null>(null);
const {
  heights: documentRowHeights,
  hasExpanded: hasExpandedDocs,
  fillWindow: fillWindowLineCounts,
} = useDocumentResultHeights({
  tabId: () => props.tabId,
  pageKey: () => props.pageKey,
  page: () => page.value,
  rowIndices: () => rowIndices.value,
  scrollEl: docScrollEl,
});
const docVirtual = useVirtualRows({
  count: () => rowIndices.value.length,
  rowHeight: () => documentRowsStore.rowHeight(props.pageKey, 0, null, false),
  rowHeights: () => documentRowHeights.value,
  scrollElement: docScrollEl,
});

const kvScrollEl = ref<HTMLElement | null>(null);
const kvVirtual = useVirtualRows({
  count: () => rowIndices.value.length,
  rowHeight: () => rowHeight.value,
  scrollElement: kvScrollEl,
});

const selectedKey = computed(() => (selected.value ? String(selected.value.row) : null));
const docNav = useListNavigation<number>({
  container: docScrollEl,
  items: () => rowIndices.value,
  key: (row) => String(row),
  activeKey: computed({
    get: () => selectedKey.value,
    set: (key) => {
      if (key !== null) selectDocumentRow(Number(key));
    },
  }),
  onOpen: (row) => {
    const id = documentId(props.pageKey, row);
    if (id !== null) onToggleDocExpanded(id);
  },
  onSelect: selectDocumentRow,
  onMenu: (row, rect) =>
    contextMenuStore.openContextMenuAt(rect.left, rect.bottom, documentRowMenu(row), {
      onRestoreFocus: () => void docNav.focusKey(String(row)),
    }),
  scrollToIndex: (index) => docVirtual.scrollToIndex(index),
  rendered: () => docVirtual.virtualItems.value,
});
const kvNav = useListNavigation<number>({
  container: kvScrollEl,
  items: () => rowIndices.value,
  key: (row) => String(row),
  activeKey: computed({
    get: () => selectedKey.value,
    set: (key) => {
      if (key !== null) selectKeyValueRow(Number(key));
    },
  }),
  onSelect: selectKeyValueRow,
  onMenu: (row, rect) =>
    contextMenuStore.openContextMenuAt(rect.left, rect.bottom, keyValueRowMenu(row), {
      onRestoreFocus: () => void kvNav.focusKey(String(row)),
    }),
  scrollToIndex: (index) => kvVirtual.scrollToIndex(index),
  rendered: () => kvVirtual.virtualItems.value,
});

// Search state keyed by tabId. Virtualizer positions index `rowIndices` (ascending, non-contiguous
// while filtering); the same bounds prune resultPages.ts's decode cache.
watch(kvVirtual.virtualItems, (items) => {
  const win = pageRowWindow(items, rowIndices.value);
  if (win) reportVisibleWindow(props.tabId, win.from, win.to, setVisibleWindow, props.pageKey);
});

watch(docVirtual.virtualItems, (items) => {
  const win = pageRowWindow(items, rowIndices.value);
  if (!win) return;
  reportVisibleWindow(props.tabId, win.from, win.to, setVisibleWindow, props.pageKey);
  // Keeps rows.ts's parseCache to the rendered window (docs/architecture/storage.md, Caching).
  documentRowsStore.pruneRows(props.pageKey, win.from, win.to);
  fillWindowLineCounts(items);
});
watch(hasExpandedDocs, () => fillWindowLineCounts(docVirtual.virtualItems.value));

// Expand-all/collapse-all, exposed like goToMatch; ConsoleView.vue's toolbar decides if the result
// is document-shaped.
function openAllDocs(): void {
  consoleViewStore.setAllResultDocsExpanded(
    props.tabId,
    props.pageKey,
    rowIndices.value.flatMap((row) => documentId(props.pageKey, row) ?? []),
    true,
  );
}
function expandAll(): void {
  openAllDocs();
  emitViewState();
}
function collapseAll(): void {
  consoleViewStore.setAllResultDocsExpanded(props.tabId, props.pageKey, [], false);
  emitViewState();
}

// Dynamic-height key-value rows (autoExpand): the virtualizer measures each rendered row.
function measureKvRow(el: unknown): void {
  if (el instanceof HTMLElement) kvVirtual.virtualizer.value.measureElement(el);
}
function kvRowAt(row: number) {
  return keyValueRow(props.pageKey, row) ?? { field: '', value: '' };
}

const selected = ref<{ row: number; col: number } | null>(null);

// Restore saved state: expansion into the store before the first row renders, highlight into the
// local ref. Scroll applies once mounted.
const saved = props.viewState;
if (props.autoExpand && page.value?.kind === 'document') openAllDocs();
if (saved) {
  if (!props.autoExpand) {
    for (const id of saved.expanded) {
      if (!consoleViewStore.isResultDocExpanded(props.tabId, props.pageKey, id)) {
        consoleViewStore.toggleResultDocExpanded(props.tabId, props.pageKey, id);
      }
    }
  }
  if (saved.selectedRow !== null) selected.value = { row: saved.selectedRow, col: 0 };
}
const { report: emitViewState } = useResultScrollState({
  viewState: () => props.viewState,
  page: () => page.value,
  scrollEl: () => (page.value?.kind === 'document' ? docScrollEl.value : kvScrollEl.value),
  selectedRow: () => selected.value?.row ?? null,
  expandedIds: () => consoleViewStore.resultDocExpandedIds(props.tabId, props.pageKey),
  onState: (state) => emit('update:viewState', state),
  onReady: () => emit('ready'),
});

function onDocScroll(): void {
  docVirtual.onScroll();
  emitViewState();
}

function onKeyValueScroll(): void {
  kvVirtual.onScroll();
  emitViewState();
}

function isSelected(row: number, col: number): boolean {
  return selected.value?.row === row && selected.value?.col === col;
}

// `selected` is only the last click: an index into a replaced page identifies nothing. Clear on
// page identity, not the counter every console tab bumps.
watch([() => props.pageKey, page], () => {
  selected.value = null;
  cellSelectionStore.clearSelectedCellFor(props.tabId);
});

const matchIndex = createMatchIndex(searchState, () => props.tabId);
function isSearchMatch(row: number, col: number): boolean {
  return matchIndex.value?.has(row, col) ?? false;
}
function isCurrentSearchMatch(row: number, col: number): boolean {
  return matchIndex.value?.isCurrent(row, col) ?? false;
}

// Go-to-match: `rowIndices` is the filtered array under the filter toggle, so look up the page row
// by position.
function goToMatch(match: Match): void {
  if (page.value?.kind === 'tabular') {
    tabularGridRef.value?.goToMatch(match);
    return;
  }
  const index = rowIndices.value.indexOf(match.row);
  if (index < 0) return;
  if (page.value?.kind === 'document') docVirtual.scrollToIndex(index);
  else kvVirtual.scrollToIndex(index);
}
defineExpose({ goToMatch, expandAll, collapseAll });

function publish(selectedCell: Omit<SelectedCell, 'tabId' | 'connectionId' | 'path'>): void {
  cellSelectionStore.publishSelectedCell({
    tabId: props.tabId,
    connectionId: props.connectionId,
    path: props.path,
    ...selectedCell,
  });
}

function selectDocumentRow(row: number): void {
  selected.value = { row, col: 0 };
  emitViewState();
}

function selectKeyValueRow(row: number): void {
  selected.value = { row, col: 0 };
  emitViewState();
  const kv = kvRowAt(row);
  const column: ColumnDescriptor = {
    name: kv.field || 'value',
    dataType: 'text',
    typeClass: 'text',
    nullable: false,
    isPrimaryKey: false,
    generated: false,
  };
  publish({
    columnIndex: 0,
    column,
    row,
    value: kv.value,
    truncated: false,
    hasPrimaryKey: false,
  });
}

// Reads the row index from a data-* attribute so the template binds a stable module-scope handler
// (a v-for closure is never cached).
function selectKeyValueRowFromEvent(e: MouseEvent): void {
  const r = datasetNumber(e.currentTarget, 'row');
  if (r !== null) selectKeyValueRow(r);
}

// List navigation claims Enter and arrows; Space mirrors a click.
function selectKeyValueRowFromKeydown(e: KeyboardEvent): void {
  if (e.key !== ' ') return;
  e.preventDefault();
  const r = datasetNumber(e.currentTarget, 'row');
  if (r !== null) selectKeyValueRow(r);
}

// Row menu: documents get the Shell/Canonical/Relaxed submenus (`mongoDocumentRowMenu`); key-value
// has no EJSON format (`rowAsJsonMenu`). Copy failures land in a local ref.
const copyError = ref<string | null>(null);
function onCopyError(message: string): void {
  copyError.value = message;
}

// Copy-all bodies are thunks run only on "Copy all as JSON": a right-click must not decode the page
// or undo cache pruning.
function documentRowMenu(index: number) {
  const body = documentRow(props.pageKey, index)?.body ?? '';
  const allBodies = () =>
    rowIndices.value.map((row) => documentRow(props.pageKey, row)?.body ?? '');
  // Over the inline threshold the encode runs in the shared parse worker: a 10 000-document page
  // blocks the main thread for hundreds of ms.
  const allText = (format: CopyAllFormat): Promise<string> => {
    const bodies = allBodies();
    const chars = bodies.reduce((n, b) => n + b.length, 0);
    return chars <= INLINE_CHARS
      ? Promise.resolve(parseInline('ejson.copyAll', { format, bodies }))
      : parse.run('ejson.copyAll', { format, bodies });
  };
  return mongoDocumentRowMenu({ body, allText, onError: onCopyError });
}

function onDocumentRowContextMenu(e: MouseEvent, index: number): void {
  e.preventDefault();
  contextMenuStore.openContextMenu(e, documentRowMenu(index), {
    onRestoreFocus: () => void docNav.focusKey(String(index)),
  });
}

function keyValueRowMenu(row: number) {
  const kv = kvRowAt(row);
  const json = JSON.stringify({ [kv.field]: kv.value }, null, 2);
  const allJson = () =>
    rowIndices.value.map((r) => {
      const entry = kvRowAt(r);
      return JSON.stringify({ [entry.field]: entry.value }, null, 2);
    });
  return rowAsJsonMenu({ json, allJson, onError: onCopyError });
}

function onKeyValueRowContextMenu(e: MouseEvent, row: number): void {
  e.preventDefault();
  contextMenuStore.openContextMenu(e, keyValueRowMenu(row), {
    onRestoreFocus: () => void kvNav.focusKey(String(row)),
  });
}

function onKeyValueRowContextMenuFromEvent(e: MouseEvent): void {
  const r = datasetNumber(e.currentTarget, 'row');
  if (r !== null) onKeyValueRowContextMenu(e, r);
}
</script>

<template>
  <div
    class="h-full min-h-0 flex flex-col text-kira-md font-data"
    data-testid="console-result-grid"
  >
    <Alert strip v-if="copyError" variant="error" data-testid="console-copy-error">
      <AlertDescription>{{ copyError }}</AlertDescription>
    </Alert>
    <EmptyState
      v-if="page?.rowCount === 0"
      class="no-rows absolute inset-0"
      icon="table"
      :title="t('studio.common.noRows.empty')"
    />
    <div v-else-if="!page" class="no-rows absolute inset-0" />
    <EmptyState
      v-else-if="rowIndices.length === 0"
      class="no-rows absolute inset-0"
      data-testid="console-no-matching-rows"
      :icon="ICON.search"
      :title="t('studio.common.noMatchingRows.empty')"
    />
    <ConsoleSlickGrid
      v-else-if="page.kind === 'tabular'"
      :key="pageKey"
      ref="tabularGridRef"
      :page-key="pageKey"
      :tab-id="tabId"
      :connection-id="connectionId"
      :path="path"
      :lined="lined"
      class="flex-1 min-h-0"
      :view-state="viewState"
      @copy-error="onCopyError"
      @update:view-state="emit('update:viewState', $event)"
      @ready="emit('ready')"
    />
    <div
      v-else-if="page.kind === 'document'"
      ref="docScrollEl"
      class="flex-1 min-h-0 p-1 overflow-auto"
      data-testid="virtual-list"
      role="listbox"
      :aria-label="t('studio.common.documents.aria')"
      @scroll="onDocScroll"
    >
      <div class="relative" :style="{ height: `${docVirtual.totalSize.value}px` }">
        <!-- Read-only DocumentRow copy, no pointer cursor outside its head. -->
        <DocumentRow
          v-for="{ vi, view } in visibleDocRows"
          :key="String(vi.key)"
          :class="virtualRowClass(lined, 'cursor-default')"
          data-testid="console-result-doc-row"
          :data-row="view.index"
          :view="view"
          :row-scope="pageKey"
          :nav-props="docNav.rowProps(String(view.index))"
          :expanded="consoleViewStore.isResultDocExpanded(tabId, pageKey, view.id)"
          :selected="isSelected(view.index, 0)"
          :search-match="isSearchMatch(view.index, 0)"
          :search-match-current="isCurrentSearchMatch(view.index, 0)"
          :style="{ transform: `translateY(${vi.start}px)` }"
          @toggle="onToggleDocExpanded(view.id)"
          @select="selectDocumentRow(view.index)"
          @contextmenu="onDocumentRowContextMenu($event, view.index)"
        >
          <template #body>
            <div
              v-if="consoleViewStore.isResultDocExpanded(tabId, pageKey, view.id)"
              class="flex-1 min-h-0 bg-elevated overflow-hidden select-text"
              data-testid="document-body"
            >
              <DocumentTree
                v-if="view.root"
                :tab-id="pageKey"
                :row="view.index"
                @toggle-path="(path) => documentRowsStore.togglePath(pageKey, view.index, path)"
              />
              <pre
                v-else
                class="m-0 whitespace-pre-wrap break-words font-data py-1 px-2"
              >{{ documentRow(pageKey, view.index)?.body }}</pre>
            </div>
          </template>
        </DocumentRow>
      </div>
    </div>
    <div
      v-else
      ref="kvScrollEl"
      class="flex-1 min-h-0 overflow-auto"
      data-testid="virtual-list"
      role="listbox"
      :aria-label="t('studio.console.result.rows.aria')"
      @scroll="onKeyValueScroll"
    >
      <div class="relative" :style="{ height: `${kvVirtual.totalSize.value}px` }">
        <div
          v-for="vi in kvVirtual.virtualItems.value"
          :key="String(vi.key)"
          class="flex w-(--total-width)"
          data-testid="console-result-kv-row"
          :data-row="rowIndices[vi.index]"
          :class="kvRowClass(lined)"
          :ref="autoExpand ? measureKvRow : undefined"
          :data-index="vi.index"
          :style="
            autoExpand
              ? { transform: `translateY(${vi.start}px)` }
              : { height: `${vi.size}px`, transform: `translateY(${vi.start}px)` }
          "
          role="option"
          v-bind="kvNav.rowProps(String(rowIndices[vi.index]))"
          :tabindex="kvNav.tabindexFor(String(rowIndices[vi.index]))"
          :aria-selected="isSelected(rowIndices[vi.index]!, 0)"
          @click="selectKeyValueRowFromEvent"
          @keydown="selectKeyValueRowFromKeydown"
          @contextmenu="onKeyValueRowContextMenuFromEvent"
        >
          <div
            class="cell"
            :class="
              cn(
                rowVariants({
                  layout: 'tree',
                  selected: isSelected(rowIndices[vi.index]!, 0),
                  muted: true,
                }),
                'w-52 select-text px-2',
                autoExpand ? 'whitespace-pre-wrap break-words' : 'overflow-hidden text-ellipsis',
                {
                  'search-match bg-search-match': isSearchMatch(rowIndices[vi.index]!, 0),
                  'search-match-current bg-search-match-current': isCurrentSearchMatch(
                    rowIndices[vi.index]!,
                    0,
                  ),
                },
                isCurrentSearchMatch(rowIndices[vi.index]!, 0) && 'text-bg',
              )
            "
          >
            {{ displayText(kvRowAt(rowIndices[vi.index]!).field) }}
          </div>
          <div
            class="cell"
            :class="
              cn(
                rowVariants({ layout: 'tree', selected: isSelected(rowIndices[vi.index]!, 1) }),
                'flex-1 select-text whitespace-pre-wrap break-words px-2',
                !autoExpand && 'overflow-hidden',
                {
                  'search-match bg-search-match': isSearchMatch(rowIndices[vi.index]!, 1),
                  'search-match-current bg-search-match-current text-bg': isCurrentSearchMatch(
                    rowIndices[vi.index]!,
                    1,
                  ),
                },
              )
            "
          >
            {{ displayText(kvRowAt(rowIndices[vi.index]!).value) }}
          </div>
        </div>
      </div>
    </div>
  </div>
</template>
