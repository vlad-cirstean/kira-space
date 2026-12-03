/**
 * Pure text-composition for a row's accessible name, DOM-free and outside `CommitGrid.vue` so the
 * exact wording is unit-testable, as `refBadges.ts` splits `badgeSpecFor`/`planBadges` from its DOM
 * builders. `CommitGrid.vue`'s `onRendered` calls `composeRowLabel` once per rendered row and sets
 * it as that row's `aria-label`: the name must live on the row rather than be assembled by a screen
 * reader from the cell soup.
 */
import type { CommitRecord, DecorationRef } from '@kira/git-core';
import { t } from '@theme/i18n';
import { badgeSpecFor } from './refBadges.ts';

/** One decoration, in words — reuses `badgeSpecFor`'s own `text` (the same string a sighted user
 *  reads off the badge) so the visible and announced names of a ref can never disagree. Prefixed
 *  by its kind: a bare name ("main") read out of context is ambiguous between a branch and a tag
 *  in a way the badge's own shape/icon already disambiguates visually. */
function describeDecoration(ref: DecorationRef): string {
  const name = badgeSpecFor(ref).text;
  switch (ref.kind) {
    case 'branch':
      return ref.isHead
        ? t('git.grid.decoration.currentBranch.aria', { name })
        : t('git.grid.decoration.branch.aria', { name });
    case 'remoteBranch':
      return t('git.grid.decoration.remoteBranch.aria', { name });
    case 'tag':
      return t('git.grid.decoration.tag.aria', { name });
    case 'stash':
      return t('git.toolbar.stash.label');
    case 'head':
      return t('git.grid.decoration.head.aria');
  }
}

/**
 * A row's whole accessible name: "subject, author, relative date, refs". `dateText` is passed in so
 * the announced date matches whichever of relative/absolute the date column shows; this function has
 * no clock or format preference. A row with no decorations omits the refs segment rather than
 * reading "no refs" aloud for most commits.
 */
export function composeRowLabel(commit: CommitRecord, dateText: string): string {
  const parts = [commit.subject, commit.author.name, dateText];
  if (commit.decoration.length > 0)
    parts.push(commit.decoration.map(describeDecoration).join(', '));
  return parts.join(', ');
}
