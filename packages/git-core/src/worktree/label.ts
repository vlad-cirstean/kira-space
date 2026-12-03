import { shortSha } from '../lib/sha.ts';

/**
 * A structural, not imported, copy of `@kira/git-ipc`'s own `WorktreeEntry` shape (core and ipc
 * both depend on nothing, so neither imports the other) narrowed to the fields this label needs.
 */
export interface WorktreeLabelInput {
  readonly branch: string | null;
  readonly isDetached: boolean;
  readonly head: string | null;
  readonly isBare: boolean;
}

/** The row identity text `WorktreeList.vue`'s own picker row and Space's worktree switcher both
 *  render — shared so a filter pass matches exactly what the row shows. */
export function worktreeLabel(entry: WorktreeLabelInput): string {
  if (entry.branch) return entry.branch.replace(/^refs\/heads\//, '');
  if (entry.isDetached && entry.head) return `detached @ ${shortSha(entry.head)}`;
  return entry.isBare ? 'bare' : 'unknown';
}
