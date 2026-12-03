import type { ResponseHistoryEntry, ResponseHistorySnapshot } from '@shared/domain/responseHistory';
import { defineStore } from 'pinia';
import { createHistoryQueries } from '../../api/state/history';
import { findHttpRequestTab } from '../../api/tabs';
import { control } from '../../bridge/control';

// Per-tab HTTP history UI state: viewed entry, last action error, compare selection. Never persisted (the response is runtime-only); only tab.state.responsePane === 'history' persists.
// List and snapshots are server state in the queries owned by api/state/history.ts createHistoryQueries.
interface Extra {
  /** Compare selection, at most two. */
  selected: string[];
  /** List filter text; per-tab so a tab switch keeps it. */
  filterQuery: string;
}

const history = createHistoryQueries<ResponseHistoryEntry, ResponseHistorySnapshot, Extra>({
  domain: 'httpHistory',
  list: (itemId, tabId) => control.historyList(itemId, tabId),
  get: (id) => control.historyGet(id),
  remove: (id) => control.historyDelete(id),
  clear: (itemId, tabId) => control.historyClear(itemId, tabId),
  findTab: findHttpRequestTab,
  extra: () => ({ selected: [], filterQuery: '' }),
});

export const useHttpHistoryList = history.useHistoryList;
export const useHttpHistoryViewing = history.useHistoryViewing;

export const useHttpHistoryStore = defineStore('httpHistory', () => {
  const {
    ui,
    ensure,
    view: viewHistoryEntry,
    backToLatest,
    noteRecorded: noteSendRecorded,
  } = history;

  async function deleteHistoryEntry(tabId: string, id: string): Promise<void> {
    await history.del(tabId, id);
    const state = ui[tabId];
    if (state) state.selected = state.selected.filter((s) => s !== id);
  }

  /** Destructive and unrecoverable: the caller gates it behind confirm(). */
  async function clearHistory(tabId: string): Promise<void> {
    await history.clearAll(tabId);
    const state = ui[tabId];
    if (state) state.selected = [];
  }

  function setFilterQuery(tabId: string, query: string): void {
    ensure(tabId).filterQuery = query;
  }

  /** A checkbox per row, capped at two: a third toggle is a no-op, not an eviction of the first (the caller disables unchecked rows once two are selected). */
  function toggleSelected(tabId: string, id: string): void {
    const state = ensure(tabId);
    const i = state.selected.indexOf(id);
    if (i !== -1) {
      state.selected.splice(i, 1);
      return;
    }
    if (state.selected.length >= 2) return;
    state.selected.push(id);
  }

  return {
    ui,
    viewHistoryEntry,
    backToLatest,
    noteSendRecorded,
    deleteHistoryEntry,
    clearHistory,
    toggleSelected,
    setFilterQuery,
  };
});
