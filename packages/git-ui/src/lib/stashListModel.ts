/**
 * `StashList.vue`'s pure half, in `refListModel.ts`'s "no component touches this logic untested"
 * convention: plain functions over a `StashEntry` (and, for `originLabel`/`applyMenuLabel`, the
 * checked-out branch), no Vue, bridge or reactivity, so `stashListModel.spec.ts` uses plain fixtures.
 */
import type { StashEntry } from '@kira/git-ipc';
import { t } from '@theme/i18n';

/** `AutoStashMessagePrefix`'s own TS-side literal (`gitops.AutoStashMessagePrefix`, Go) — kept as
 *  a plain string constant rather than crossing the wire: the marker is a message PREFIX, not a
 *  field, and `isAutoStash`/`stashLabel` below are the only two readers. */
const AUTO_STASH_PREFIX = 'auto-stash: ';

/** git's reflog-subject framing: `"WIP on <b>: "` (the default push message) or `"On <b>: "` (an
 *  explicit `-m`, including the auto-stash message). `stashLabel` strips whichever prefix matched so
 *  the row shows the user's text, not git's framing. A message with neither prefix (a `stash
 *  store`-restored entry) passes through unchanged. */
export function stashLabel(entry: StashEntry): string {
  for (const prefix of ['WIP on ', 'On ']) {
    if (!entry.message.startsWith(prefix)) continue;
    const rest = entry.message.slice(prefix.length);
    const colonSpace = rest.indexOf(': ');
    if (colonSpace < 0) continue;
    // A label that itself contains ": " must round-trip whole — colonSpace is the FIRST
    // occurrence, which is exactly the boundary git's own subject line uses (the branch name
    // itself can never contain ": ", a git refname grammar guarantee), so everything after it,
    // including any further ": " the user typed, is the label.
    return rest.slice(colonSpace + 2);
  }
  return entry.message;
}

/** The auto-stash marker: an auto-stashed entry's message starts with `AutoStashMessagePrefix`
 *  after git's "On <branch>: " framing is stripped, so it is checked against the stripped label
 *  (`stashLabel`), not the raw message, where it could match a branch name by coincidence. A user
 *  could type it by hand; the only consequence is a cosmetic "auto" badge. */
export function isAutoStash(entry: StashEntry): boolean {
  return stashLabel(entry).startsWith(AUTO_STASH_PREFIX);
}

/** `undefined` when the entry's origin branch is the current branch, or it has none (a detached-HEAD
 *  stash, `entry.branch === null`): the row renders no chip. Otherwise the origin branch name,
 *  which makes the row visibly cross-branch. A detached `currentBranch` equals no real branch name,
 *  so every entry with a real origin renders its chip there, correctly. */
export function originLabel(
  entry: StashEntry,
  currentBranch: string | null | undefined,
): string | undefined {
  if (entry.branch === null) return undefined;
  if (entry.branch === currentBranch) return undefined;
  return entry.branch;
}

/** `"Apply"` for a same-branch (or origin-less) entry, `"Apply here (from `<origin>`)"` for a
 * cross-branch one — the row menu's own label, read directly by `buildStashMenu`
 *  rather than re-deriving `originLabel` a second time at the call site. */
export function applyMenuLabel(
  entry: StashEntry,
  currentBranch: string | null | undefined,
): string {
  const origin = originLabel(entry, currentBranch);
  return origin === undefined
    ? t('common.action.apply.label')
    : t('git.menu.stashApplyHere.label', { origin });
}
