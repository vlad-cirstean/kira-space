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

// Filters apply at render time over cached nodes, never changing what is fetched. A hidden
// container hides its subtree: buildRows() skips it.
export function isVisible(node: TreeNode, sets: VisibilitySets): boolean {
  return !sets.kinds.has(node.kind) && !sets.paths.has(node.path);
}
