import type { CodeSearchEvent, FileMatches, SearchStats } from '@shared/domain/repo';
import { errorText } from '@workbench/bridge/codedError';
import { fireAndForget } from '@workbench/bridge/fireAndForget';
import { defineStore } from 'pinia';
import { markRaw } from 'vue';
import { control } from '../../../../bridge/control';
import { createPerRepoState } from '../../../../repo/state/perRepo';

// Task Files content search. TanStack Query declined: results are a push stream on
// `kira:code:search` routed by searchId, not request/response.

export interface FileSearchOptions {
  regex: boolean;
  caseSensitive: boolean;
  wholeWord: boolean;
}

function defaultOptions(): FileSearchOptions {
  return { regex: false, caseSensitive: false, wholeWord: false };
}

interface FileSearchState {
  query: string;
  options: FileSearchOptions;
  searchId: string | null;
  running: boolean;
  // Read only through insertByPath/searchRows; track `filesVersion`.
  files: FileMatches[];
  // Bumped per batch mutating `files` in place; Vue cannot see markRaw'd mutations, so searchRows
  // reads this.
  filesVersion: number;
  collapsed: Set<string>;
  stats: SearchStats | null;
  error: string | null;
}

function emptySearchState(): FileSearchState {
  return {
    query: '',
    options: defaultOptions(),
    searchId: null,
    running: false,
    files: markRaw([]),
    filesVersion: 0,
    collapsed: new Set(),
    stats: null,
    error: null,
  };
}

// Workers emit out of order; inserting at the sorted position keeps the list alphabetical. A
// repeated path replaces its group.
function insertByPath(files: FileMatches[], group: FileMatches): void {
  let lo = 0;
  let hi = files.length;
  while (lo < hi) {
    const mid = (lo + hi) >>> 1;
    if (files[mid].path < group.path) lo = mid + 1;
    else hi = mid;
  }
  if (files[lo]?.path === group.path) files.splice(lo, 1, group);
  else files.splice(lo, 0, group);
}

// Uniform row height keeps a 10,000-match run to a screenful.
export interface FileSearchRowVm {
  key: string;
  kind: 'file' | 'match';
  path: string;
  // 'file' rows only:
  matchCount?: number;
  collapsed?: boolean;
  fileTruncated?: boolean;
  // 'match' rows only:
  line?: number;
  column?: number;
  endColumn?: number;
  preview?: string;
  previewMatchStart?: number;
  previewMatchEnd?: number;
}

export const useAdeFileSearchStore = defineStore('adeFileSearch', () => {
  const perBranch = createPerRepoState(emptySearchState);
  const byBranch = perBranch.all;
  const { stateFor } = perBranch;

  function searchQuery(branchId: string): string {
    return byBranch.get(branchId)?.query ?? '';
  }

  function setSearchQuery(branchId: string, query: string): void {
    stateFor(branchId).query = query;
  }

  function searchOptions(branchId: string): FileSearchOptions {
    return byBranch.get(branchId)?.options ?? defaultOptions();
  }

  function toggleSearchOption(branchId: string, key: keyof FileSearchOptions): void {
    const state = stateFor(branchId);
    state.options[key] = !state.options[key];
  }

  function searchRunning(branchId: string): boolean {
    return byBranch.get(branchId)?.running ?? false;
  }

  function searchStats(branchId: string): SearchStats | null {
    return byBranch.get(branchId)?.stats ?? null;
  }

  function searchError(branchId: string): string | null {
    return byBranch.get(branchId)?.error ?? null;
  }

  // Events route by searchId only; this finds the state entry without scanning every repo.
  const branchBySearchId = new Map<string, string>();

  // Lazy, so a window that never opens a Files tab holds no listener.
  let unsubscribe: (() => void) | null = null;

  function ensureSubscribed(): void {
    if (unsubscribe) return;
    unsubscribe = control.onCodeSearch(handleCodeSearchEvent);
  }

  // A Wails event can overtake the StartSearch reply; hold it until the start resolves.
  const earlyEvents: CodeSearchEvent[] = [];
  let startsInFlight = 0;

  function handleCodeSearchEvent(event: CodeSearchEvent): void {
    const branchId = branchBySearchId.get(event.searchId);
    if (!branchId) {
      // A superseded or already-finished search's late batch is dropped.
      if (startsInFlight > 0) earlyEvents.push(event);
      return;
    }
    const state = byBranch.get(branchId);
    if (!state || state.searchId !== event.searchId) return;

    // markRaw: a reactive array made each mid-array splice walk Vue's traps (41,550ms vs 2ms on
    // 10,000 matches); `filesVersion` signals searchRows.
    for (const group of event.files) insertByPath(state.files, markRaw(group));
    if (event.files.length > 0) state.filesVersion++;

    if (event.done) {
      state.running = false;
      state.stats = event.stats ?? null;
      state.error = event.error?.message ?? null;
      branchBySearchId.delete(event.searchId);
    }
  }

  /** A rejected call (bad regex, git unavailable) sets `error` and leaves `running` false. */
  async function startSearch(branchId: string): Promise<void> {
    const state = stateFor(branchId);
    if (state.query.trim() === '') return;
    ensureSubscribed();

    if (state.searchId) branchBySearchId.delete(state.searchId); // supersede our previous run
    state.files = markRaw([]);
    state.filesVersion++;
    state.collapsed = new Set();
    state.stats = null;
    state.error = null;
    state.running = true;
    state.searchId = null;

    startsInFlight++;
    try {
      const { searchId } = await control.adeTaskFilesSearch(branchId, {
        query: state.query,
        regex: state.options.regex,
        caseSensitive: state.options.caseSensitive,
        wholeWord: state.options.wholeWord,
      });
      if (byBranch.get(branchId) !== state) {
        // Released mid-start: the backend reopened the session, so stop and close it. A remount
        // that owns the branch shares it; leave it.
        if (!byBranch.has(branchId)) {
          cancelSearch(branchId);
          fireAndForget(control.adeTaskFilesClose(branchId), 'files');
        }
        return;
      }
      state.searchId = searchId;
      branchBySearchId.set(searchId, branchId);
    } catch (err) {
      state.running = false;
      state.error = errorText(err);
    } finally {
      startsInFlight--;
      for (const held of earlyEvents.splice(0)) handleCodeSearchEvent(held);
    }
  }

  /** Fire-and-forget: the terminal event it still owes clears `running`. */
  function cancelSearch(branchId: string): void {
    fireAndForget(control.adeTaskFilesCancelSearch(branchId), 'search');
  }

  function toggleSearchCollapse(branchId: string, path: string): void {
    const state = stateFor(branchId);
    if (state.collapsed.has(path)) state.collapsed.delete(path);
    else state.collapsed.add(path);
  }

  function searchRows(branchId: string): FileSearchRowVm[] {
    const state = byBranch.get(branchId);
    if (!state) return [];
    // In-place splices notify nobody; read `filesVersion` first to depend on new groups.
    void state.filesVersion;
    const rows: FileSearchRowVm[] = [];
    for (const group of state.files) {
      const collapsed = state.collapsed.has(group.path);
      rows.push({
        key: `file:${group.path}`,
        kind: 'file',
        path: group.path,
        matchCount: group.matches.length,
        collapsed,
        fileTruncated: group.truncated,
      });
      if (collapsed) continue;
      group.matches.forEach((m, i) => {
        rows.push({
          key: `match:${group.path}:${i}`,
          kind: 'match',
          path: group.path,
          line: m.line,
          column: m.column,
          endColumn: m.endColumn,
          preview: m.preview,
          previewMatchStart: m.previewMatchStart,
          previewMatchEnd: m.previewMatchEnd,
        });
      });
    }
    return rows;
  }

  function dropSearch(branchId: string): void {
    const state = byBranch.get(branchId);
    if (state?.searchId) branchBySearchId.delete(state.searchId);
    perBranch.drop(branchId);
  }

  return {
    searchQuery,
    setSearchQuery,
    searchOptions,
    toggleSearchOption,
    searchRunning,
    searchStats,
    searchError,
    startSearch,
    cancelSearch,
    toggleSearchCollapse,
    searchRows,
    dropSearch,
  };
});
