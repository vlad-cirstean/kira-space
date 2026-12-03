import type { ObjectDefinition } from '@shared/domain/definition';
import type { ObjectMeta } from '@shared/domain/tree';
import { errorText } from '@workbench/bridge/codedError';
import { defineStore } from 'pinia';
import { useTabsStore } from '../../../state/tabs';
import { control } from '../../bridge/control';
import { useConnectionsStore } from '../../state/connections';
import { useStaleDataStore } from '../../state/staleData';
import { createRuntimeStore } from '../shared/viewOp';

interface DefinitionViewRuntime {
  status: 'idle' | 'loading' | 'error';
  error: string | null; // the raw IPC message, '[CODE] text' and all
  source: 'cache' | 'server' | null;
  definition: ObjectDefinition | null;
  // Structure's columns/indexes come from the grid's describe(), an independently cached second load.
  meta: ObjectMeta | null;
  // Find-bar state outlives the view's unmount on tab switch; session-only.
  searchOpen: boolean;
  structureFilter: string;
}

function defaultRuntime(): DefinitionViewRuntime {
  return {
    status: 'idle',
    error: null,
    source: null,
    definition: null,
    meta: null,
    searchOpen: false,
    structureFilter: '',
  };
}

export const useDefinitionViewStore = defineStore('definitionView', () => {
  const { runtime, ensureRuntime } = createRuntimeStore<DefinitionViewRuntime>(defaultRuntime);

  function findTab(tabId: string) {
    return useTabsStore().tabs.find((t) => t.id === tabId && t.kind === 'definition') ?? null;
  }

  // Simpler than the grid's load(): no op-id bookkeeping or supersession guard; only onMounted and Refresh call it.
  async function load(tabId: string, opts?: { refresh?: boolean }): Promise<void> {
    const tab = findTab(tabId);
    if (!tab?.connectionId) return;
    const rt = ensureRuntime(tabId);
    rt.status = 'loading';
    rt.error = null;

    // caps.describe gates the second load: kafka/sqs/redis/s3 always throw E_UNSUPPORTED, so `meta` stays null.
    const canDescribe = useConnectionsStore().states[tab.connectionId]?.caps?.describe === true;

    // describe() may fail independently; a failure leaves `meta` null.
    // Promise.allSettled keeps a supported describe() failure (denied query, dropped connection) from blanking the tab.
    const [definitionResult, describeResult] = await Promise.allSettled([
      control.treeDefinition(tab.connectionId, tab.path, opts?.refresh, tabId),
      canDescribe
        ? control.treeDescribe(tab.connectionId, tab.path, opts?.refresh, tabId)
        : Promise.resolve(null),
    ]);

    if (definitionResult.status === 'rejected') {
      // On error store the message only: no [CODE] prefix parse, no unmarkHydrated.
      // The reconnect gate derives from connectionsState.states[…].status, which the connection:state event flips.
      const err = definitionResult.reason;
      rt.status = 'error';
      rt.error = errorText(err);
      return;
    }
    rt.definition = definitionResult.value.definition;
    rt.source = definitionResult.value.source;
    rt.meta = describeResult.status === 'fulfilled' ? (describeResult.value?.meta ?? null) : null;
    useStaleDataStore().stamp(tabId, tab.connectionId);
    rt.status = 'idle';
  }

  /** Stale: connection gone, or read under another connection session. */
  function isStale(tabId: string): boolean {
    const connectionId = findTab(tabId)?.connectionId;
    return connectionId ? useStaleDataStore().isStale(tabId, tabId, connectionId) : false;
  }

  function setSearchOpen(tabId: string, open: boolean): void {
    ensureRuntime(tabId).searchOpen = open;
  }

  function setStructureFilter(tabId: string, query: string): void {
    ensureRuntime(tabId).structureFilter = query;
  }

  return { runtime, isStale, load, setSearchOpen, setStructureFilter };
});
