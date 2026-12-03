import { cellText, isNull, type StreamPage } from '@shared/protocol/page';
import { matchesQuery } from '@workbench/behaviour/match';
import { registerTabRuntimeCleanup } from '@workbench/state/tabRuntime';
import { defineStore } from 'pinia';
import { reactive } from 'vue';
import { usePageSearchFilterStore } from '../shared/page/searchFilter';
import { getPage } from './page';

// Client-side filter over the fetched page, as grid/search.ts but simpler: one case-insensitive
// substring match across five columns; Kafka and SQS alike.
interface StreamSearchState {
  query: string;
  matches: number[]; // row indices, ascending
  index: number; // position within `matches`, or -1 when there are none
  page?: WeakRef<StreamPage>; // page the scan ran over; a mismatch on remount means rescan
}

export const useStreamSearchStore = defineStore('streamSearch', () => {
  const searchState = reactive({} as Record<string, StreamSearchState>);

  function clearSearchState(tabId: string): void {
    delete searchState[tabId];
  }

  // closeTab cannot import this leaf, so it registers here like grid/search.ts.
  registerTabRuntimeCleanup(clearSearchState);

  // Not `streamRow`: its cached reads decoded every row on the first keystroke, undoing window
  // pruning. Each column is checked alone.
  function rowMatches(
    page: StreamPage,
    row: number,
    needle: string,
    decoder: TextDecoder,
  ): boolean {
    if (!isNull(page.keys, row) && matchesQuery(cellText(page.keys, row, decoder), needle)) {
      return true;
    }
    if (matchesQuery(cellText(page.headers, row, decoder), needle)) return true;
    if (matchesQuery(cellText(page.attrs, row, decoder), needle)) return true;
    if (
      !isNull(page.timestamps, row) &&
      matchesQuery(cellText(page.timestamps, row, decoder), needle)
    ) {
      return true;
    }
    return !isNull(page.bodies, row) && matchesQuery(cellText(page.bodies, row, decoder), needle);
  }

  function runSearch(tabId: string, query: string): void {
    if (query.trim() === '') {
      clearSearchState(tabId);
      return;
    }
    const page = getPage(tabId);
    const needle = query;
    const matches: number[] = [];
    if (page) {
      const decoder = new TextDecoder();
      for (let row = 0; row < page.rowCount; row++) {
        if (rowMatches(page, row, needle, decoder)) matches.push(row);
      }
    }
    searchState[tabId] = {
      query,
      matches,
      index: matches.length > 0 ? 0 : -1,
      ...(page ? { page: new WeakRef(page) } : {}),
    };
  }

  // Matches are already ascending distinct row indices; the toggle only gates them.
  function matchedRows(tabId: string): number[] | null {
    if (!usePageSearchFilterStore().isSearchFiltering(tabId)) return null;
    return searchState[tabId]?.matches ?? null;
  }

  function goToNextMatch(tabId: string): number | null {
    const s = searchState[tabId];
    if (!s || s.matches.length === 0) return null;
    s.index = (s.index + 1) % s.matches.length;
    return s.matches[s.index];
  }

  function goToPrevMatch(tabId: string): number | null {
    const s = searchState[tabId];
    if (!s || s.matches.length === 0) return null;
    s.index = (s.index - 1 + s.matches.length) % s.matches.length;
    return s.matches[s.index];
  }

  return {
    searchState,
    clearSearchState,
    runSearch,
    matchedRows,
    goToNextMatch,
    goToPrevMatch,
  };
});
