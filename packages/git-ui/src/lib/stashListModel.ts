/**
 * `StashList.vue`'s pure half, mirroring `refListModel.ts`'s own "no component
 * touches this logic un-tested" convention. Everything here is a plain function over a
 * `StashEntry` (and, for `originLabel`/`applyMenuLabel`, the currently checked-out branch) — no
 * Vue, no bridge, no reactivity, so `stashListModel.spec.ts` exercises it directly with plain
 * fixtures.
 */
import type { StashEntry } from '@kira/git-ipc';
import { t } from '@theme/i18n';

/** `AutoStashMessagePrefix`'s own TS-side literal (`gitops.AutoStashMessagePrefix`, Go) — kept as
 *  a plain string constant rather than crossing the wire: the marker is a message PREFIX, not a
 *  field, and `isAutoStash`/`stashLabel` below are the only two readers. */
const AUTO_STASH_PREFIX = 'auto-stash: ';

/** git's own reflog-subject framing: `"WIP on <b>: "` (the default push message) or
 *  `"On <b>: "` (an explicit `-m`, including the auto-stash message). `stashLabel` strips whichever prefix matched so the row shows the
 *  user's own text, not git's own framing — today `StashList.vue` renders the raw `message` field
 *  verbatim, which is why every manual stash reads `"On main: my label"` instead of
 *  `"my label"`. A message with NEITHER prefix (a `stash store`-restored entry)
 *  passes through unchanged — there is no framing to strip. */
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

/** The deliberate marker: an auto-stashed entry's message always starts with
 *  `AutoStashMessagePrefix` AFTER git's own "On &lt;branch&gt;: " framing is stripped — checked
 *  against the STRIPPED label (`stashLabel`), not the raw message, since the marker is meant to be
 *  the user-visible text's own prefix, not a coincidental substring of the branch name. A user
 *  could type this by hand; the only consequence is a cosmetic "auto" badge, never a behavior
 *  change — nothing in this app branches on it beyond this one badge predicate. */
export function isAutoStash(entry: StashEntry): boolean {
  return stashLabel(entry).startsWith(AUTO_STASH_PREFIX);
}

/** `undefined` when the entry's own origin branch IS the current branch (or the entry has no
 *  origin branch at all — a detached-HEAD stash, `entry.branch === null`) — the row then renders
 *  no chip, exactly matching today's un-chipped appearance for the common case. Otherwise the
 *  origin branch name, which is what turns the row into a visibly CROSS-branch one. A
 *  detached `currentBranch` (the checkout state carries no branch name at all) can never equal any
 *  real branch name, so every entry with a real origin renders its chip in that state — correct:
 *  there is no "same branch" to suppress it for. */
export function originLabel(
  entry: StashEntry,
  currentBranch: string | null | undefined,
): string | undefined {
  if (entry.branch === null) return undefined;
  if (entry.branch === currentBranch) return undefined;
  return entry.branch;
}

/** `"Apply"` for a same-branch (or origin-less) entry, `"Apply here (from `<origin>`)"` for a
 *  cross-branch one — the row menu's own label (D5), read directly by `buildStashMenu`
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
