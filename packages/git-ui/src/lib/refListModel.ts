/** Pure half of `TagList.vue`: filter, sort, "N more" cap, per-row facts. */
import type { RefRow, RefTrack } from '@kira/git-ipc';
import { t } from '@theme/i18n';
import { compareNatural, matchesQuery } from '@workbench/behaviour/match';

/** Case-insensitive substring over the display name; blank matches all. */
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

/** "N more" cap; beyond it users filter. */
export const REF_LIST_SECTION_CAP = 50;

export interface RefListSection {
  readonly visible: readonly RefRow[];
  readonly hiddenCount: number;
}

/** "N more" cap, shared with `StashList.vue`. */
export function capItems<T>(
  items: readonly T[],
  cap: number = REF_LIST_SECTION_CAP,
): { readonly visible: readonly T[]; readonly hiddenCount: number } {
  if (items.length <= cap) return { visible: items, hiddenCount: 0 };
  return { visible: items.slice(0, cap), hiddenCount: items.length - cap };
}

/** Ahead/behind badge text; `undefined` with no upstream or up to date. `"gone"` is its own
 * case. */
export function formatTrack(track: RefTrack | 'gone' | undefined): string | undefined {
  if (track === undefined) return undefined;
  if (track === 'gone') return 'gone';
  const parts: string[] = [];
  if (track.ahead > 0) parts.push(`↑${track.ahead}`);
  if (track.behind > 0) parts.push(`↓${track.behind}`);
  return parts.length > 0 ? parts.join(' ') : undefined;
}

/** `origin/feature` becomes `feature`: the local name a tracking branch takes. */
export function localNameForRemoteBranch(remoteShortName: string): string {
  const slash = remoteShortName.indexOf('/');
  return slash === -1 ? remoteShortName : remoteShortName.slice(slash + 1);
}

/** Label says whether checkout switches to a local branch or creates a tracking one. */
export function remoteCheckoutLabel(remoteRow: RefRow, branches: readonly RefRow[]): string {
  const localName = localNameForRemoteBranch(remoteRow.shortName);
  const hasLocal = branches.some((row) => row.shortName === localName);
  return hasLocal
    ? t('git.picker.switchTo.label', { name: localName })
    : t('git.picker.createTracking.label', { name: remoteRow.shortName });
}

/** Checkout `target`. `resolveCheckoutTarget` prefers a same-named local, so naming the local
 * makes "Switch to ..." true. */
export function remoteCheckoutTarget(remoteRow: RefRow, branches: readonly RefRow[]): string {
  const localName = localNameForRemoteBranch(remoteRow.shortName);
  const hasLocal = branches.some((row) => row.shortName === localName);
  return hasLocal ? localName : remoteRow.shortName;
}
