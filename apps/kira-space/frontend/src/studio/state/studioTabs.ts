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

// The shared skeleton (persistableTabs/saveIfChanged/openTab/closeTab) lives in
// packages/workbench/src/state/createTabsStore.ts. This file keeps per-kind typed sugar and every
// Studio-only feature: incognito filtering, the module-local `hydrated` reconnect gate, and the
// `control.onConnectionsChanged`/`onConnectionState` listeners, composed on through
// `onOpened`/`onClosed`/`onDuplicated`/`extend`.

export interface RecentTableEntry {
  connectionId: string;
  path: string;
  kind: 'data' | 'document' | 'keyvalue' | 'stream';
  openedAt: number;
}

const RECENT_TABLES_LIMIT = 20;

// Kinds whose fetched page survives a connection drop (read-only behind StaleDataStrip).
const KEEPS_DATA_ON_DROP = new Set<TabKind>(['data', 'document', 'keyvalue', 'stream', 'console']);

// Its own store, separate from tabs: the "Recent tables" list has one external reader
// (StudioStart.vue) and one writer (`openTab`, in useTabsStore).
export const useRecentTablesStore = defineStore('recentTables', () => {
  // In-memory only, like the hydrated-reconnect-gate set below — resets on relaunch rather than
  // adding a new storage table for tab-open history.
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

// "Not yet loaded, shows Reconnect & load": in memory only. A restored session comes back with every
// tab in this state (hydrateTabs never adds to it); reconnecting or reopening a tab against a live
// connection clears it (onOpened). Module-local rather than in `tabsState`: Kira Space has no
// equivalent (no live connection to lose).
const hydratedIds = reactive(new Set<string>());

function markHydrated(id: string): void {
  hydratedIds.add(id);
}

// A read that comes back E_ENGINE_DOWN/E_CONNECT means the adapter is gone — flip the tab back to
// the Reconnect & load affordance rather than showing a red error (views/grid/state.ts's load()).
function unmarkHydrated(id: string): void {
  hydratedIds.delete(id);
}

function isHydrated(id: string): boolean {
  return hydratedIds.has(id);
}

// What the merged tab store (state/tabs.ts) composes in for the database and API kinds: the
// persistence rule and lifecycle hooks, and the typed openers/patchers/finders.
export const studioTabsHooks = {
  persistable: (t: TabRecord) =>
    !useTabIncognitoStore().isIncognito(t.id) && t.kind !== 'terminal' && t.kind !== 'script-run',
  onOpened(record: TabRecord, reused: boolean) {
    if (!reused) {
      markHydrated(record.id);
      return;
    }
    // Reopening against a live connection reads as "load this" just like a new tab. Otherwise a tab
    // left unhydrated by a disconnect or session restore stays behind the reconnect gate even though
    // the re-open proves the connection is up.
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
  // A tab moved in from another window keeps never being persisted here.
  onReceived(record: TabRecord, meta: { incognito: boolean }) {
    if (meta.incognito) useTabIncognitoStore().setIncognito(record.id, true);
  },
  // Duplicating an incognito tab to try a variant must not silently start persisting it: the copy
  // carries the flag too.
  onDuplicated(source: TabRecord, duplicate: TabRecord) {
    if (useTabIncognitoStore().isIncognito(source.id)) {
      useTabIncognitoStore().setIncognito(duplicate.id, true);
    }
  },
};

export function studioTabsExtension(actions: TabsStoreActions<string, TabRecord>) {
  const recentTablesStore = useRecentTablesStore(pinia);
  const tabIncognitoStore = useTabIncognitoStore(pinia);

  // `tabs.connection_id` is ON DELETE CASCADE, so a deleted connection's rows are already gone
  // server-side; a tab held here can never be re-inserted (every debounced save would throw FOREIGN KEY
  // and be discarded). Closing skips the discard prompt (a declined prompt would keep the orphan) but
  // shares `closeTabInternal` with a manual close, so pages and runtime are freed by one path.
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

  // An explicit Disconnect (or a lost connection surfacing as 'error') must regate every open tab of
  // the connection behind Reconnect, matching what the engine did with its cache; before, a tab kept
  // rendering pre-disconnect rows until something read it. Page bytes are freed except for
  // KEEPS_DATA_ON_DROP kinds, which show them read-only behind StaleDataStrip. The runtime record
  // (count, selection, find toolbar, actionError) stays, so the tab that returns is the same tab.
  control.onConnectionState((state) => {
    if (state.status !== 'disconnected' && state.status !== 'error') return;
    forgetConnectionTransactions(state.connectionId);
    for (const t of actions.tabs.value) {
      if (t.connectionId !== state.connectionId) continue;
      unmarkHydrated(t.id);
      if (!KEEPS_DATA_ON_DROP.has(t.kind)) actions.dropPageStoresForTab(t.id);
    }
  });

  // Turning incognito on flushes the tab's row immediately rather than at the next unrelated save.
  // tabIncognito.ts cannot call saveNow (it would recreate the cycle), so it publishes here. Saves
  // either direction: `setIncognito` updates `incognitoState.ids` before firing, so
  // `persistableTabs()`'s filter already sees the new state; an on-only guard would leave a tab
  // switched back to normal unpersisted.
  tabIncognitoStore.registerIncognitoSetListener((_tabId, _on) => {
    actions.saveNow();
  });

  // The six Studio openers share one sequence: find-existing-and-activate (opt-in via `reuse`), else
  // create-push-activate, then an opt-in `recordRecent`, differing in kind/state constructor. The
  // factory does not know `recentKind`, so each wrapper calls `recordRecent` gated on `!result.reused`:
  // only a freshly created tab records.

  // open-or-reuse via `actions.openTab`, then `recordRecent` on a freshly created tab (never a reused
  // one); callers differ only in tab kind and default-state factory.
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

  // Without `newTab`, activates an existing tab for the same (connectionId, path). "Open data in new
  // tab" always creates (`newTab: true`), so one table can be open N times with independent state:
  // identity is `id`, never `path`.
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

  // Opens a 'definition' tab, reusing an existing one for the same (connectionId, path), like
  // `openDataTab` minus `newTab`: the definition view has no "open in new tab".
  function openDefinitionTab(connectionId: string, path: string): string {
    return actions.openTab('definition', connectionId, path, () => defaultDefinitionTabState(), {
      reuse: true,
    }).id;
  }

  // Opens a new 'console' tab, always fresh: a console is a scratch surface (like "New Query"), so one
  // target routinely wants several. At the bare connection root (`path === ''`) a Postgres console has
  // no session-level way to switch to a non-primary database, so substituting a remembered "Set as
  // default" path here, before the engine sees it, needs no adapter change.
  function openConsoleTab(connectionId: string, path: string): string {
    const effectivePath =
      path === '' ? (useConsoleDefaultsStore().consoleDefaultFor(connectionId) ?? path) : path;
    return actions.openTab('console', connectionId, effectivePath, () => defaultConsoleTabState(), {
      reuse: false,
    }).id;
  }

  // Opens a 'document' tab, reusing one for the same (connectionId, path); `newTab` opens a fresh one.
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

  // Opens a 'keyvalue' tab, reusing one for the same (connectionId, path); `newTab` opens a fresh one.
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

  // Opens a 'stream' tab, reusing one for the same (connectionId, path); `newTab` opens a fresh one.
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

  // Opens a 'browse' tab over a redis database / s3 bucket's key or object space —
  // identity is the container (`path`), reused across "Browse keys"/"Browse objects" invocations
  // on the same container the same way openDataTab reuses a table's tab; `newTab` opens a fresh
  // one regardless, with its own independent levelPath.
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

  // Mirrors data/console/definition's skipUnchanged: moving to the level a tab already shows (e.g. a
  // duplicate reload) must not schedule a save.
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
