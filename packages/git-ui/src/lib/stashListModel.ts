/** Pure half of `StashList.vue`: plain functions over `StashEntry` (and, for `originLabel`/`applyMenuLabel`, the
 *  checked-out branch); no Vue or bridge. */
import type { StashEntry } from '@kira/git-ipc';
import { t } from '@theme/i18n';

/** TS-side literal of `gitops.AutoStashMessagePrefix` (Go): a message prefix, not a field, so not on the wire. */
const AUTO_STASH_PREFIX = 'auto-stash: ';

/** Git's reflog framing: `"WIP on <b>: "` (default push) or `"On <b>: "` (explicit `-m`, including auto-stash).
 *  `stashLabel` strips the match; a message with neither passes through. */
export function stashLabel(entry: StashEntry): string {
  for (const prefix of ['WIP on ', 'On ']) {
    if (!entry.message.startsWith(prefix)) continue;
    const rest = entry.message.slice(prefix.length);
    const colonSpace = rest.indexOf(': ');
    if (colonSpace < 0) continue;
    // A label containing ": " round-trips: the FIRST occurrence is git's boundary (a refname never contains ": "), so
    // later ones belong to the label.
    return rest.slice(colonSpace + 2);
  }
  return entry.message;
}

/** Auto-stash marker, checked against the stripped label (not the raw message, where a branch name could match). A
 *  hand-typed prefix only yields a cosmetic "auto" badge. */
export function isAutoStash(entry: StashEntry): boolean {
  return stashLabel(entry).startsWith(AUTO_STASH_PREFIX);
}

/** `undefined` when the origin is the current branch or absent (detached-HEAD stash): no chip. Otherwise the origin
 *  name, making the row cross-branch. A detached `currentBranch` matches no branch, so real origins show the chip. */
export function originLabel(
  entry: StashEntry,
  currentBranch: string | null | undefined,
): string | undefined {
  if (entry.branch === null) return undefined;
  if (entry.branch === currentBranch) return undefined;
  return entry.branch;
}

/** `"Apply"` for same-branch or origin-less entries, `"Apply here (from <origin>)"` for cross-branch; read by
 *  `buildStashMenu`. */
export function applyMenuLabel(
  entry: StashEntry,
  currentBranch: string | null | undefined,
): string {
  const origin = originLabel(entry, currentBranch);
  return origin === undefined
    ? t('common.action.apply.label')
    : t('git.menu.stashApplyHere.label', { origin });
}
