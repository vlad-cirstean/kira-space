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

// `Selection` lives in views/shared/slick/selection.ts (console needs it too) and is re-exported here.
export type { Selection };

interface DataViewRuntime extends PagedViewRuntime {
  meta: ObjectMeta | null; // from kira:tree:describe (L1) — the projection menu
  lastStrategy: 'keyset' | 'offset';
  prevToken: string | null;
  selection: Selection | null;
  /** Per-tab masking preview toggle, session-only, never persisted (a masked view must not outlive the session). A
   *  convenience, not a security boundary: the MCP path is. */
  maskPreview: boolean;
  /** Widths measured for the column set `key` names; reused across reloads while that set is
   *  unchanged. Session-only, dropped with the tab's runtime. */
  settledWidths: { key: string; widths: Record<string, number> } | null;
  /** Unapplied filter-row text; `null` shows the committed value. Survives a tab switch. */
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

  /** The pending-changes guard lives here, not at one caller: `markColumnMaskKind` could otherwise turn preview on
   *  with a staged edit or insert, a state nothing downstream handles. Returns whether preview turned on (or off);
   *  `on && hasPending` is the one refusal, so callers can give feedback. */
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
      // The projection menu is a nicety fed by this — a failure here must not block reading rows.
    }
  }

  // `revertPageIndexOnFailure` is the pageIndex shown before the caller optimistically advanced it: a failed or
  // cancelled load never calls `setPage`, so without it the pager shows the new number over the old rows.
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

    // A 'data' tab only exists against a tabular adapter (Mongo opens a 'document' tab), so `expectKind` narrows. A
    // failure leaves the previous page as it was: a stop button must not blank the grid.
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
        // 'cursor'/'offsetWindow'/'batch' are keyvalue/stream-page concepts — a tabular
        // page's own keyset/offset readers never produce them.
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
        // A newer load already owns pageIndex; reverting would stomp on state this failure has nothing to do with.
        if (!superseded && revertPageIndexOnFailure !== undefined) {
          useTabsStore().patchDataTabState(tabId, { pageIndex: revertPageIndexOnFailure });
        }
        // A load with no page cannot satisfy a pending focus request; leaving it pending lets a later unrelated load
        // consume it.
        clearCellFocus(tabId);
      },
    });
  }

  // The explicit ↻ Refresh affordance — hard-drops both pages and the count (default `scope: 'all'`).
  async function reload(tabId: string): Promise<void> {
    const tab = useTabsStore().findDataTab(tabId);
    if (!tab?.connectionId) return;
    await data.invalidate(tab.connectionId, tab.path);
    await load(tabId, pageOffsetCursor(tab.state.pageIndex, tab.state.pageSize));
  }

  // Post-commit reload: `handleMutate` already dropped pages and marked the count stale server-side; `scope: 'pages'`
  // reloads without erasing that. `strict` makes a read with no page throw: otherwise `load` keeps the old page,
  // which the lost-ack reconcile must never mistake for the table.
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
    // A commit deleting every row on the page left an empty grid still labelled page N (goLast and the count chip
    // read the pre-delete total): step back one page, as a manual Previous.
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
    // The toolbar's `rt.count` mirror must pick up the server-side stale mark. `rt.count?.stale` is still false, so
    // `runCount` reads the stale L3 entry (cache hit, not op-logged) instead of recounting. Skipped without a prior
    // count.
    if (runtime[tabId]?.count) await runCount(tabId);
    // P43 F10/D14: a second tab open on this same table kept rendering rows this commit just
    // changed — this tab is already correcting itself above, so it is the one excepted here.
    reloadTabsForTarget(tab.connectionId, tab.path, tabId);
  }

  async function runCount(tabId: string): Promise<void> {
    const tab = useTabsStore().findDataTab(tabId);
    if (!tab?.connectionId) return;
    const connectionId = tab.connectionId;
    const rt = ensureRuntime(tabId);
    await runTabCount(rt, { tabId, connectionId, path: tab.path, filter: tab.state.filter });
  }

  // Every state-changing control (`restart`) resets paging to page 0 (page 40 at 100 rows is not page 40 at 10 000;
  // tokens go stale); goLast needs a count (toolbar disables it until Σ).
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
    // A count under the previous WHERE answers another question: `stale` would leave a wrong `of M` and let next-page
    // pass the end. Projection/sort setters do not clear it (matching rows unchanged).
    clearCount(ensureRuntime(tabId));
    return restart(tabId, { filter });
  }

  const setSort = (tabId: string, sort: SortSpec | null): Promise<void> => restart(tabId, { sort });

  // Display-only (which `page.columns` index each display column reads): reordering never changes the query, so no
  // token reset or reload.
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

  /** Shown page is stale: connection gone, or read under another connection session. */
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

// pendingChanges.ts imports this module, so it registers an accessor instead of importing `runtime` (registry
// inversion as `registerTabReload`), letting `buildPlan` tell a partial composite-key projection from a complete one.
usePendingChangesStore(pinia).registerFullPrimaryKeyAccessor(
  (tabId) => useGridViewStore(pinia).runtime[tabId]?.meta?.primaryKey ?? null,
);

// project/ no longer imports this module directly — it reaches reload/runCount/
// setFilter/setProjection/setSort through state/viewCommands.ts's registry instead.
registerTabReload('data', (tabId) => useGridViewStore(pinia).reload(tabId));
registerTabCount('data', (tabId) => useGridViewStore(pinia).runCount(tabId));
registerDataQueryCommands({
  setFilter: (tabId, filter) => useGridViewStore(pinia).setFilter(tabId, filter),
  setSort: (tabId, sort) => useGridViewStore(pinia).setSort(tabId, sort),
  setProjection: (tabId, projection) => useGridViewStore(pinia).setProjection(tabId, projection),
});
