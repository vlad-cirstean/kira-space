import type { FileStatusCode } from '@shared/domain/repo';
import type { StickyRowLike } from '@theme/stickyBand';
import { compareNatural } from '@workbench/behaviour/match';
import { toRaw } from 'vue';
import type { TaskFileEntry, TaskFoundPaths } from '../wire';

export interface FileTreeRowVm extends StickyRowLike {
  key: string;
  name: string;
  path: string;
  isDir: boolean;
  status: FileStatusCode | undefined;
  matched: boolean;
}

type Status = Readonly<Record<string, string>>;
const NO_ENTRIES: readonly TaskFileEntry[] = [];

// Directories before files, each collator-sorted case-insensitive.
function byKind(a: { name: string; dir: boolean }, b: { name: string; dir: boolean }): number {
  if (a.dir !== b.dir) return a.dir ? -1 : 1;
  return compareNatural(a.name, b.name);
}

// Sorted once per listing array: an expand recomputes every open folder's rows, but only the
// newly loaded listing is a new array. Raw, so a 50k-entry walk skips the reactive proxy reads.
const sortedListings = new WeakMap<readonly TaskFileEntry[], readonly TaskFileEntry[]>();
function sortedListing(entries: readonly TaskFileEntry[]): readonly TaskFileEntry[] {
  const raw = toRaw(entries);
  let sorted = sortedListings.get(raw);
  if (!sorted) {
    sorted = [...raw].sort(byKind);
    sortedListings.set(raw, sorted);
  }
  return sorted;
}

/**
 * Lazy tree: rows of the root listing, and of each expanded folder whose listing has loaded.
 * `listings` is keyed by folder path, '' the root.
 */
export function dirRows(
  listings: Readonly<Record<string, readonly TaskFileEntry[] | undefined>>,
  expanded: ReadonlySet<string>,
  status: Status,
  out: FileTreeRowVm[],
  dir = '',
  depth = 0,
): void {
  for (const e of sortedListing(listings[dir] ?? NO_ENTRIES)) {
    const path = dir === '' ? e.name : `${dir}/${e.name}`;
    const open = e.dir && expanded.has(path);
    out.push({
      key: path,
      name: e.name,
      path,
      depth,
      hasChildren: e.dir,
      expanded: open,
      isDir: e.dir,
      status: status[path] as FileStatusCode | undefined,
      matched: false,
    });
    if (open) dirRows(listings, expanded, status, out, path, depth + 1);
  }
}

interface FoundNode {
  name: string;
  path: string;
  dir: boolean;
  children: FoundNode[];
}

const fold = (s: string) => s.normalize('NFC').toLowerCase();

/** Name-filter rows: each hit under its ancestors, all expanded. */
export function foundRows(
  found: TaskFoundPaths['paths'],
  status: Status,
  query: string,
  out: FileTreeRowVm[],
): void {
  const root: FoundNode = { name: '', path: '', dir: true, children: [] };
  const nodes = new Map<string, FoundNode>([['', root]]);
  for (const f of found) {
    const segments = f.path.split('/');
    let parent = root;
    let acc = '';
    for (let i = 0; i < segments.length; i++) {
      acc = acc ? `${acc}/${segments[i]}` : segments[i];
      const last = i === segments.length - 1;
      let node = nodes.get(acc);
      if (!node) {
        node = { name: segments[i], path: acc, dir: !last || f.dir, children: [] };
        nodes.set(acc, node);
        parent.children.push(node);
      }
      parent = node;
    }
  }
  const q = fold(query);
  const walk = (list: FoundNode[], depth: number): void => {
    for (const n of list.sort(byKind)) {
      out.push({
        key: n.path,
        name: n.name,
        path: n.path,
        depth,
        hasChildren: n.children.length > 0,
        expanded: n.children.length > 0,
        isDir: n.dir,
        status: status[n.path] as FileStatusCode | undefined,
        matched: fold(n.name).includes(q),
      });
      walk(n.children, depth + 1);
    }
  };
  walk(root.children, 0);
}
