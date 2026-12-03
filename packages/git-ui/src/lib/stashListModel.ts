import type { StashEntry } from '@kira/git-ipc';
import { t } from '@theme/i18n';

/** TS literal of Go `gitops.AutoStashMessagePrefix`: a message prefix, not a wire field. */
const AUTO_STASH_PREFIX = 'auto-stash: ';

/** Git's reflog framing: `"WIP on <b>: "` (default push) or `"On <b>: "` (`-m`, auto-stash);
 * `stashLabel` strips it. */
export function stashLabel(entry: StashEntry): string {
  for (const prefix of ['WIP on ', 'On ']) {
    if (!entry.message.startsWith(prefix)) continue;
    const rest = entry.message.slice(prefix.length);
    const colonSpace = rest.indexOf(': ');
    if (colonSpace < 0) continue;
    // A label containing ": " round-trips: the FIRST occurrence is git's boundary (a refname never
    // contains it).
    return rest.slice(colonSpace + 2);
  }
  return entry.message;
}

/** Auto-stash marker, checked on the stripped label (a branch name could match the raw message); a
 * typed prefix only yields a cosmetic badge. */
export function isAutoStash(entry: StashEntry): boolean {
  return stashLabel(entry).startsWith(AUTO_STASH_PREFIX);
}

/** `undefined` when the origin is the current branch or absent: no chip. A detached `currentBranch`
 * matches nothing, so real origins show it. */
export function originLabel(
  entry: StashEntry,
  currentBranch: string | null | undefined,
): string | undefined {
  if (entry.branch === null) return undefined;
  if (entry.branch === currentBranch) return undefined;
  return entry.branch;
}

/** `"Apply"` for same-branch or origin-less entries, else `"Apply here (from <origin>)"`. */
export function applyMenuLabel(
  entry: StashEntry,
  currentBranch: string | null | undefined,
): string {
  const origin = originLabel(entry, currentBranch);
  return origin === undefined
    ? t('common.action.apply.label')
    : t('git.menu.stashApplyHere.label', { origin });
}
