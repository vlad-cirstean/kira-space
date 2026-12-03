import type { CodeSearchEvent, FileMatches, SearchStats } from '@shared/domain/repo';
import { errorText } from '@workbench/bridge/codedError';
import { fireAndForget } from '@workbench/bridge/fireAndForget';
import { defineStore } from 'pinia';
import { markRaw } from 'vue';
import { control } from '../../../../bridge/control';
import { createPerRepoState } from '../../../../repo/state/perRepo';

// Task Files tab content search: per-branch worktree state, query/options, streamed results. Runs on Enter or the Search button only (each run reads every non-skipped file).
// TanStack Query declined: results arrive as a push stream on `kira:code:search` routed by searchId, not request/response.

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
  // Path-sorted, markRaw'd (see insertByPath). Read only through insertByPath/searchRows; track `filesVersion` for reactivity.
  files: FileMatches[];
  // Bumped per incoming batch that mutates `files` in place. `files` is markRaw'd (splicing never walks a reactive proxy), so Vue cannot see
  // those mutations; searchRows reads this counter instead.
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

// Workers emit out of order; inserting each group at its sorted position (git ls-files is sorted) keeps the list stable and alphabetical.
// A repeated path replaces its group.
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

// Flat row fold for VirtualList: a header row per file, then its match rows unless collapsed; uniform height keeps a 10,000-match run to a screenful.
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

  // searchId to branchId: events route by searchId only; this finds the state entry without scanning every repo.
  const branchBySearchId = new Map<string, string>();

  // Created lazily on the first search so a window that never opens a Files tab holds no listener; never at module load.
  let unsubscribe: (() => void) | null = null;

  function ensureSubscribed(): void {
    if (unsubscribe) return;
    unsubscribe = control.onCodeSearch(handleCodeSearchEvent);
  }

  // A Wails event can overtake the StartSearch reply; hold it until the start resolves (same shape as createOpLogStore's buffer).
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

    // Groups and `state.files` are markRaw'd: a reactive array made each mid-array splice walk Vue's get/set traps (O(F^2) while streaming;
    // 41,550ms vs 2ms on a capped 10,000-match run). A raw array notifies nobody, so `filesVersion` signals searchRows.
    for (const group of event.files) insertByPath(state.files, markRaw(group));
    if (event.files.length > 0) state.filesVersion++;

    if (event.done) {
      state.running = false;
      state.stats = event.stats ?? null;
      state.error = event.error?.message ?? null;
      branchBySearchId.delete(event.searchId);
    }
  }

  /** Runs the branch's current query/options; no-op for a blank query. A rejected call (bad regex, git unavailable) sets `error` and leaves `running` false instead of throwing. */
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
        // Released (tab or branch switch) mid-start: the backend reopened the session, so stop the search and close it. A remount that already
        // owns the branch shares that session; leave it, its next BeginSearch supersedes this one.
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

  /** Stops the branch's in-flight search; fire-and-forget: the terminal event it still owes clears `running`. */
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
    // `state.files` is markRaw'd, so in-place splices notify nobody; read `filesVersion` first to depend on new groups.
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

  /** Drops the branch's cached search state when the Files tab goes away. */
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
