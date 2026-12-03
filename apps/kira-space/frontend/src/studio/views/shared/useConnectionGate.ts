import type { ConnectionStatus } from '@shared/domain/connection';
import { useAsyncAction } from '@workbench/behaviour/asyncAction';
import { type ComputedRef, computed } from 'vue';
import { useTabsStore } from '../../../state/tabs';
import { useConnectionsStore } from '../../state/connections';

/** A restored tab shows only the reconnect button until pressed; nothing loads automatically. Reads reactive stores,
 *  so reactive inside a `computed`. */
export function tabNeedsReconnect(tabId: string, connectionId: string | null): boolean {
  const status = connectionId
    ? (useConnectionsStore().states[connectionId]?.status ?? 'disconnected')
    : 'disconnected';
  return !useTabsStore().isHydrated(tabId) || status !== 'connected';
}

/** The reconnect gate shared by grid/documents/keyvalue/stream/definition/console. `onLoad` varies: stream passes a
 *  closure with its `isBatch` check (a batch tab must not auto-load: each poll consumes the queue); console passes
 *  nothing (it hydrates without loading). */
export function useConnectionGate(
  tab: () => { id: string; connectionId: string | null },
  onLoad?: () => Promise<void> | void,
): {
  connectionStatus: ComputedRef<ConnectionStatus>;
  needsReconnect: ComputedRef<boolean>;
  reconnecting: ComputedRef<boolean>;
  onReconnectAndLoad(): Promise<boolean>;
} {
  const connectionStatus = computed<ConnectionStatus>(() => {
    const connectionId = tab().connectionId;
    return connectionId
      ? (useConnectionsStore().states[connectionId]?.status ?? 'disconnected')
      : 'disconnected';
  });

  const needsReconnect = computed(() => tabNeedsReconnect(tab().id, tab().connectionId));

  // Returns whether the tab ended up connected. Go's ConnectionsService.Connect never rejects for a
  // bad connection (wrong password, unreachable host); it resolves with that state, so a caller must
  // re-check connectionStatus after the await. markHydrated/onLoad run only once it connected.
  let connected = false;
  const reconnect = useAsyncAction(async (connectionId: string) => {
    connected = false;
    if (connectionStatus.value !== 'connected') {
      await useConnectionsStore().connectConnection(connectionId);
    }
    if (connectionStatus.value !== 'connected') return;
    useTabsStore().markHydrated(tab().id);
    await onLoad?.();
    connected = true;
  });
  async function onReconnectAndLoad(): Promise<boolean> {
    const connectionId = tab().connectionId;
    if (!connectionId) return false;
    await reconnect.run(connectionId);
    return connected;
  }

  return {
    connectionStatus,
    needsReconnect,
    reconnecting: reconnect.pending,
    onReconnectAndLoad,
  };
}

// One-shot, non-reactive counterpart for a call site (OperationsPanel's Re-run) that reconnects then acts once on a
// tab it just opened. Calling the `computed()`s above from a late callback creates them with no effect scope to
// dispose them; this reads connectionsStore.states directly. Same success signal as onReconnectAndLoad.
export async function ensureConnectedOnce(
  tabId: string,
  connectionId: string | null,
): Promise<boolean> {
  if (!connectionId) return false;
  const connectionsStore = useConnectionsStore();
  if (connectionsStore.states[connectionId]?.status !== 'connected') {
    await connectionsStore.connectConnection(connectionId);
  }
  if (connectionsStore.states[connectionId]?.status !== 'connected') return false;
  useTabsStore().markHydrated(tabId);
  return true;
}

// A gated view's toolbar Refresh must not call a plain reload while the tab sits behind the
// Reconnect gate (a doomed call against an unconnected connection). It reconnects and loads, as the
// gate's own button does.
export function refreshOrReconnect(
  needsReconnect: boolean,
  onReconnectAndLoad: () => Promise<unknown>,
  refresh: () => void | Promise<void>,
): void {
  if (needsReconnect) {
    void onReconnectAndLoad();
    return;
  }
  void refresh();
}
