/** Pure text for a row's accessible name; `CommitGrid.vue`'s `onRendered` sets it as the row's `aria-label` once per
 *  rendered row, so a screen reader does not assemble it from cell soup. */
import type { CommitRecord, DecorationRef } from '@kira/git-core';
import { t } from '@theme/i18n';
import { badgeSpecFor } from './refBadges.ts';

/** One decoration in words, reusing `badgeSpecFor`'s `text` so visible and announced names agree. Prefixed by kind: a
 *  bare "main" is ambiguous between branch and tag. */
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

/** A row's accessible name: "subject, author, relative date, refs". `dateText` is passed in to match the date column.
 *  A row without decorations omits the refs segment. */
export function composeRowLabel(commit: CommitRecord, dateText: string): string {
  const parts = [commit.subject, commit.author.name, dateText];
  if (commit.decoration.length > 0)
    parts.push(commit.decoration.map(describeDecoration).join(', '));
  return parts.join(', ');
}
