import type { NodeKind, TreeNode } from '@shared/domain/tree';
import type { TreeVisibility } from '@shared/domain/treeFilter';

// Two set lookups; every kind and every path is filterable.
export interface VisibilitySets {
  kinds: ReadonlySet<NodeKind>;
  paths: ReadonlySet<string>;
}

export function toSets(v: TreeVisibility): VisibilitySets {
  return { kinds: new Set(v.hiddenKinds), paths: new Set(v.hiddenPaths) };
}

// Filters apply in the renderer at render time over cached nodes; they never change what is fetched or cached. A hidden container hides its subtree: buildRows() recurses only into rendered rows, so its children need no entry in `paths`.
export function isVisible(node: TreeNode, sets: VisibilitySets): boolean {
  return !sets.kinds.has(node.kind) && !sets.paths.has(node.path);
}
