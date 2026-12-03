/**
 * `RefsPopover.vue`'s tab fold: one filter box, a per-tab ordering/pin/cap pass, and the row-id
 * list the roving keyboard focus walks. Beside `refListModel.ts`/`stashListModel.ts` as the same
 * "pure fold out of the template" convention: no Vue, no bridge, so `pickerModel.spec.ts` exercises
 * it with plain fixtures. Reuses `refListModel.ts`'s `filterRefs`/`sortTags`/`capItems`/
 * `REF_LIST_SECTION_CAP` and owns the picker-specific ordering.
 *
 * Every list is capped (`REF_LIST_SECTION_CAP`), worktrees included (`WorktreeList.vue` takes the
 * same pre-capped `section` prop as `TagList.vue`).
 *
 * The one filter box scopes to the active tab: stash/worktree match the text their row renders as
 * its identity. Every tab's `counts` badge is a live match count once the query is non-empty,
 * computed with that tab's own field scope whichever tab is active, so typing on one tab hints a
 * match on another.
 *
 * Local branches rank HEAD, then worktree-checked-out rows, then `committerDate` descending (ties
 * by name). Remote branches and the global stash bucket rank by recency alone (neither can be the
 * current branch). Tags and the stash stack keep their order (a version sequence and a
 * stack-position addressing scheme). `capWithPins` never caps a pinned row out and never splits a
 * stack group mid-order; `capSteps` (from `RefsPopover.vue`) lets a caller raise one list's cap for
 * the current panel-open without touching others.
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

/** `WorktreeList.vue`'s own row identity text — `@kira/git-core`'s `worktreeLabel` (T1-24; also
 *  Space's `repo/state/worktrees.ts`), re-exported here so `WorktreeList.vue` need not import
 *  from two packages. */
export { worktreeLabel };

/** case-insensitive substring, not fuzzy — the same rule `filterRefs`/`filterFiles`
 *  already apply to this module family. `needle` is pre-trimmed/lowered by the caller once per
 *  call rather than per row. */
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

/** Shared comparator for every ref list ranked by recency: `committerDate` descending,
 *  ties by name — used for local branches' own unpinned tail and for remote branches outright
 *  (a remote-tracking ref can never be HEAD or `checkedOutIn`, so it never has a pin step). */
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

/** The stack's own index — `stash@{0}` is already newest, and the index is the addressing
 *  scheme Pop/Drop use — kept explicit rather than assumed, since a filtered/reordered array must
 *  not silently drift from it. */
function orderStashStack(entries: readonly StashEntry[]): StashEntry[] {
  return [...entries].sort((a, b) => a.index - b.index);
}

/** The expensive half of the fold (the filter, plus the cross-tab counts) — depends only on
 *  `(input, filter)`, never on `activeTab`/`capSteps`. Split out of `buildPickerModel` so
 *  clicking a different tab or "show more" (which only ever changes ordering/capping below) does
 *  not re-lowercase/re-filter every one of the lists on a repo with thousands of rows. */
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

  // The one box now scopes to each tab's own field — every tab's filtered set is computed
  // here (not only the active tab's) since cross-tab counts need every tab's match count on
  // every call.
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
