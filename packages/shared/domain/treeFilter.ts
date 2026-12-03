import { z } from 'zod';
import { nodeKindSchema } from './tree';

// The tree's persisted filter is a set of exclusions, not a rule list.
export const treeVisibilitySchema = /*#__PURE__*/ z.object({
  hiddenKinds: /*#__PURE__*/ z.array(nodeKindSchema),
  /** Encoded node paths, relative to the connection — the same strings `TreeNode.path` and
   *  `rowKey()` already use. */
  hiddenPaths: /*#__PURE__*/ z.array(z.string()),
});
export type TreeVisibility = z.infer<typeof treeVisibilitySchema>;

export const EMPTY_VISIBILITY: TreeVisibility = { hiddenKinds: [], hiddenPaths: [] };
