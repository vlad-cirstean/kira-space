import { registerTabRuntimeCleanup } from '@workbench/state/tabRuntime';
import { type ComputedRef, computed, shallowReactive } from 'vue';
import type { SearchHandle, SearchQuery } from './scan';
import { usePageSearchFilterStore } from './searchFilter';

// What views/shared/page/SearchToolbar.vue is bound to. Each search module exports one literal of
// this shape (createPageSearch's `pageSearchApi`) — the toolbar itself never imports a specific
// view's page or search module.
export interface PageSearchApi<M extends { row: number }> {
  runSearch(
    tabId: string,
    q: SearchQuery,
    onProgress: (
      found: number,
      rowsScanned: number,
      totalRows: number,
      soFar: readonly M[],
    ) => void,
  ): SearchHandle<M>;
  clearSearchState(tabId: string): void;
  /** `pending` is set on every partial (mid-scan) publication and absent on the completed one: the
   *  toolbar's "has this scan finished" read (matchedRows returns null while set, so filtering
   *  never hides a row the scan has not reached). `found` is the true, uncapped match count,
   *  present whenever `matches` is; `undefined` only for a tab with no search state. */
  searchState: Record<
    string,
    {
      matches: M[];
      index: number;
      pending?: boolean;
      found?: number;
      matchedRows?: number[];
      /** Page the completed scan ran over; a mismatch on remount means rescan. */
      page?: WeakRef<object>;
    }
  >;
  matchedRows(tabId: string): number[] | null;
  pageVersion: { n: number };
  /** This tab's own page object; lets the toolbar ignore `pageVersion` bumps from other tabs. */
  pageOf?(tabId: string): unknown;
  loadedRowCount(tabId: string): number;
}

export type RunSearch<M extends { row: number }> = PageSearchApi<M>['runSearch'];

/** The per-tab match record + its tab-close cleanup registration, once per view module. Moved
 *  here from scan.ts (P39 iter3 F4/D3) — this is about per-tab search *state*, not scanning,
 *  and createPageSearch below is its only caller. */
function createSearchState<M extends { row: number }>(): {
  searchState: PageSearchApi<M>['searchState'];
  clearSearchState(tabId: string): void;
  matchedRows(tabId: string): number[] | null;
} {
  // Every writer (SearchToolbar.vue's startSearch/goNext/goPrev) replaces a tab's whole entry
  // atomically (a scan publishes a new `matches` array, never pushes into one), so nothing below the
  // top level needs reactivity. `reactive()` deep-wrapped every match in a Proxy for no benefit;
  // shallowReactive tracks `searchState[id]` being set.
  const searchState = shallowReactive({} as PageSearchApi<M>['searchState']);

  function clearSearchState(tabId: string): void {
    delete searchState[tabId];
    // BrowseView.vue's split keys its own preview pane's keyvalue search state
    // `${tabId}::preview` — not a real tab id, so it never closes on its own; it dies only when
    // the browse tab that owns it does. A no-op for every instance of this factory that never has
    // one (grid/documents/stream), harmless to widen generically here rather than per view.
    delete searchState[`${tabId}::preview`];
  }
  registerTabRuntimeCleanup(clearSearchState);

  // A partial (mid-scan) publication filters nothing — the matches found *so far* say
  // nothing about the rows the scan hasn't reached yet, and hiding on that basis would make rows
  // vanish and reappear as the scan caught up, under a user trying to read them.
  function matchedRows(tabId: string): number[] | null {
    const entry = searchState[tabId];
    if (entry?.pending) return null;
    return usePageSearchFilterStore().matchedRowsOf(tabId, entry?.matches, entry?.matchedRows);
  }

  return { searchState, clearSearchState, matchedRows };
}

// One factory assembles the PageSearchApi literal from createSearchState()'s three return values
// plus a module's own runSearch/pageVersion/pageOf.
export function createPageSearch<M extends { row: number }>(opts: {
  runSearch: RunSearch<M>;
  pageVersion: { n: number };
  pageOf?: PageSearchApi<M>['pageOf'];
  loadedRowCount(tabId: string): number;
}): {
  searchState: PageSearchApi<M>['searchState'];
  clearSearchState(tabId: string): void;
  matchedRows(tabId: string): number[] | null;
  pageSearchApi: PageSearchApi<M>;
} {
  const { searchState, clearSearchState, matchedRows } = createSearchState<M>();
  return {
    searchState,
    clearSearchState,
    matchedRows,
    pageSearchApi: {
      runSearch: opts.runSearch,
      clearSearchState,
      searchState,
      matchedRows,
      pageVersion: opts.pageVersion,
      pageOf: opts.pageOf,
      loadedRowCount: opts.loadedRowCount,
    },
  };
}

/** createPageSearch for a module whose search scope is one page store keyed by tab id. */
export function createSinglePageSearch<M extends { row: number }>(
  runSearch: RunSearch<M>,
  page: { getPage(tabId: string): { rowCount: number } | null; pageVersion: { n: number } },
): ReturnType<typeof createPageSearch<M>> {
  return createPageSearch<M>({
    runSearch,
    pageVersion: page.pageVersion,
    pageOf: page.getPage,
    loadedRowCount: (tabId) => page.getPage(tabId)?.rowCount ?? 0,
  });
}

// The match set plus current-match computed that DocumentView.vue, KeyValueView.vue and
// ConsoleResultGrid.vue each built, rebuilt only when the search result changes (a completed scan
// or prev/next), not per cell. `col`'s type differs ('field' | 'value' for key/value, a page column
// index elsewhere). `tabId` is a function so the computed re-tracks when a caller's prop changes.
//
// A nested Map/Set gives `has` O(1) lookup without a `${row}:${col}` string allocation per match
// per rebuild (row is a native number; col is whatever primitive C already is).
export function createMatchIndex<C>(
  state: Record<string, { matches: { row: number; col: C }[]; index: number }>,
  tabId: () => string,
): ComputedRef<{
  has(row: number, col: C): boolean;
  isCurrent(row: number, col: C): boolean;
} | null> {
  // A bare Next/Prev moves only `index` (SearchToolbar.vue's goNext/goPrev replace the entry with
  // `{ ...e, index }`), so this computed's tracked dependency, `state[tabId()]`'s reference,
  // changes though `entry.matches` is the same array. Vue's computed cannot see nested fields of a
  // shallowReactive state, so this keeps its own memo keyed on `entry.matches` identity: Next/Prev
  // rebuilds nothing, only a new match array (scan tick or completed scan) pays the O(matches)
  // rebuild.
  let lastMatches: { row: number; col: C }[] | null = null;
  let lastByRow: Map<number, Set<C>> | null = null;

  return computed(() => {
    const entry = state[tabId()];
    if (!entry) return null;

    let byRow: Map<number, Set<C>>;
    if (entry.matches === lastMatches && lastByRow) {
      byRow = lastByRow;
    } else {
      byRow = new Map<number, Set<C>>();
      for (const m of entry.matches) {
        let cols = byRow.get(m.row);
        if (!cols) {
          cols = new Set<C>();
          byRow.set(m.row, cols);
        }
        cols.add(m.col);
      }
      lastMatches = entry.matches;
      lastByRow = byRow;
    }

    const current = entry.index >= 0 ? entry.matches[entry.index] : undefined;
    return {
      has: (row: number, col: C) => byRow.get(row)?.has(col) ?? false,
      isCurrent: (row: number, col: C) => !!current && current.row === row && current.col === col,
    };
  });
}
