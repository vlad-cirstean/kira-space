/**
 * An unmerged working-tree entry (status v2's `u` record).
 */
import type { FileStatusCode } from './status.ts';

export interface UnmergedStage {
  readonly mode: string;
  readonly objectId: string;
}

export interface UnmergedEntry {
  readonly kind: 'unmerged';
  readonly staged: FileStatusCode;
  readonly unstaged: FileStatusCode;
  readonly submodule: string;
  /** Stage 1 — the common ancestor. */
  readonly base: UnmergedStage;
  /** Stage 2 — our side. */
  readonly ours: UnmergedStage;
  /** Stage 3 — their side. */
  readonly theirs: UnmergedStage;
  readonly worktreeMode: string;
  readonly path: string;
}
