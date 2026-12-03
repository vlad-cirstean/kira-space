/** Pure half of `TagList.vue`: filter, per-section sort, "N more" cap and per-row facts (`formatTrack`,
 *  remote-checkout label). Same split as `fileTreeModel.ts`. */
import type { RefRow, RefTrack } from '@kira/git-ipc';
import { t } from '@theme/i18n';
import { compareNatural, matchesQuery } from '@workbench/behaviour/match';

/** Reuses `filterFiles`'s rule: case-insensitive substring over the display name; empty or whitespace matches all. */
export function filterRefs(rows: readonly RefRow[], filter: string): RefRow[] {
  return rows.filter((row) => matchesQuery(row.shortName, filter));
}

function sortByName(rows: readonly RefRow[]): RefRow[] {
  return [...rows].sort((a, b) => compareNatural(a.shortName, b.shortName));
}

/** Tags sort `v10` after `v9` (`compareNatural` is numeric). */
export function sortTags(rows: readonly RefRow[]): RefRow[] {
  return sortByName(rows);
}

/** Picker "N more" cap, well under the file tree's 500-row page: beyond this users filter rather than scroll in a
 *  narrow panel. */
export const REF_LIST_SECTION_CAP = 50;

export interface RefListSection {
  readonly visible: readonly RefRow[];
  readonly hiddenCount: number;
}

/** The "N more" cap, generic so `StashList.vue` shares it over an already-ordered `StashEntry[]`. */
export function capItems<T>(
  items: readonly T[],
  cap: number = REF_LIST_SECTION_CAP,
): { readonly visible: readonly T[]; readonly hiddenCount: number } {
  if (items.length <= cap) return { visible: items, hiddenCount: 0 };
  return { visible: items.slice(0, cap), hiddenCount: items.length - cap };
}

/** Ahead/behind badge text, or `undefined` with no upstream or when up to date (shown only when non-zero). `"gone"`
 *  (upstream deleted) is its own case. */
export function formatTrack(track: RefTrack | 'gone' | undefined): string | undefined {
  if (track === undefined) return undefined;
  if (track === 'gone') return 'gone';
  const parts: string[] = [];
  if (track.ahead > 0) parts.push(`↑${track.ahead}`);
  if (track.behind > 0) parts.push(`↓${track.behind}`);
  return parts.length > 0 ? parts.join(' ') : undefined;
}

/** `origin/feature` -> `feature`: the local name a remote branch's tracking branch takes, for `remoteCheckoutLabel`
 *  and the checkout op's `branch` argument (mirrors `RepoService.runOp`'s `localNameForRemoteBranch`). */
export function localNameForRemoteBranch(remoteShortName: string): string {
  const slash = remoteShortName.indexOf('/');
  return slash === -1 ? remoteShortName : remoteShortName.slice(slash + 1);
}

/** Checking out a remote branch either switches to the same-named local branch or creates one tracking it; the label
 *  says which before the click. */
export function remoteCheckoutLabel(remoteRow: RefRow, branches: readonly RefRow[]): string {
  const localName = localNameForRemoteBranch(remoteRow.shortName);
  const hasLocal = branches.some((row) => row.shortName === localName);
  return hasLocal
    ? t('git.picker.switchTo.label', { name: localName })
    : t('git.picker.createTracking.label', { name: remoteRow.shortName });
}

/** `target` string for a remote branch row's checkout. `RepoService.resolveCheckoutTarget` looks in `branches` before
 *  `remoteBranches` (same-named local wins), so sending the remote name when a local exists would miss it and fall to
 *  tracking-creation; naming the local branch makes "Switch to ..." true. */
export function remoteCheckoutTarget(remoteRow: RefRow, branches: readonly RefRow[]): string {
  const localName = localNameForRemoteBranch(remoteRow.shortName);
  const hasLocal = branches.some((row) => row.shortName === localName);
  return hasLocal ? localName : remoteRow.shortName;
}
