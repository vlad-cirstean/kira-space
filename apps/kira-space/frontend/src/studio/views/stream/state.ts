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

// SQS 'batch' pagination is re-read only on an explicit Poll: every read is a real ReceiveMessage.
// Mirrors StreamView.vue's isBatch.
function isBatchPagination(connectionId: string): boolean {
  return useConnectionsStore().states[connectionId]?.caps?.pagination === 'batch';
}

// Mirrors KeyValueViewRuntime minus pageIndex (token-driven) plus `polled`: SQS shows "click Poll"
// until asked.
interface StreamViewRuntime extends PagedViewRuntime {
  rowCount: number;
  visibilityTimeoutSeconds: number | null;
  polled: boolean;
  /** Read-only SQS: the user confirmed polling's receive-count effect; runtime-only. */
  receiveAcknowledged: boolean;
  /**
   * The row last clicked, for the cell-editor preview and SQS's Delete target; `null` once the page
   * reloads.
   */
  selectedRow: number | null;
  /** Sends and deletes still out; Delete is held while any is. */
  writes: number;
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
    writes: 0,
    offsetDraft: null,
    timestampDraft: null,
    partitionsDraft: null,
  };
}

// load()'s filter encoding, shared so runCount sends the same filter. Kafka-only in effect; null
// for SQS.
function currentStreamFilter(tab: StreamTabRecord): string | null {
  // Date.parse gives NaN for junk, which JSON turns into `null`: the engine would read "no filter"
  // while the field looks applied.
  const parsedTimestampMs =
    tab.state.timestampFilter === null ? null : Date.parse(tab.state.timestampFilter);
  return encodeKafkaStreamFilter({
    offset: tab.state.offsetFilter,
    partitions: tab.state.partitions,
    timestampMs: Number.isNaN(parsedTimestampMs) ? null : parsedTimestampMs,
  });
}

// A read-only batch (SQS) poll carries its hide time in the filter; other reads keep the Kafka-only
// encoding.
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
        rt.selectedRow = null; // fresh page invalidates the selected row
      },
    });
  }

  async function reload(tabId: string): Promise<void> {
    const tab = useTabsStore().findStreamTab(tabId);
    if (!tab?.connectionId) return;
    await data.invalidate(tab.connectionId, tab.path);
    // reload() is not the user polling (mutation reloads, tree double-click), so a batch (SQS) tab
    // drops the invalidated page and shows "click Poll".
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
    // Send load()'s encoded filter: `filter: null` made the Σ readout answer a different question
    // than the rows beside it.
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

  // SQS polls share one enginecache.PageCacheKey: invalidate first, or a second Poll gets the
  // first's cached page.
  function acknowledgeReceive(tabId: string): void {
    ensureRuntime(tabId).receiveAcknowledged = true;
  }

  // A new hide time changes what the confirm names, so the next Poll asks again.
  function setPollVisibilityTimeout(tabId: string, seconds: number): void {
    useTabsStore().patchStreamTabState(tabId, { sqsVisibilityTimeoutSeconds: seconds });
    ensureRuntime(tabId).receiveAcknowledged = false;
  }

  // The first confirm precedes any page: read the redrive limit from the queue's attributes.
  // 'none': no RedrivePolicy; null: unreadable.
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

  // Kafka's offsetWindow is token-driven: forward-only, no position to go back to.
  async function goNext(tabId: string): Promise<void> {
    const rt = runtime[tabId];
    if (!rt?.nextToken) return;
    await load(tabId, { mode: 'after', token: rt.nextToken });
  }

  // Mirrors setPageSize in grid/state.ts: reset the continuation token, persist the size, start
  // over. SQS `batch` is never auto-loaded: applies on next Poll.
  async function setPageSize(tabId: string, pageSize: PageSize): Promise<void> {
    const tabsStore = useTabsStore();
    const tab = tabsStore.findStreamTab(tabId);
    if (!tab) return;
    const rt = ensureRuntime(tabId);
    rt.nextToken = null;
    tabsStore.patchStreamTabState(tabId, { pageSize });
    const caps = tab.connectionId ? useConnectionsStore().states[tab.connectionId]?.caps : null;
    if (caps?.pagination === 'batch') return;
    if (!rt.polled) return; // mirrors onMounted's guard: no auto-load before first view
    await load(tabId, firstPageCursor());
  }

  // Kafka-only (StreamView.vue hides the filter row otherwise). Mirrors grid/state.ts setFilter:
  // reset token, persist, record history, restart; an old token would ignore the new filter.
  async function applyStreamFilter(tabId: string, filter: StreamFilterInput): Promise<void> {
    const tabsStore = useTabsStore();
    const tab = tabsStore.findStreamTab(tabId);
    if (!tab?.connectionId) return;
    const rt = ensureRuntime(tabId);
    rt.nextToken = null;
    // runCount sends this filter, so the old count is cleared, not staled: the toolbar shows "no
    // total". The count error clears too.
    clearCount(rt);
    tabsStore.patchStreamTabState(tabId, {
      offsetFilter: filter.offset,
      partitions: filter.partitions,
      timestampFilter: filter.timestamp,
    });
    useStreamFilterHistoryStore().recordStreamFilterUse(tab.connectionId, tab.path, filter);
    await load(tabId, firstPageCursor());
  }

  // The row last clicked, paired with publishSelectedCell(). Kept here so SQS's Delete message
  // toolbar action can read the target.
  function selectRow(tabId: string, row: number | null): void {
    ensureRuntime(tabId).selectedRow = row;
  }

  /** Shown page is stale: connection gone, or read under another session. */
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

  async function trackWrite(tabId: string, write: () => Promise<unknown>): Promise<void> {
    const rt = ensureRuntime(tabId);
    rt.writes += 1;
    try {
      await write();
    } finally {
      rt.writes -= 1;
    }
  }

  return {
    runtime,
    trackWrite,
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
