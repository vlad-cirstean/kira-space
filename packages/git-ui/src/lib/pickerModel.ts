/** Pure tab fold for `RefsPopover.vue`. Local branches rank HEAD, worktrees, then
 * `committerDate` descending; remotes and stashes by recency; pins are never capped out. */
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

export { worktreeLabel };

/** `needle` is pre-trimmed and lowered once by the caller. */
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

/** Used for local branches' unpinned tail and remote branches (never HEAD or
 * `checkedOutIn`). */
function byRecencyThenName(a: RefRow, b: RefRow): number {
  return b.committerDate - a.committerDate || compareNatural(a.shortName, b.shortName);
}

/** Pinned rows lead, so a cap over the ordered list never drops one. */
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

/** Explicit so a filtered or reordered array cannot drift from the Pop/Drop addressing
 * (`stash@{0}` is newest). */
function orderStashStack(entries: readonly StashEntry[]): StashEntry[] {
  return [...entries].sort((a, b) => a.index - b.index);
}

/** Depends only on `(input, filter)`, so a tab switch or "show more" does not re-filter
 * every list. */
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

/** Every other tab's lists are empty: the body renders one tab. `RefsPopover.vue` caps each
 * list with `useCappedList`. */
export interface OrderedPicker {
  readonly branchesLocal: readonly RefRow[];
  readonly branchesRemote: readonly RefRow[];
  readonly tags: readonly RefRow[];
  readonly stashStack: readonly StashEntry[];
  readonly worktrees: readonly WorktreeEntry[];
}

/** Depends on `(filtered, tab)`, so a tab switch never touches the other tabs' lists. */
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

/** Takes the capped lists, since only rendered rows can take focus. */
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
