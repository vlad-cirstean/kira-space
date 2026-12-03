import type { SortSpec } from '@shared/domain/queries';
import type { PageCursor } from '@shared/protocol/dataOps';
import { defineStore } from 'pinia';
import { pinia } from '../../../state/pinia';
import type { DocumentTabState } from '../../../state/tabDomain';
import { useTabsStore } from '../../../state/tabs';
import { data } from '../../bridge/data';
import { useStaleDataStore } from '../../state/staleData';
import { registerTabCount, registerTabReload } from '../../state/viewCommands';
import { runPagedLoad } from '../shared/page/load';
import { createPageNavigation, pageOffsetCursor } from '../shared/page/navigation';
import {
  applyPagePosition,
  clearCount,
  createRuntimeStore,
  defaultPagedRuntime,
  type PagedViewRuntime,
  runTabCount,
} from '../shared/viewOp';
import { setPage } from './page';

// Mirrors views/grid/state.ts's DataViewRuntime. Projection, sort and pageSize live on
// DocumentTabState, so only `searchOpen` and `selectedRow` are view-local.
interface DocumentViewRuntime extends PagedViewRuntime {
  rowCount: number;
  prevToken: string | null;
  /** Highlight-only row index: a document has no columns to select and no cell editor dock. */
  selectedRow: number | null;
  /** Unapplied filter-row text; `null` shows the committed value. Survives a tab switch. */
  searchDraft: string | null;
  sortDraft: string | null;
}

function defaultRuntime(): DocumentViewRuntime {
  return {
    ...defaultPagedRuntime(),
    rowCount: 0,
    prevToken: null,
    selectedRow: null,
    searchDraft: null,
    sortDraft: null,
  };
}

export const useDocumentViewStore = defineStore('documentView', () => {
  const { runtime, ensureRuntime, setActionError, toggleSearchOpen, setSearchOpen } =
    createRuntimeStore<DocumentViewRuntime>(defaultRuntime);

  // Mirrors grid `load()`: `revertPageIndexOnFailure` is the pageIndex before the optimistic
  // advance, since a failed load never calls setPage.
  async function load(
    tabId: string,
    cursor?: PageCursor,
    revertPageIndexOnFailure?: number,
  ): Promise<void> {
    const tab = useTabsStore().findDocumentTab(tabId);
    if (!tab?.connectionId) return;
    const rt = ensureRuntime(tabId);
    // Mirrors grid `load()`: the fallback cursor tracks `pageIndex * pageSize`, so a bare
    // `load(tabId)` re-fetches the current page.
    const effectiveCursor: PageCursor =
      cursor ?? pageOffsetCursor(tab.state.pageIndex, tab.state.pageSize);

    await runPagedLoad({
      rt,
      runtime,
      id: tabId,
      read: (opId) =>
        data.read({
          opId,
          tabId,
          connectionId: tab.connectionId as string,
          path: tab.path,
          projection: tab.state.projection,
          filter: tab.state.search.trim() === '' ? null : tab.state.search,
          sort: tab.state.sort,
          pageSize: tab.state.pageSize,
          cursor: effectiveCursor,
        }),
      expectKind: 'document',
      tabNoun: 'document tab',
      apply: (page) => {
        setPage(tabId, page);
        useStaleDataStore().stamp(tabId, tab.connectionId as string);
        applyPagePosition(rt, page);
      },
      onFailure: (superseded) => {
        if (!superseded && revertPageIndexOnFailure !== undefined) {
          useTabsStore().patchDocumentTabState(tabId, { pageIndex: revertPageIndexOnFailure });
        }
      },
    });
  }

  async function reload(tabId: string): Promise<void> {
    const tab = useTabsStore().findDocumentTab(tabId);
    if (!tab?.connectionId) return;
    await data.invalidate(tab.connectionId, tab.path);
    await load(tabId);
  }

  async function runCount(tabId: string): Promise<void> {
    const tab = useTabsStore().findDocumentTab(tabId);
    if (!tab?.connectionId) return;
    const connectionId = tab.connectionId;
    const rt = ensureRuntime(tabId);
    await runTabCount(rt, {
      tabId,
      connectionId,
      path: tab.path,
      filter: tab.state.search.trim() === '' ? null : tab.state.search,
    });
  }

  // Mongo supports arbitrary skip()/limit() offsets (unlike Redis SCAN or Kafka/SQS), so a page-N
  // jump works; goLast requires a count.
  const { stop, goNext, goPrev, goFirst, goLast, goToPage, restart } = createPageNavigation({
    tab: (tabId) => useTabsStore().findDocumentTab(tabId)?.state,
    patch: (tabId, p) => useTabsStore().patchDocumentTabState(tabId, p),
    runtime: (tabId) => runtime[tabId],
    ensureRuntime,
    load,
  });

  function setSearch(tabId: string, text: string): void {
    // A count under the previous search text answers a different question, as grid/state.ts
    // setFilter.
    clearCount(ensureRuntime(tabId));
    void restart(tabId, { search: text });
  }

  // Each setter resets `pageIndex` to 0: a new filter, sort, projection or pageSize invalidates
  // "page N". Cursor paging only for unset or `_id` sort.
  const setProjection = (tabId: string, projection: string[] | null): void =>
    void restart(tabId, { projection });

  const setSort = (tabId: string, sort: SortSpec | null): void => void restart(tabId, { sort });

  const setPageSize = (tabId: string, pageSize: DocumentTabState['pageSize']): void =>
    void restart(tabId, { pageSize });

  // The clicked row's highlight: no cell editor dock to publish into. Plain runtime field, not
  // persisted.
  function selectRow(tabId: string, row: number | null): void {
    ensureRuntime(tabId).selectedRow = row;
  }

  // Expanded by default: `expanded[id] === undefined` means expanded, only `false` collapses; old
  // `{}` tabs now mean all expanded, so no migration.
  function isDocumentExpanded(tabId: string, id: string): boolean {
    const tab = useTabsStore().findDocumentTab(tabId);
    return tab ? tab.state.expanded[id] !== false : true;
  }

  function toggleExpanded(tabId: string, id: string): void {
    const tab = useTabsStore().findDocumentTab(tabId);
    if (!tab) return;
    const expanded = { ...tab.state.expanded };
    if (isDocumentExpanded(tabId, id)) {
      expanded[id] = false;
    } else {
      // Deleting the key keeps the map from growing an entry per row ever touched.
      delete expanded[id];
    }
    useTabsStore().patchDocumentTabState(tabId, { expanded });
  }

  // *Expand all* clears the map (10 000 rows persist no keys). *Collapse all* merges one `false`
  // per row, keeping other pages' entries.
  function setAllExpanded(tabId: string, ids: string[], value: boolean): void {
    if (value) {
      useTabsStore().patchDocumentTabState(tabId, { expanded: {} });
      return;
    }
    const tab = useTabsStore().findDocumentTab(tabId);
    const expanded: Record<string, boolean> = { ...tab?.state.expanded };
    for (const id of ids) expanded[id] = false;
    useTabsStore().patchDocumentTabState(tabId, { expanded });
  }

  /** Shown page is stale: connection gone, or read under another session. */
  function isStale(tabId: string): boolean {
    return useStaleDataStore().isTabStale(
      tabId,
      useTabsStore().findDocumentTab(tabId)?.connectionId,
    );
  }

  function setFilterDraft(
    tabId: string,
    draft: { search?: string | null; sort?: string | null },
  ): void {
    const rt = ensureRuntime(tabId);
    if (draft.search !== undefined) rt.searchDraft = draft.search;
    if (draft.sort !== undefined) rt.sortDraft = draft.sort;
  }

  return {
    runtime,
    isStale,
    setFilterDraft,
    load,
    reload,
    runCount,
    stop,
    goNext,
    goPrev,
    goFirst,
    goLast,
    goToPage,
    setSearch,
    setProjection,
    setSort,
    setPageSize,
    selectRow,
    isDocumentExpanded,
    toggleExpanded,
    setAllExpanded,
    setActionError,
    toggleSearchOpen,
    setSearchOpen,
  };
});

// project/ reaches reload/runCount through state/viewCommands.ts's registry.
registerTabReload('document', (tabId) => useDocumentViewStore(pinia).reload(tabId));
registerTabCount('document', (tabId) => useDocumentViewStore(pinia).runCount(tabId));
