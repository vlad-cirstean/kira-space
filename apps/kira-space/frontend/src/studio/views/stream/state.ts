import { encodeKafkaStreamFilter, encodeSqsStreamFilter } from '@shared/domain/streamFilter';
import type { PageSize } from '@shared/domain/tabs';
import type { PageCursor } from '@shared/protocol/dataOps';
import { defineStore } from 'pinia';
import { pinia } from '../../../state/pinia';
import type { StreamTabRecord } from '../../../state/tabDomain';
import { useTabsStore } from '../../../state/tabs';
import { control } from '../../bridge/control';
import { data } from '../../bridge/data';
import { useConnectionsStore } from '../../state/connections';
import { useStaleDataStore } from '../../state/staleData';
import { registerTabReload } from '../../state/viewCommands';
import { runPagedLoad } from '../shared/page/load';
import { firstPageCursor } from '../shared/page/navigation';
import {
  applyPagePosition,
  clearCount,
  createRuntimeStore,
  defaultPagedRuntime,
  type PagedViewRuntime,
  runTabCount,
  stopOp,
} from '../shared/viewOp';
import { drop, setPage } from './page';
import { useStreamFilterHistoryStore } from './streamFilterHistory';

// SQS's 'batch' pagination is never re-read except on an explicit Poll press: every read is a real ReceiveMessage. Mirrors StreamView.vue's isBatch (no view-layer dependency here).
function isBatchPagination(connectionId: string): boolean {
  return useConnectionsStore().states[connectionId]?.caps?.pagination === 'batch';
}

// Mirrors keyvalue/state.ts's KeyValueViewRuntime minus pageIndex (offsetWindow is token-driven, batch has no position) plus `polled`:
// whether the tab loaded once, so SQS shows a "click Poll" placeholder until asked.
interface StreamViewRuntime extends PagedViewRuntime {
  rowCount: number;
  visibilityTimeoutSeconds: number | null;
  polled: boolean;
  /** Read-only SQS: the user confirmed the receive-count effect of polling; runtime-only. */
  receiveAcknowledged: boolean;
  /** The row last clicked, for the cell-editor preview and SQS's Delete message target; `null` once the page reloads out from under it. */
  selectedRow: number | null;
  /** Unapplied filter-row input; `null` shows the committed value. Survives a tab switch. */
  offsetDraft: string | null;
  timestampDraft: string | null;
  partitionsDraft: number[] | null;
}

function defaultRuntime(): StreamViewRuntime {
  return {
    ...defaultPagedRuntime(),
    rowCount: 0,
    visibilityTimeoutSeconds: null,
    polled: false,
    receiveAcknowledged: false,
    selectedRow: null,
    offsetDraft: null,
    timestampDraft: null,
    partitionsDraft: null,
  };
}

// load()'s filter encoding, shared so runCount sends the same filter. Kafka-only in effect; null for SQS, whose filter fields StreamView.vue never sets.
function currentStreamFilter(tab: StreamTabRecord): string | null {
  // Date.parse returns NaN for junk and `!== null` misses it: JSON turns NaN into `null`, so the engine reads "no timestamp filter" while the field looks applied.
  // StreamView.vue validates first; this keeps the payload honest.
  const parsedTimestampMs =
    tab.state.timestampFilter === null ? null : Date.parse(tab.state.timestampFilter);
  return encodeKafkaStreamFilter({
    offset: tab.state.offsetFilter,
    partitions: tab.state.partitions,
    timestampMs: Number.isNaN(parsedTimestampMs) ? null : parsedTimestampMs,
  });
}

// A read-only batch (SQS) poll carries its hide time in the filter; every other read keeps the
// Kafka-only encoding. Reads caps and the record's readOnly, never the connection kind.
function readFilter(tab: StreamTabRecord): string | null {
  const connectionId = tab.connectionId;
  if (
    connectionId &&
    isBatchPagination(connectionId) &&
    useConnectionsStore().connectionRecord(connectionId)?.readOnly
  ) {
    return encodeSqsStreamFilter({
      visibilityTimeoutSeconds: tab.state.sqsVisibilityTimeoutSeconds,
    });
  }
  return currentStreamFilter(tab);
}

export interface StreamFilterInput {
  offset: string | null;
  partitions: number[];
  timestamp: string | null;
}

export const useStreamViewStore = defineStore('streamView', () => {
  const { runtime, ensureRuntime, setActionError, toggleSearchOpen, setSearchOpen } =
    createRuntimeStore<StreamViewRuntime>(defaultRuntime);

  async function load(tabId: string, cursor?: PageCursor): Promise<void> {
    const tab = useTabsStore().findStreamTab(tabId);
    if (!tab?.connectionId) return;
    const rt = ensureRuntime(tabId);
    const effectiveCursor: PageCursor = cursor ?? firstPageCursor();
    rt.polled = true;

    const filter = readFilter(tab);
    const connectionId = tab.connectionId;

    await runPagedLoad({
      rt,
      runtime,
      id: tabId,
      read: (opId) =>
        data.read({
          opId,
          tabId,
          connectionId,
          path: tab.path,
          projection: null,
          filter,
          sort: null,
          pageSize: tab.state.pageSize,
          cursor: effectiveCursor,
        }),
      expectKind: 'stream',
      tabNoun: 'stream tab',
      apply: (page) => {
        setPage(tabId, page);
        useStaleDataStore().stamp(tabId, connectionId);
        applyPagePosition(rt, page);
        rt.visibilityTimeoutSeconds = page.visibilityTimeoutSeconds;
        rt.selectedRow = null; // a fresh page invalidates the selected row index
      },
    });
  }

  async function reload(tabId: string): Promise<void> {
    const tab = useTabsStore().findStreamTab(tabId);
    if (!tab?.connectionId) return;
    await data.invalidate(tab.connectionId, tab.path);
    // reload() is reached from paths other than the Poll button (a Send/Delete-message mutation's reload-self and sibling fan-out, a project-tree double-click on an open tab).
    // None is the user polling, so a batch (SQS) tab drops the invalidated page and returns to the "click Poll" placeholder.
    if (isBatchPagination(tab.connectionId)) {
      const rt = ensureRuntime(tabId);
      drop(tabId);
      rt.polled = false;
      rt.rowCount = 0;
      rt.hasMore = false;
      rt.nextToken = null;
      rt.selectedRow = null;
      return;
    }
    await load(tabId);
  }

  async function runCount(tabId: string): Promise<void> {
    const tab = useTabsStore().findStreamTab(tabId);
    if (!tab?.connectionId) return;
    const connectionId = tab.connectionId;
    const rt = ensureRuntime(tabId);
    // Send the same encoded filter as load(): a hard-coded `filter: null` made the Σ readout answer a different question than the rows beside it
    // (a watermark summed over every partition next to a page scoped to one).
    await runTabCount(rt, {
      tabId,
      connectionId,
      path: tab.path,
      filter: currentStreamFilter(tab),
    });
  }

  function stop(tabId: string): void {
    stopOp(runtime[tabId]);
  }

  // SQS has no addressable position (read.go: "every poll is an independent, non-resumable snapshot"), so every poll's data:read carries the same connectionId/path/pageSize/cursor, the same enginecache.PageCacheKey.
  // Without invalidating first, a second Poll would be served the first poll's cached page and never reach ReceiveMessage. Same fix and scope as reload()'s invalidate.
  function acknowledgeReceive(tabId: string): void {
    ensureRuntime(tabId).receiveAcknowledged = true;
  }

  // A new hide time changes what the confirm names, so the next Poll asks again.
  function setPollVisibilityTimeout(tabId: string, seconds: number): void {
    useTabsStore().patchStreamTabState(tabId, { sqsVisibilityTimeoutSeconds: seconds });
    ensureRuntime(tabId).receiveAcknowledged = false;
  }

  // The first confirm runs before any page exists, so read the redrive limit off the queue's attributes (the Definition call the definition tab makes). 'none': no RedrivePolicy; null: unreadable.
  async function fetchRedriveLimit(tabId: string): Promise<number | 'none' | null> {
    const tab = useTabsStore().findStreamTab(tabId);
    if (!tab?.connectionId) return null;
    try {
      const { definition } = await control.treeDefinition(tab.connectionId, tab.path, false, tabId);
      const row = definition.sections
        .flatMap((section) => section.rows)
        .find((r) => r.name === 'RedrivePolicy');
      if (!row) return 'none';
      const limit = Number(JSON.parse(row.value).maxReceiveCount);
      return Number.isInteger(limit) ? limit : null;
    } catch {
      return null;
    }
  }

  async function poll(tabId: string): Promise<void> {
    const tab = useTabsStore().findStreamTab(tabId);
    if (!tab?.connectionId) return;
    await data.invalidate(tab.connectionId, tab.path);
    await load(tabId);
  }

  // Kafka's offsetWindow strategy is always token-driven: a browse tab has no addressable position to go back to (forward-only browsing).
  async function goNext(tabId: string): Promise<void> {
    const rt = runtime[tabId];
    if (!rt?.nextToken) return;
    await load(tabId, { mode: 'after', token: rt.nextToken });
  }

  // Mirrors setPageSize in grid/state.ts and keyvalue/state.ts: reset the continuation token held for the old size, persist the new size, start over.
  // SQS `batch` has no token and is never auto-loaded: the size applies on the next Poll.
  async function setPageSize(tabId: string, pageSize: PageSize): Promise<void> {
    const tabsStore = useTabsStore();
    const tab = tabsStore.findStreamTab(tabId);
    if (!tab) return;
    const rt = ensureRuntime(tabId);
    rt.nextToken = null;
    tabsStore.patchStreamTabState(tabId, { pageSize });
    const caps = tab.connectionId ? useConnectionsStore().states[tab.connectionId]?.caps : null;
    if (caps?.pagination === 'batch') return;
    if (!rt.polled) return; // mirrors onMounted's own guard — never auto-load before the first view
    await load(tabId, firstPageCursor());
  }

  // Kafka-only (StreamView.vue renders the filter row only when connection.kind === 'kafka'). Mirrors grid/state.ts setFilter: reset the continuation token, persist,
  // record in the filter history, restart; an old token under a new filter would silently ignore it.
  async function applyStreamFilter(tabId: string, filter: StreamFilterInput): Promise<void> {
    const tabsStore = useTabsStore();
    const tab = tabsStore.findStreamTab(tabId);
    if (!tab?.connectionId) return;
    const rt = ensureRuntime(tabId);
    rt.nextToken = null;
    // runCount sends this same filter, so a count under the previous filter answers a different question: cleared, not staled (as grid/state.ts setFilter), so the toolbar shows "no total" not a wrong one.
    // The count error clears too, or an earlier failure would show in the Σ tooltip.
    clearCount(rt);
    tabsStore.patchStreamTabState(tabId, {
      offsetFilter: filter.offset,
      partitions: filter.partitions,
      timestampFilter: filter.timestamp,
    });
    useStreamFilterHistoryStore().recordStreamFilterUse(tab.connectionId, tab.path, filter);
    await load(tabId, firstPageCursor());
  }

  // The row last clicked, paired with cellSelection.ts's publishSelectedCell(). Kept here, not in component state, so SQS's Delete message toolbar action
  // (beside the row list, not a per-row control) can read the same target.
  function selectRow(tabId: string, row: number | null): void {
    ensureRuntime(tabId).selectedRow = row;
  }

  /** Shown page is stale: connection gone, or read under another connection session. */
  function isStale(tabId: string): boolean {
    return useStaleDataStore().isTabStale(tabId, useTabsStore().findStreamTab(tabId)?.connectionId);
  }

  function setFilterDraft(
    tabId: string,
    draft: {
      offset?: string | null;
      timestamp?: string | null;
      partitions?: number[] | null;
    },
  ): void {
    const rt = ensureRuntime(tabId);
    if (draft.offset !== undefined) rt.offsetDraft = draft.offset;
    if (draft.timestamp !== undefined) rt.timestampDraft = draft.timestamp;
    if (draft.partitions !== undefined) rt.partitionsDraft = draft.partitions;
  }

  return {
    runtime,
    isStale,
    setFilterDraft,
    load,
    reload,
    runCount,
    stop,
    poll,
    fetchRedriveLimit,
    acknowledgeReceive,
    setPollVisibilityTimeout,
    goNext,
    setPageSize,
    applyStreamFilter,
    selectRow,
    setActionError,
    toggleSearchOpen,
    setSearchOpen,
  };
});

// project/ reaches reload through state/viewCommands.ts's registry, not this module.
registerTabReload('stream', (tabId) => useStreamViewStore(pinia).reload(tabId));
