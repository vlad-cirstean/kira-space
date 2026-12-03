/**
 * `RefsPopover.vue`'s tab fold: one filter box, a per-tab order/pin/cap pass, and the row-id list for roving focus. Pure; reuses `refListModel.ts`'s `filterRefs`/`sortTags`/`capItems`/`REF_LIST_SECTION_CAP`.
 *
 * The filter scopes to the active tab; every tab's `counts` is a live match count once the query is non-empty, using that tab's field scope.
 *
 * Local branches rank HEAD, worktree-checked-out rows, then `committerDate` descending (ties by name). Remote branches and the global stash bucket rank by recency. Tags and the stash stack keep their order. `capWithPins` never caps out a pinned row or splits a stack group; `capSteps` raises one list's cap for the current panel-open.
 */
import { orderWorktrees, worktreeLabel } from '@kira/git-core';
import type { RefRow, StashEntry, WorktreeEntry } from '@kira/git-ipc';
import { compareNatural, matchesQuery } from '@workbench/behaviour/match';
import { filterRefs, sortTags } from './refListModel.ts';
import { stashLabel } from './stashListModel.ts';

export type PickerTab = 'branches' | 'tags' | 'stashes' | 'worktrees';

export interface PickerList<T> {
  readonly visible: readonly T[];
  readonly hiddenCount: number;
}

export interface PickerInput {
  readonly branches: readonly RefRow[];
  readonly remoteBranches: readonly RefRow[];
  readonly tags: readonly RefRow[];
  readonly stashes: readonly StashEntry[];
  readonly worktrees: readonly WorktreeEntry[];
}

/** `worktreeLabel` from `@kira/git-core`, re-exported so `WorktreeList.vue` imports from one package. */
export { worktreeLabel };

/** Case-insensitive substring, not fuzzy, like `filterRefs`/`filterFiles`. `needle` is pre-trimmed/lowered once by
 *  the caller. */
function matchesText(haystack: string, needle: string): boolean {
  return matchesQuery(haystack, needle);
}

function filterStashes(entries: readonly StashEntry[], needle: string): StashEntry[] {
  if (needle === '') return [...entries];
  return entries.filter(
    (e) =>
      matchesText(stashLabel(e), needle) || (e.branch !== null && matchesText(e.branch, needle)),
  );
}

function filterWorktrees(entries: readonly WorktreeEntry[], needle: string): WorktreeEntry[] {
  if (needle === '') return [...entries];
  return entries.filter(
    (w) => matchesText(worktreeLabel(w), needle) || matchesText(w.path, needle),
  );
}

/** Comparator for recency-ranked ref lists: `committerDate` descending, ties by name. Used for local branches'
 *  unpinned tail and remote branches (never HEAD or `checkedOutIn`, so no pin step). */
function byRecencyThenName(a: RefRow, b: RefRow): number {
  return b.committerDate - a.committerDate || compareNatural(a.shortName, b.shortName);
}

/** HEAD first, then a branch checked out in another worktree, then everything else by
 *  recency — closing N3/N4. Pinned rows lead, so a cap over the ordered list never drops one. */
function orderLocalBranches(rows: readonly RefRow[]): RefRow[] {
  const isPinned = (r: RefRow) => r.isHead || r.checkedOutIn !== undefined;
  const pinned = rows
    .filter(isPinned)
    .sort(
      (a, b) => Number(b.isHead) - Number(a.isHead) || compareNatural(a.shortName, b.shortName),
    );
  const rest = rows.filter((r) => !isPinned(r)).sort(byRecencyThenName);
  return [...pinned, ...rest];
}

function orderRemoteBranches(rows: readonly RefRow[]): RefRow[] {
  return [...rows].sort(byRecencyThenName);
}

/** The stack index (`stash@{0}` is newest), explicit so a filtered/reordered array cannot drift from the Pop/Drop
 *  addressing. */
function orderStashStack(entries: readonly StashEntry[]): StashEntry[] {
  return [...entries].sort((a, b) => a.index - b.index);
}

/** The expensive half of the fold (filter plus cross-tab counts): depends only on `(input, filter)`, so switching tab
 *  or "show more" does not re-filter every list on a repo with thousands of rows. */
export interface FilteredPicker {
  readonly counts: Readonly<Record<PickerTab, number>>;
  readonly local: readonly RefRow[];
  readonly remote: readonly RefRow[];
  readonly tags: readonly RefRow[];
  readonly stashStack: readonly StashEntry[];
  readonly worktrees: readonly WorktreeEntry[];
}

export function filterPickerInput(input: PickerInput, filter: string): FilteredPicker {
  const needle = filter.trim().toLowerCase();

  // Every tab's filtered set is computed, not only the active one: cross-tab counts need each tab's match count.
  const local = filterRefs(input.branches, filter);
  const remote = filterRefs(input.remoteBranches, filter);
  const tags = filterRefs(input.tags, filter);
  const stashStack = filterStashes(input.stashes, needle);
  const worktrees = filterWorktrees(input.worktrees, needle);

  const counts: Record<PickerTab, number> = {
    branches: local.length + remote.length,
    tags: tags.length,
    stashes: stashStack.length,
    worktrees: worktrees.length,
  };

  return { counts, local, remote, tags, stashStack, worktrees };
}

/** One tab's ordered, uncapped lists (every other tab's lists are empty — the body renders one
 *  tab). `RefsPopover.vue` caps each list with `useCappedList`. */
export interface OrderedPicker {
  readonly branchesLocal: readonly RefRow[];
  readonly branchesRemote: readonly RefRow[];
  readonly tags: readonly RefRow[];
  readonly stashStack: readonly StashEntry[];
  readonly worktrees: readonly WorktreeEntry[];
}

/** The cheap half: only orders the active tab's already-filtered rows — depends on
 *  `(filtered, tab)`, so a tab switch never touches the other tabs' lists. */
export function orderTab(filtered: FilteredPicker, tab: PickerTab): OrderedPicker {
  const base: OrderedPicker = {
    branchesLocal: [],
    branchesRemote: [],
    tags: [],
    stashStack: [],
    worktrees: [],
  };
  switch (tab) {
    case 'branches':
      return {
        ...base,
        branchesLocal: orderLocalBranches(filtered.local),
        branchesRemote: orderRemoteBranches(filtered.remote),
      };
    case 'tags':
      return { ...base, tags: sortTags(filtered.tags) };
    case 'stashes':
      return { ...base, stashStack: orderStashStack(filtered.stashStack) };
    case 'worktrees':
      return { ...base, worktrees: orderWorktrees(filtered.worktrees) };
  }
}

/** The visible rows in DOM order, for roving focus — shape chosen to feed
 *  `enabledNeighbour` directly. Takes the capped lists, since only rendered rows can take focus. */
export function pickerRowIds(
  tab: PickerTab,
  visible: OrderedPicker,
): { id: string; disabled: boolean }[] {
  const row = (id: string) => ({ id, disabled: false });
  switch (tab) {
    case 'branches':
      return [
        ...visible.branchesLocal.map((r) => row(`branch:${r.refname}`)),
        ...visible.branchesRemote.map((r) => row(`remote:${r.refname}`)),
      ];
    case 'tags':
      return visible.tags.map((r) => row(`tag:${r.refname}`));
    case 'stashes':
      return visible.stashStack.map((e) => row(`stash:${e.sha}`));
    case 'worktrees':
      return visible.worktrees.map((w) => row(`worktree:${w.path}`));
  }
}
