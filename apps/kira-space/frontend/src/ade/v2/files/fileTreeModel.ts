import type { FileStatusCode } from '@shared/domain/repo';
import type { StickyRowLike } from '@theme/stickyBand';
import { compareNatural } from '@workbench/behaviour/match';
import { markRaw } from 'vue';

// Flat path list to row model fold. No single-child directory compaction (VS Code's `a/b/c` collapsing): deliberately declined, it complicates the fold, the expand set and reveal for a cosmetic gain.
export interface FileNode {
  name: string;
  nameLower: string; // precomputed once, not on every filter-pass visit
  path: string; // repository-relative, '' only for the synthetic root
  isDir: boolean;
  children: FileNode[];
}

export function buildTree(paths: readonly string[]): FileNode[] {
  const root: FileNode = { name: '', nameLower: '', path: '', isDir: true, children: [] };
  const dirs = new Map<string, FileNode>([['', root]]);

  for (const p of paths) {
    const segments = p.split('/');
    let parent = root;
    let acc = '';
    for (let i = 0; i < segments.length - 1; i++) {
      acc = acc ? `${acc}/${segments[i]}` : segments[i];
      let node = dirs.get(acc);
      if (!node) {
        node = {
          name: segments[i],
          nameLower: segments[i].toLowerCase(),
          path: acc,
          isDir: true,
          children: [],
        };
        dirs.set(acc, node);
        parent.children.push(node);
      }
      parent = node;
    }
    const name = segments[segments.length - 1];
    parent.children.push({
      name,
      nameLower: name.toLowerCase(),
      path: p,
      isDir: false,
      children: [],
    });
  }

  sortChildren(root);
  // Replaced wholesale on every refresh (only `expanded`/`status` change live, in the files UI store); markRaw so assigning it into `state.tree` does not deep-proxy every node of a tree that can hold 200,000 entries.
  return markRaw(root.children);
}

// Directories before files, each collator-sorted case-insensitive.
function sortChildren(node: FileNode): void {
  node.children.sort((a, b) => {
    if (a.isDir !== b.isDir) return a.isDir ? -1 : 1;
    return compareNatural(a.name, b.name);
  });
  for (const child of node.children) if (child.isDir) sortChildren(child);
}

function subtreeMatches(node: FileNode, query: string): boolean {
  if (node.nameLower.includes(query)) return true;
  return node.isDir && node.children.some((c) => subtreeMatches(c, query));
}

export interface FileTreeRowVm extends StickyRowLike {
  key: string;
  name: string;
  path: string;
  isDir: boolean;
  status: FileStatusCode | undefined;
  matched: boolean;
}

export function flatten(
  nodes: readonly FileNode[],
  depth: number,
  expanded: ReadonlySet<string>,
  status: Readonly<Record<string, string>>,
  query: string,
  out: FileTreeRowVm[],
): void {
  for (const node of nodes) {
    const matched = query !== '' && node.nameLower.includes(query);
    // subtreeMatches is a full recursive walk: computed once for both the skip guard and the expand check.
    const dirMatches = query !== '' && node.isDir && subtreeMatches(node, query);
    if (query !== '' && !matched && !dirMatches) continue;
    // The search box force-expands matching ancestors.
    const isExpanded = node.isDir && (expanded.has(node.path) || dirMatches);
    out.push({
      key: node.path || '/',
      name: node.name,
      path: node.path,
      depth,
      hasChildren: node.isDir && node.children.length > 0,
      expanded: isExpanded,
      isDir: node.isDir,
      status: status[node.path] as FileStatusCode | undefined,
      matched,
    });
    if (node.isDir && isExpanded) flatten(node.children, depth + 1, expanded, status, query, out);
  }
}
