import type { ConnectionState, ConnectionSummary } from '@shared/domain/connection';
import type { SecretStorageStatus } from '@shared/domain/secrets';
import { defineStore } from 'pinia';
import { reactive, toRefs } from 'vue';
import { control } from '../bridge/control';

interface ConnectionsState {
  records: ConnectionSummary[];
  states: Record<string, ConnectionState>;
  // Reported once at startup and never changes for the life of the process — the
  // connection file dialog's secrets section reads this directly.
  secretStorage: SecretStorageStatus | null;
}

export const useConnectionsStore = defineStore('connections', () => {
  const state = reactive<ConnectionsState>({
    records: [],
    states: {},
    secretStorage: null,
  });

  // ConnectionsState.records is a plain array and twenty-six call sites re-derived this find-by-id predicate. Accepts null/undefined so a call site's `connectionId ? … : undefined` ternary collapses into the call.
  function connectionRecord(id: string | null | undefined): ConnectionSummary | undefined {
    if (!id) return undefined;
    return state.records.find((r) => r.id === id);
  }

  let unsubscribeState: (() => void) | null = null;
  let unsubscribeListChanged: (() => void) | null = null;

  async function hydrateConnections(): Promise<void> {
    const [records, states, secretStorage] = await Promise.all([
      control.connectionsList(),
      control.connectionsStates(),
      control.connectionsSecretsStatus(),
    ]);
    state.records = records;
    for (const s of states) state.states[s.connectionId] = s;
    state.secretStorage = secretStorage;

    unsubscribeState?.();
    unsubscribeState = control.onConnectionState((s) => {
      state.states[s.connectionId] = s;
    });

    // Covers any mutation outside this store's wrappers (duplicateConnection(), ...), such as a file edit or a direct IPC create, so the tree never diverges from what main persisted.
    unsubscribeListChanged?.();
    unsubscribeListChanged = control.onConnectionsChanged((records) => {
      state.records = records;
    });
  }

  // `onConnectionsChanged`'s full replace and this optimistic append are scheduled independently: the Wails server-mode transport (tests/e2e-real/) delivers the event on its own WebSocket ahead of the bound call's HTTP response often enough to expose it, and the desktop transport guarantees no order either.
  // Pushing a record the replace already added duplicates the row; upserting gives the same one-record result in either order.
  function upsertRecord(record: ConnectionSummary): void {
    const idx = state.records.findIndex((r) => r.id === record.id);
    if (idx >= 0) state.records[idx] = record;
    else state.records.push(record);
  }

  async function duplicateConnection(id: string): Promise<ConnectionSummary> {
    const created = await control.connectionsDuplicate(id);
    upsertRecord(created);
    return created;
  }

  // Optimistic like the tab strip; a rejection (an id deleted in another window) restores the
  // persisted order before rethrowing.
  async function reorderConnections(ids: string[]): Promise<void> {
    const byId = new Map(state.records.map((r) => [r.id, r]));
    const listed = ids.flatMap((id) => byId.get(id) ?? []);
    state.records = [...listed, ...state.records.filter((r) => !ids.includes(r.id))];
    try {
      state.records = await control.connectionsReorder(ids);
    } catch (err) {
      state.records = await control.connectionsList();
      throw err;
    }
  }

  async function deleteConnection(id: string): Promise<void> {
    await control.connectionsDelete(id);
    state.records = state.records.filter((r) => r.id !== id);
    delete state.states[id];
  }

  async function connectConnection(id: string): Promise<void> {
    const s = await control.connectionsConnect(id);
    state.states[id] = s;
  }

  async function disconnectConnection(id: string): Promise<void> {
    const s = await control.connectionsDisconnect(id);
    state.states[id] = s;
  }

  // Writes the username into the connection's file and seals the password. Go reconnects a live
  // connection, and the file load pushes the new record.
  async function updateConnectionCredentials(
    id: string,
    credentials: { username?: string; password?: string },
  ): Promise<void> {
    await control.connectionsUpdateCredentials(id, credentials);
  }

  return {
    ...toRefs(state),
    connectionRecord,
    hydrateConnections,
    upsertRecord,
    duplicateConnection,
    reorderConnections,
    deleteConnection,
    connectConnection,
    disconnectConnection,
    updateConnectionCredentials,
  };
});
