import type { PageSize } from '@shared/domain/tabs';
import type { PageCursor } from '@shared/protocol/dataOps';
import { defineStore } from 'pinia';
import { pinia } from '../../../../state/pinia';
import { data } from '../../../bridge/data';
import { useStaleDataStore } from '../../../state/staleData';
import { registerTabReload } from '../../../state/viewCommands';
import { runPagedLoad } from '../page/load';
import { createPageNavigation, firstPageCursor, pageOffsetCursor } from '../page/navigation';
import {
  applyPagePosition,
  createRuntimeStore,
  defaultPagedRuntime,
  type PagedViewRuntime,
  runTabCount,
  stopOp,
} from '../viewOp';
import { keyValueHost } from './host';
import { getPage, setPage } from './page';

// Mirrors views/documents/state.ts's DataViewRuntime, minus expand memory (redis rows are flat). Keyed by `viewKey`:
// a KeyValue tab id, or `${tab.id}::preview` for the browse split's preview pane.
interface KeyValueViewRuntime extends PagedViewRuntime {
  rowCount: number;
  prevToken: string | null;
  /** Path the held page was read for; a remount skips the read while it still matches. */
  loadedPath: string | null;
}

function defaultRuntime(): KeyValueViewRuntime {
  return {
    ...defaultPagedRuntime(),
    rowCount: 0,
    prevToken: null,
    loadedPath: null,
  };
}

export const useKeyValueViewStore = defineStore('keyValueView', () => {
  const { runtime, ensureRuntime, setActionError, toggleSearchOpen, setSearchOpen } =
    createRuntimeStore<KeyValueViewRuntime>(defaultRuntime, {
      // Also drops the browse split's own `${tabId}::preview` entry — that viewKey is not a
      // real tab id, so it never closes on its own; it dies only when the browse tab that owns it
      // does.
      onClose: (tabId) => {
        delete runtime[`${tabId}::preview`];
      },
    });

  // `revertPageIndexOnFailure`: the pageIndex before the caller optimistically advanced it. A failed or cancelled
  // load never calls setPage, so without it the pager shows the new number over the old rows.
  async function load(
    viewKey: string,
    cursor?: PageCursor,
    revertPageIndexOnFailure?: number,
  ): Promise<void> {
    const host = keyValueHost(viewKey);
    if (!host?.connectionId) return;
    const rt = ensureRuntime(viewKey);
    let effectiveCursor: PageCursor;
    if (cursor) {
      effectiveCursor = cursor;
    } else {
      // A hash/set/zset/stream page is cursor-paged and an `offset` cursor silently restarts the scan. A no-cursor
      // load on a later page must ask for page one and reset the pager. List keys (LRANGE offset) are unaffected.
      const currentPage = getPage(viewKey);
      if (currentPage && currentPage.position.strategy !== 'offset') {
        effectiveCursor = firstPageCursor();
        host.patch({ pageIndex: 0 });
      } else {
        effectiveCursor = pageOffsetCursor(host.pageIndex, host.pageSize);
      }
    }
    // Cancel the in-flight load for this viewKey, not just supersede it: a stale response is dropped but the backend
    // read (Redis/S3) keeps running, so clicking through N keys leaves N-1 wasted reads.
    if (rt.opId) stopOp(rt);

    await runPagedLoad({
      rt,
      runtime,
      id: viewKey,
      read: (opId) =>
        data.read({
          opId,
          tabId: viewKey,
          connectionId: host.connectionId as string,
          path: host.path,
          projection: null,
          filter: null,
          sort: null,
          pageSize: host.pageSize,
          cursor: effectiveCursor,
        }),
      expectKind: 'keyvalue',
      tabNoun: 'key/value tab',
      apply: (page) => {
        setPage(viewKey, page);
        rt.loadedPath = host.path;
        useStaleDataStore().stamp(viewKey, host.connectionId as string);
        applyPagePosition(rt, page);
      },
      onFailure: (superseded) => {
        if (!superseded && revertPageIndexOnFailure !== undefined) {
          host.patch({ pageIndex: revertPageIndexOnFailure });
        }
      },
    });
  }

  async function reload(viewKey: string): Promise<void> {
    const host = keyValueHost(viewKey);
    if (!host?.connectionId) return;
    await data.invalidate(host.connectionId, host.path);
    await load(viewKey);
  }

  async function runCount(viewKey: string): Promise<void> {
    const host = keyValueHost(viewKey);
    if (!host?.connectionId) return;
    const connectionId = host.connectionId;
    const rt = ensureRuntime(viewKey);
    await runTabCount(rt, { tabId: viewKey, connectionId, path: host.path, filter: null });
  }

  // Cursor strategy preferred; falls back to `pageIndex` offset paging (list keys have no token). Only
  // stop/goNext/goPrev: a key's rows have no addressable position to jump to.
  const { stop, goNext, goPrev, restart } = createPageNavigation({
    tab: (viewKey) => keyValueHost(viewKey) ?? undefined,
    patch: (viewKey, p) => keyValueHost(viewKey)?.patch(p),
    runtime: (viewKey) => runtime[viewKey],
    ensureRuntime,
    load,
  });

  // Resets to the first page and clears whatever cursor tokens were held for the old page size (a
  // SCAN cursor from a 100-sized page is not valid against a 1000-sized one).
  const setPageSize = (viewKey: string, pageSize: PageSize): Promise<void> =>
    restart(viewKey, { pageSize });

  /** Shown page is stale: connection gone, or read under another connection session. A preview
   *  pane is also stale when its owning browse tab is. */
  function isStale(viewKey: string): boolean {
    const host = keyValueHost(viewKey);
    if (!host?.connectionId) return false;
    const staleStore = useStaleDataStore();
    if (staleStore.isStale(viewKey, host.gateTabId, host.connectionId)) return true;
    return (
      host.gateTabId !== viewKey &&
      staleStore.isStale(host.gateTabId, host.gateTabId, host.connectionId)
    );
  }

  /** The held page already shows `path` and is not stale, so a remount needs no read. */
  function hasPageFor(viewKey: string, path: string): boolean {
    return (
      runtime[viewKey]?.loadedPath === path && getPage(viewKey) !== undefined && !isStale(viewKey)
    );
  }

  return {
    runtime,
    isStale,
    hasPageFor,
    load,
    reload,
    runCount,
    stop,
    goNext,
    goPrev,
    setPageSize,
    // Written by KeyValueView.vue's catch around onDeleteKey: delete has no popover to hold a local error ref.
    setActionError,
    toggleSearchOpen,
    setSearchOpen,
  };
});

// Registered eagerly at module scope with the explicit pinia singleton: this module loads via the static import chain
// before app.use(pinia) runs, and an unregistered kind throws in state/viewCommands.ts.
registerTabReload('keyvalue', (tabId) => useKeyValueViewStore(pinia).reload(tabId));
