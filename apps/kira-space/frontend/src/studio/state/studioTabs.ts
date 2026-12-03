import type { OpenTabResult, TabsStoreActions } from '@workbench/state/createTabsStore';
import { defineStore } from 'pinia';
import { reactive, toRefs } from 'vue';
import { pinia } from '../../state/pinia';
import { useSettingsStore } from '../../state/settings';
import type { TabKind, TabRecord } from '../../state/tabDomain';
import {
  asBrowseTab,
  asConsoleTab,
  asDataTab,
  asDocumentTab,
  asKeyValueTab,
  asStreamTab,
  type BrowseTabRecord,
  type BrowseTabState,
  type ConsoleTabRecord,
  type ConsoleTabState,
  type DataTabRecord,
  type DataTabState,
  type DefinitionTabState,
  type DocumentTabRecord,
  type DocumentTabState,
  defaultBrowseTabState,
  defaultConsoleTabState,
  defaultDataTabState,
  defaultDefinitionTabState,
  defaultDocumentTabState,
  defaultKeyValueTabState,
  defaultStreamTabState,
  type KeyValueTabRecord,
  type KeyValueTabState,
  type StreamTabRecord,
  type StreamTabState,
} from '../../state/tabDomain';
import { control } from '../bridge/control';
import { forgetConnectionTransactions } from '../views/console/transaction';
import { usePendingChangesStore } from '../views/grid/pendingChanges';
import { useCellSelectionStore } from './cellSelection';
import { useConnectionsStore } from './connections';
import { useConsoleDefaultsStore } from './consoleDefaults';
import { useTabIncognitoStore } from './tabIncognito';

// The shared skeleton is in packages/workbench/src/state/createTabsStore.ts; this file adds
// per-kind typed sugar and Studio-only features (incognito filtering, the `hydrated` reconnect
// gate, connection listeners).

export interface RecentTableEntry {
  connectionId: string;
  path: string;
  kind: 'data' | 'document' | 'keyvalue' | 'stream';
  openedAt: number;
}

const RECENT_TABLES_LIMIT = 20;

// Kinds whose fetched page survives a connection drop (read-only behind StaleDataStrip).
const KEEPS_DATA_ON_DROP = new Set<TabKind>(['data', 'document', 'keyvalue', 'stream', 'console']);

// Its own store: "Recent tables" has one external reader (StudioStart.vue) and one writer
// (`openTab`).
export const useRecentTablesStore = defineStore('recentTables', () => {
  // In-memory only, like the hydrated-gate set below: resets on relaunch instead of adding a
  // storage table for tab-open history.
  const state = reactive({ entries: [] as RecentTableEntry[] });

  function recordRecent(connectionId: string, path: string, kind: RecentTableEntry['kind']): void {
    const withoutThis = state.entries.filter(
      (e) => !(e.connectionId === connectionId && e.path === path && e.kind === kind),
    );
    withoutThis.unshift({ connectionId, path, kind, openedAt: Date.now() });
    state.entries = withoutThis.slice(0, RECENT_TABLES_LIMIT);
  }

  // A deleted connection's entry would reopen a tab whose row can never be saved (FK).
  function pruneRecent(liveConnectionIds: ReadonlySet<string>): void {
    state.entries = state.entries.filter((e) => liveConnectionIds.has(e.connectionId));
  }

  return { ...toRefs(state), recordRecent, pruneRecent };
});

// "Not yet loaded, shows Reconnect & load": in memory only. A restored session starts every tab in
// this state; reopening against a live connection clears it. Module-local, not in `tabsState`.
const hydratedIds = reactive(new Set<string>());

function markHydrated(id: string): void {
  hydratedIds.add(id);
}

// E_ENGINE_DOWN/E_CONNECT on a read means the adapter is gone: flip the tab back to the Reconnect &
// load affordance rather than a red error.
function unmarkHydrated(id: string): void {
  hydratedIds.delete(id);
}

function isHydrated(id: string): boolean {
  return hydratedIds.has(id);
}

// What the merged tab store composes in for the database and API kinds: persistence rule, lifecycle
// hooks, typed openers/patchers/finders.
export const studioTabsHooks = {
  persistable: (t: TabRecord) =>
    !useTabIncognitoStore().isIncognito(t.id) && t.kind !== 'terminal' && t.kind !== 'script-run',
  onOpened(record: TabRecord, reused: boolean) {
    if (!reused) {
      markHydrated(record.id);
      return;
    }
    // Reopening against a live connection reads as "load this", like a new tab; otherwise a tab
    // left unhydrated by a disconnect stays behind the gate though the connection is up.
    if (
      record.connectionId &&
      useConnectionsStore().states[record.connectionId]?.status === 'connected'
    ) {
      markHydrated(record.id);
    }
  },
  onClosed(tabId: string) {
    unmarkHydrated(tabId);
    useCellSelectionStore().clearSelectedCellFor(tabId);
    useCellSelectionStore().clearSelectedCellFor(`${tabId}::preview`);
    usePendingChangesStore().clearPending(tabId);
  },
  // A tab moved in from another window stays unpersisted here.
  onReceived(record: TabRecord, meta: { incognito: boolean }) {
    if (meta.incognito) useTabIncognitoStore().setIncognito(record.id, true);
  },
  // Duplicating an incognito tab must not silently start persisting it: the copy carries the flag.
  onDuplicated(source: TabRecord, duplicate: TabRecord) {
    if (useTabIncognitoStore().isIncognito(source.id)) {
      useTabIncognitoStore().setIncognito(duplicate.id, true);
    }
  },
};

export function studioTabsExtension(actions: TabsStoreActions<string, TabRecord>) {
  const recentTablesStore = useRecentTablesStore(pinia);
  const tabIncognitoStore = useTabIncognitoStore(pinia);

  // `tabs.connection_id` is ON DELETE CASCADE, so a deleted connection's rows are gone server-side
  // and a held tab can never be re-inserted (every save would throw FOREIGN KEY). Closing skips the
  // discard prompt (a declined one would keep the orphan).
  control.onConnectionsChanged((records) => {
    const liveIds = new Set(records.map((r) => r.id));
    const staleTabs = actions.tabs.value.filter(
      (t) => t.connectionId && !liveIds.has(t.connectionId),
    );
    // The connection is gone with its session: closing its console tabs has nothing to roll back.
    for (const t of staleTabs) if (t.connectionId) forgetConnectionTransactions(t.connectionId);
    actions.dropTabs(staleTabs.map((t) => t.id));
    recentTablesStore.pruneRecent(liveIds);
  });

  // An explicit Disconnect (or a lost connection surfacing as 'error') regates every open tab of
  // the connection behind Reconnect. Page bytes are freed except KEEPS_DATA_ON_DROP kinds; the
  // runtime record stays.
  control.onConnectionState((state) => {
    if (state.status !== 'disconnected' && state.status !== 'error') return;
    forgetConnectionTransactions(state.connectionId);
    for (const t of actions.tabs.value) {
      if (t.connectionId !== state.connectionId) continue;
      unmarkHydrated(t.id);
      if (!KEEPS_DATA_ON_DROP.has(t.kind)) actions.dropPageStoresForTab(t.id);
    }
  });

  // Turning incognito on flushes the tab's row immediately; tabIncognito.ts cannot call saveNow
  // (cycle), so it publishes here. Both directions save: an on-only guard would leave a tab
  // switched back to normal unpersisted.
  tabIncognitoStore.registerIncognitoSetListener((_tabId, _on) => {
    actions.saveNow();
  });

  // The six openers share one sequence: find-and-activate (opt-in `reuse`), else
  // create-push-activate, then opt-in `recordRecent`. The factory does not know `recentKind`, so
  // each wrapper records only a fresh tab.

  // Open-or-reuse, then `recordRecent` on a freshly created tab only; callers differ in tab kind
  // and default-state factory.
  function openTrackedTab<S>(
    kind: RecentTableEntry['kind'],
    connectionId: string,
    path: string,
    defaultState: () => S,
    opts: { newTab?: boolean } | undefined,
  ): OpenTabResult | null {
    // A tab for a deleted connection violates the tabs FK and fails every later save.
    if (!useConnectionsStore(pinia).connectionRecord(connectionId)) return null;
    const result = actions.openTab(kind, connectionId, path, defaultState, {
      reuse: !opts?.newTab,
    });
    if (!result.reused) recentTablesStore.recordRecent(connectionId, path, kind);
    return result;
  }

  // Without `newTab`, activates an existing tab for the same (connectionId, path); "Open data in
  // new tab" always creates, so one table can be open N times with independent state: identity is
  // `id`, never `path`.
  function openDataTab(
    connectionId: string,
    path: string,
    opts?: { newTab?: boolean },
  ): OpenTabResult | null {
    return openTrackedTab(
      'data',
      connectionId,
      path,
      () => defaultDataTabState(useSettingsStore().data.defaultPageSize),
      opts,
    );
  }

  // Reuses an existing 'definition' tab for the same (connectionId, path), like `openDataTab` minus
  // `newTab`: the definition view has no "open in new tab".
  function openDefinitionTab(connectionId: string, path: string): string {
    return actions.openTab('definition', connectionId, path, () => defaultDefinitionTabState(), {
      reuse: true,
    }).id;
  }

  // A console is a scratch surface, so it always opens fresh. At a bare connection root a Postgres
  // console cannot switch to a non-primary database at session level, so a remembered "Set as
  // default" path is substituted here, needing no adapter change.
  function openConsoleTab(connectionId: string, path: string): string {
    const effectivePath =
      path === '' ? (useConsoleDefaultsStore().consoleDefaultFor(connectionId) ?? path) : path;
    return actions.openTab('console', connectionId, effectivePath, () => defaultConsoleTabState(), {
      reuse: false,
    }).id;
  }

  // Reuses a 'document' tab for the same (connectionId, path); `newTab` opens a fresh one.
  function openDocumentTab(
    connectionId: string,
    path: string,
    opts?: { newTab?: boolean },
  ): OpenTabResult | null {
    return openTrackedTab(
      'document',
      connectionId,
      path,
      () => defaultDocumentTabState(useSettingsStore().data.defaultPageSize),
      opts,
    );
  }

  // Reuses a 'keyvalue' tab for the same (connectionId, path); `newTab` opens a fresh one.
  function openKeyValueTab(
    connectionId: string,
    path: string,
    opts?: { newTab?: boolean },
  ): OpenTabResult | null {
    return openTrackedTab(
      'keyvalue',
      connectionId,
      path,
      () => defaultKeyValueTabState(useSettingsStore().data.defaultPageSize),
      opts,
    );
  }

  // Reuses a 'stream' tab for the same (connectionId, path); `newTab` opens a fresh one.
  function openStreamTab(
    connectionId: string,
    path: string,
    opts?: { newTab?: boolean },
  ): OpenTabResult | null {
    return openTrackedTab(
      'stream',
      connectionId,
      path,
      () => defaultStreamTabState(useSettingsStore().data.defaultPageSize),
      opts,
    );
  }

  // Opens a 'browse' tab over a redis database / s3 bucket's key or object space; identity is the
  // container (`path`), reused like openDataTab; `newTab` opens a fresh one with its own levelPath.
  function openBrowseTab(
    connectionId: string,
    path: string,
    opts?: { newTab?: boolean },
  ): OpenTabResult {
    return actions.openTab('browse', connectionId, path, () => defaultBrowseTabState(), {
      reuse: !opts?.newTab,
    });
  }

  function patchDataTabState(id: string, patch: Partial<DataTabState>): void {
    actions.patchTabState(id, 'data', patch, { skipUnchanged: true });
  }

  function patchConsoleTabState(id: string, patch: Partial<ConsoleTabState>): void {
    actions.patchTabState(id, 'console', patch, { skipUnchanged: true });
  }

  function patchDefinitionTabState(id: string, patch: Partial<DefinitionTabState>): void {
    actions.patchTabState(id, 'definition', patch, { skipUnchanged: true });
  }

  function patchDocumentTabState(id: string, patch: Partial<DocumentTabState>): void {
    actions.patchTabState(id, 'document', patch, { skipUnchanged: false });
  }

  function patchKeyValueTabState(id: string, patch: Partial<KeyValueTabState>): void {
    actions.patchTabState(id, 'keyvalue', patch, { skipUnchanged: false });
  }

  function patchStreamTabState(id: string, patch: Partial<StreamTabState>): void {
    actions.patchTabState(id, 'stream', patch, { skipUnchanged: false });
  }

  // Mirrors skipUnchanged of data/console/definition: moving to the level a tab already shows must
  // not schedule a save.
  function patchBrowseTabState(id: string, patch: Partial<BrowseTabState>): void {
    actions.patchTabState(id, 'browse', patch, { skipUnchanged: true });
  }

  function findDataTab(id: string): DataTabRecord | null {
    return asDataTab(actions.tabs.value.find((t) => t.id === id));
  }

  function findConsoleTab(id: string): ConsoleTabRecord | null {
    return asConsoleTab(actions.tabs.value.find((t) => t.id === id));
  }

  function findDocumentTab(id: string): DocumentTabRecord | null {
    return asDocumentTab(actions.tabs.value.find((t) => t.id === id));
  }

  function findKeyValueTab(id: string): KeyValueTabRecord | null {
    return asKeyValueTab(actions.tabs.value.find((t) => t.id === id));
  }

  function findStreamTab(id: string): StreamTabRecord | null {
    return asStreamTab(actions.tabs.value.find((t) => t.id === id));
  }

  function findBrowseTab(id: string): BrowseTabRecord | null {
    return asBrowseTab(actions.tabs.value.find((t) => t.id === id));
  }

  return {
    markHydrated,
    unmarkHydrated,
    isHydrated,
    openDataTab,
    openDefinitionTab,
    openConsoleTab,
    openDocumentTab,
    openKeyValueTab,
    openStreamTab,
    openBrowseTab,
    patchDataTabState,
    patchConsoleTabState,
    patchDefinitionTabState,
    patchDocumentTabState,
    patchKeyValueTabState,
    patchStreamTabState,
    patchBrowseTabState,
    findDataTab,
    findConsoleTab,
    findDocumentTab,
    findKeyValueTab,
    findStreamTab,
    findBrowseTab,
  };
}
