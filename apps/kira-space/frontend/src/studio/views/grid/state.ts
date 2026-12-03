import type { SortSpec } from '@shared/domain/queries';
import type { ObjectMeta } from '@shared/domain/tree';
import type { PageCursor } from '@shared/protocol/dataOps';
import { t } from '@theme/i18n';
import { defineStore } from 'pinia';
import { pinia } from '../../../state/pinia';
import type { DataTabState } from '../../../state/tabDomain';
import { useTabsStore } from '../../../state/tabs';
import { control } from '../../bridge/control';
import { data } from '../../bridge/data';
import { useStaleDataStore } from '../../state/staleData';
import {
  registerDataQueryCommands,
  registerTabCount,
  registerTabReload,
  reloadTabsForTarget,
} from '../../state/viewCommands';
import { runPagedLoad } from '../shared/page/load';
import { createPageNavigation, pageOffsetCursor } from '../shared/page/navigation';
import type { Selection } from '../shared/slick/selection';
import {
  applyPagePosition,
  clearCount,
  createRuntimeStore,
  defaultPagedRuntime,
  type PagedViewRuntime,
  runTabCount,
} from '../shared/viewOp';
import { clearCellFocus } from './focusRequest';
import { getPage, setPage } from './page';
import { usePendingChangesStore } from './pendingChanges';

// `Selection` lives in views/shared/slick/selection.ts (console needs it too), re-exported here.
export type { Selection };

interface DataViewRuntime extends PagedViewRuntime {
  meta: ObjectMeta | null; // from kira:tree:describe; feeds the projection menu
  lastStrategy: 'keyset' | 'offset';
  prevToken: string | null;
  selection: Selection | null;
  /**
   * Per-tab masking preview, session-only (a masked view must not outlive the session). A
   * convenience, not a security boundary: the MCP path is.
   */
  maskPreview: boolean;
  /**
   * Widths measured for the column set `key` names; reused across reloads while it is unchanged.
   */
  settledWidths: { key: string; widths: Record<string, number> } | null;
  /** Unapplied filter-row text; `null` shows the committed value. */
  whereDraft: string | null;
  orderByDraft: string | null;
}

function defaultRuntime(): DataViewRuntime {
  return {
    ...defaultPagedRuntime(),
    meta: null,
    lastStrategy: 'offset',
    prevToken: null,
    selection: null,
    maskPreview: false,
    settledWidths: null,
    whereDraft: null,
    orderByDraft: null,
  };
}

export const useGridViewStore = defineStore('gridView', () => {
  const { runtime, ensureRuntime, setActionError, toggleSearchOpen, setSearchOpen } =
    createRuntimeStore<DataViewRuntime>(defaultRuntime, { onClose: clearCellFocus });

  /**
   * Guard here, not per caller: `markColumnMaskKind` could turn preview on with a staged edit. `on
   * && hasPending` is refused.
   */
  function setMaskPreview(tabId: string, on: boolean): boolean {
    if (on && usePendingChangesStore().hasPending(tabId)) return false;
    ensureRuntime(tabId).maskPreview = on;
    return true;
  }
  function toggleMaskPreview(tabId: string): void {
    const rt = ensureRuntime(tabId);
    if (!rt.maskPreview && usePendingChangesStore().hasPending(tabId)) return;
    rt.maskPreview = !rt.maskPreview;
  }

  async function loadMeta(tabId: string): Promise<void> {
    const tab = useTabsStore().findDataTab(tabId);
    if (!tab?.connectionId) return;
    const rt = ensureRuntime(tabId);
    try {
      const result = await control.treeDescribe(tab.connectionId, tab.path);
      rt.meta = result.meta;
    } catch {
      // Projection menu is a nicety: a failure must not block reading rows.
    }
  }

  // `revertPageIndexOnFailure` is the pageIndex before the optimistic advance: a failed load never
  // calls `setPage`.
  async function load(
    tabId: string,
    cursor?: PageCursor,
    revertPageIndexOnFailure?: number,
  ): Promise<void> {
    await loadPage(tabId, cursor, revertPageIndexOnFailure);
  }

  /** `load`, reporting whether the read's page was applied. */
  async function loadPage(
    tabId: string,
    cursor?: PageCursor,
    revertPageIndexOnFailure?: number,
  ): Promise<boolean> {
    const tab = useTabsStore().findDataTab(tabId);
    if (!tab?.connectionId) return false;
    const rt = ensureRuntime(tabId);

    const effectiveCursor: PageCursor =
      cursor ?? pageOffsetCursor(tab.state.pageIndex, tab.state.pageSize);

    // A 'data' tab exists only against a tabular adapter, so `expectKind` narrows. A failure keeps
    // A 'data' tab exists only against a tabular adapter, so `expectKind` narrows. A failure keeps
    // the previous page.
    return runPagedLoad({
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
          filter: tab.state.filter,
          sort: tab.state.sort,
          pageSize: tab.state.pageSize,
          cursor: effectiveCursor,
        }),
      expectKind: 'tabular',
      tabNoun: 'data tab',
      apply: (page) => {
        const strategy = page.position.strategy;
        if (strategy !== 'keyset' && strategy !== 'offset') {
          throw new Error(`unexpected ${strategy} pagination for a tabular page`);
        }
        setPage(tabId, page);
        useStaleDataStore().stamp(tabId, tab.connectionId as string);
        applyPagePosition(rt, page);
        rt.lastStrategy = strategy;
        if (!rt.meta) void loadMeta(tabId);
      },
      onFailure: (superseded) => {
        if (!superseded && revertPageIndexOnFailure !== undefined) {
          useTabsStore().patchDataTabState(tabId, { pageIndex: revertPageIndexOnFailure });
        }
        clearCellFocus(tabId);
      },
    });
  }

  // The explicit ↻ Refresh: hard-drops both pages and the count (`scope: 'all'`).
  async function reload(tabId: string): Promise<void> {
    const tab = useTabsStore().findDataTab(tabId);
    if (!tab?.connectionId) return;
    await data.invalidate(tab.connectionId, tab.path);
    await load(tabId, pageOffsetCursor(tab.state.pageIndex, tab.state.pageSize));
  }

  // Post-commit reload: `scope: 'pages'` keeps the stale count mark. `strict` throws on a read with
  // no page, which lost-ack reconcile must not mistake for the table.
  async function reloadAfterMutation(tabId: string, opts?: { strict?: boolean }): Promise<void> {
    const tab = useTabsStore().findDataTab(tabId);
    if (!tab?.connectionId) return;
    const strict = opts?.strict === true;
    const requireLoaded = (loaded: boolean): void => {
      if (strict && !loaded) {
        throw new Error(runtime[tabId]?.error?.message ?? t('studio.common.connectionLost.error'));
      }
    };
    await data.invalidate(tab.connectionId, tab.path, 'pages');
    requireLoaded(await loadPage(tabId, pageOffsetCursor(tab.state.pageIndex, tab.state.pageSize)));
    // A commit deleting every row on the page would leave an empty grid labelled page N: step back
    // one page.
    const reloadedTab = useTabsStore().findDataTab(tabId);
    const reloadedPage = getPage(tabId);
    if (
      reloadedPage &&
      reloadedPage.rowCount === 0 &&
      reloadedTab &&
      reloadedTab.state.pageIndex > 0
    ) {
      const prevIndex = reloadedTab.state.pageIndex - 1;
      useTabsStore().patchDataTabState(tabId, { pageIndex: prevIndex });
      requireLoaded(await loadPage(tabId, pageOffsetCursor(prevIndex, tab.state.pageSize)));
    }
    // The toolbar's `rt.count` mirror must pick up the server-side stale mark, or `runCount` reads
    // the stale L3 entry. Skipped without a prior count.
    if (runtime[tabId]?.count) await runCount(tabId);
    reloadTabsForTarget(tab.connectionId, tab.path, tabId);
  }

  async function runCount(tabId: string): Promise<void> {
    const tab = useTabsStore().findDataTab(tabId);
    if (!tab?.connectionId) return;
    const connectionId = tab.connectionId;
    const rt = ensureRuntime(tabId);
    await runTabCount(rt, { tabId, connectionId, path: tab.path, filter: tab.state.filter });
  }

  // Every state-changing control (`restart`) resets to page 0 (tokens go stale); goLast needs a
  // count (the toolbar disables it until Σ).
  const { stop, goNext, goPrev, goFirst, goLast, goToPage, restart } = createPageNavigation({
    tab: (tabId) => useTabsStore().findDataTab(tabId)?.state,
    patch: (tabId, p) => useTabsStore().patchDataTabState(tabId, p),
    runtime: (tabId) => runtime[tabId],
    ensureRuntime,
    load,
  });

  const setPageSize = (tabId: string, pageSize: DataTabState['pageSize']): Promise<void> =>
    restart(tabId, { pageSize });

  const setProjection = (tabId: string, projection: string[] | null): Promise<void> =>
    restart(tabId, { projection });

  function setFilter(tabId: string, filter: string | null): Promise<void> {
    // A count under the previous WHERE answers another question: `stale` would leave a wrong `of
    // M`. Projection/sort setters keep it.
    clearCount(ensureRuntime(tabId));
    return restart(tabId, { filter });
  }

  const setSort = (tabId: string, sort: SortSpec | null): Promise<void> => restart(tabId, { sort });

  function setColumnOrder(tabId: string, columnOrder: string[] | null): void {
    useTabsStore().patchDataTabState(tabId, { columnOrder });
  }

  function settledWidthsFor(tabId: string): DataViewRuntime['settledWidths'] {
    return runtime[tabId]?.settledWidths ?? null;
  }

  function setSettledWidths(tabId: string, key: string, widths: Record<string, number>): void {
    ensureRuntime(tabId).settledWidths = { key, widths };
  }

  function setFilterDraft(
    tabId: string,
    draft: { where?: string | null; orderBy?: string | null },
  ): void {
    const rt = ensureRuntime(tabId);
    if (draft.where !== undefined) rt.whereDraft = draft.where;
    if (draft.orderBy !== undefined) rt.orderByDraft = draft.orderBy;
  }

  /** Shown page is stale: connection gone or read under another session. */
  function isStale(tabId: string): boolean {
    return useStaleDataStore().isTabStale(tabId, useTabsStore().findDataTab(tabId)?.connectionId);
  }

  return {
    runtime,
    isStale,
    settledWidthsFor,
    setSettledWidths,
    setFilterDraft,
    load,
    reload,
    reloadAfterMutation,
    runCount,
    stop,
    goFirst,
    goNext,
    goPrev,
    goLast,
    goToPage,
    setPageSize,
    setProjection,
    setFilter,
    setSort,
    setColumnOrder,
    setMaskPreview,
    toggleMaskPreview,
    setActionError,
    toggleSearchOpen,
    setSearchOpen,
  };
});

// pendingChanges.ts imports this module, so it registers an accessor (registry inversion as
// `registerTabReload`) letting `buildPlan` tell a partial composite-key projection from a complete
// one.
usePendingChangesStore(pinia).registerFullPrimaryKeyAccessor(
  (tabId) => useGridViewStore(pinia).runtime[tabId]?.meta?.primaryKey ?? null,
);

registerTabReload('data', (tabId) => useGridViewStore(pinia).reload(tabId));
registerTabCount('data', (tabId) => useGridViewStore(pinia).runCount(tabId));
registerDataQueryCommands({
  setFilter: (tabId, filter) => useGridViewStore(pinia).setFilter(tabId, filter),
  setSort: (tabId, sort) => useGridViewStore(pinia).setSort(tabId, sort),
  setProjection: (tabId, projection) => useGridViewStore(pinia).setProjection(tabId, projection),
});
