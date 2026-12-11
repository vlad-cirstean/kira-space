import type { ReviewFileStatus } from '@kira/git-ipc';
import type { FileTreeNode } from './fileTreeModel.ts';
import { reviewAttention } from './reviewAttention.ts';

export interface FolderReview {
  readonly state: boolean | 'indeterminate';
  readonly paths: readonly string[];
  readonly full: readonly string[];
  readonly notNone: readonly string[];
}

/** One post-order walk: each directory's files and tri-state (`true` all reviewed, `false` none or
 * partial; changed files count unreviewed). One accumulator per directory is filled by every
 * descendant file, so no per-level array spreads. */
export function buildFolderReview(
  tree: readonly FileTreeNode[],
  states: ReadonlyMap<string, ReviewFileStatus> | undefined,
): Map<string, FolderReview> {
  const map = new Map<string, FolderReview>();
  if (!states) return map;
  interface Acc {
    paths: string[];
    full: string[];
    notNone: string[];
  }
  const walk = (node: FileTreeNode, up: Acc[]): void => {
    if (node.kind === 'file') {
      const path = node.change.path;
      const attention = reviewAttention(states.get(path));
      for (const acc of up) {
        acc.paths.push(path);
        if (attention === 'reviewed') acc.full.push(path);
        if (attention === 'reviewed' || attention === 'partial') acc.notNone.push(path);
      }
      return;
    }
    const acc: Acc = { paths: [], full: [], notNone: [] };
    const chain = [...up, acc];
    for (const child of node.children) walk(child, chain);
    let state: FolderReview['state'] = 'indeterminate';
    if (acc.full.length === acc.paths.length) state = true;
    else if (acc.notNone.length === 0) state = false;
    map.set(node.path, { state, ...acc });
  };
  for (const node of tree) walk(node, []);
  return map;
}

export function folderToggle(folder: FolderReview): { paths: string[]; reviewed: boolean } {
  if (folder.state === true) return { paths: [...folder.notNone], reviewed: false };
  const full = new Set(folder.full);
  return { paths: folder.paths.filter((p) => !full.has(p)), reviewed: true };
}
