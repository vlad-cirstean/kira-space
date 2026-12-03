import { registerTabRuntimeCleanup } from '@workbench/state/tabRuntime';
import { defineStore } from 'pinia';
import { reactive } from 'vue';

// Shared find-bar toggle state for grid/documents/keyvalue/stream: one module, one cleanup registration. Also holds
// each tab's find-bar input (query + toggles) so a tab switch that unmounts the bar can restore it.
export interface FindInput {
  query: string;
  matchCase: boolean;
  wholeWord: boolean;
  regex: boolean;
}

const EMPTY_FIND: Readonly<FindInput> = {
  query: '',
  matchCase: false,
  wholeWord: false,
  regex: false,
};

export const usePageSearchFilterStore = defineStore('pageSearchFilter', () => {
  const state = reactive<Record<string, boolean>>({});
  const find = reactive<Record<string, FindInput>>({});

  function findInput(tabId: string): FindInput {
    return find[tabId] ?? EMPTY_FIND;
  }

  function setFindInput(tabId: string, patch: Partial<FindInput>): void {
    find[tabId] = { ...findInput(tabId), ...patch };
  }

  function clearFind(tabId: string): void {
    delete find[tabId];
    delete state[tabId];
  }

  function isSearchFiltering(tabId: string): boolean {
    return state[tabId] === true;
  }

  function setSearchFiltering(tabId: string, on: boolean): void {
    if (on) state[tabId] = true;
    else delete state[tabId];
  }

  function clearSearchFilterState(tabId: string): void {
    delete state[tabId];
    // Widens the same way search.ts's own clearSearchState does — see its comment.
    delete state[`${tabId}::preview`];
    delete find[tabId];
    delete find[`${tabId}::preview`];
  }

  registerTabRuntimeCleanup(clearSearchFilterState);

  // Ascending, de-duplicated page-row indices with a match, or `null` when the filter is off or no completed scan
  // exists. Scanners emit ascending rows, so one pass, no sort, no Set.
  function matchedRowsOf(
    tabId: string,
    matches: ReadonlyArray<{ row: number }> | undefined,
    scannedRows?: number[],
  ): number[] | null {
    if (!isSearchFiltering(tabId) || !matches) return null;
    if (scannedRows) return scannedRows;
    const rows: number[] = [];
    let last = -1;
    for (const m of matches) {
      if (m.row !== last) {
        rows.push(m.row);
        last = m.row;
      }
    }
    return rows;
  }

  return {
    isSearchFiltering,
    setSearchFiltering,
    matchedRowsOf,
    findInput,
    setFindInput,
    clearFind,
  };
});
