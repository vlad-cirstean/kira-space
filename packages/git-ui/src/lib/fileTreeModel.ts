/** Pure half of FileTree.vue: no DOM, no Vue. */
import type { FileChange, FileChangeKind } from '@kira/git-ipc';
import { CHANGE_TONE, type ChangeKind, TONE_TEXT } from '@theme/lib/statusTone';
import { compareNatural, matchesQuery } from '@workbench/behaviour/match';

/** per-file status letter — the letter is always shown. */
export const STATUS_LETTERS: Readonly<Record<FileChangeKind, string>> = {
  added: 'A',
  modified: 'M',
  deleted: 'D',
  renamed: 'R',
  copied: 'C',
  typeChanged: 'T',
  unmerged: 'U',
};

const KIND_CHANGE: Readonly<Record<FileChangeKind, ChangeKind>> = {
  added: 'added',
  renamed: 'added',
  copied: 'added',
  modified: 'changed',
  typeChanged: 'changed',
  deleted: 'removed',
  unmerged: 'removed',
};

/** Unmerged is a conflict: error, same as removed. */
export const STATUS_COLOR_CLASS: Readonly<Record<FileChangeKind, string>> = Object.fromEntries(
  Object.entries(KIND_CHANGE).map(([k, v]) => [k, TONE_TEXT[CHANGE_TONE[v]]]),
) as Record<FileChangeKind, string>;

export interface FileTreeFileNode {
  readonly kind: 'file';
  readonly name: string;
  readonly path: string;
  readonly change: FileChange;
  /** Index into the original unfiltered `files`, what `DetailState.selectFile` takes, so a
   * filtered node opens the right diff. */
  readonly fileIndex: number;
}

export interface FileTreeDirNode {
  readonly kind: 'directory';
  /** A collapsed chain reads `src/main/java`, not `src`. */
  readonly name: string;
  /** Identity key for expand/collapse (`isExpanded(path)`), collapsed chains included. */
  readonly path: string;
  readonly children: readonly FileTreeNode[];
  readonly fileCount: number;
}

export type FileTreeNode = FileTreeFileNode | FileTreeDirNode;

interface IndexedFileChange {
  readonly change: FileChange;
  readonly fileIndex: number;
}

/** Case-insensitive substring over the full path, not fuzzy, not regex. An empty filter matches
 * everything, keeping original indexes. */
export function filterFiles(files: readonly FileChange[], filter: string): IndexedFileChange[] {
  return files
    .map((change, fileIndex) => ({ change, fileIndex }))
    .filter(({ change }) => matchesQuery(change.path, filter));
}

/** Alphabetical by full path, the order a fully expanded tree visits leaves, so toggling
 * tree/flat never reshuffles. */
export function buildFlatList(files: readonly IndexedFileChange[]): FileTreeFileNode[] {
  return [...files]
    .sort((a, b) => compareNatural(a.change.path, b.change.path))
    .map(({ change, fileIndex }) => ({
      kind: 'file',
      name: baseName(change.path),
      path: change.path,
      change,
      fileIndex,
    }));
}

function baseName(path: string): string {
  const slash = path.lastIndexOf('/');
  return slash === -1 ? path : path.slice(slash + 1);
}

interface DirBuilder {
  name: string;
  children: Map<string, DirBuilder>;
  files: FileTreeFileNode[];
}

function newDir(name: string): DirBuilder {
  return { name, children: new Map(), files: [] };
}

function insertFile(root: DirBuilder, file: FileTreeFileNode): void {
  const segments = file.path.split('/');
  const dirSegments = segments.slice(0, -1);
  let cursor = root;
  for (const segment of dirSegments) {
    let next = cursor.children.get(segment);
    if (!next) {
      next = newDir(segment);
      cursor.children.set(segment, next);
    }
    cursor = next;
  }
  cursor.files.push(file);
}

/** Children first; a directory with one directory child collapses into it. `pathPrefix` keeps a
 * collapsed name's full `path`. */
function finalize(builder: DirBuilder, pathPrefix: string): FileTreeNode[] {
  const childDirs = [...builder.children.values()]
    .map((child) => finalizeOne(child, joinPath(pathPrefix, child.name)))
    .sort((a, b) => compareNatural(a.name, b.name));
  const files = [...builder.files].sort((a, b) => compareNatural(a.name, b.name));
  return [...childDirs, ...files];
}

function joinPath(prefix: string, name: string): string {
  return prefix === '' ? name : `${prefix}/${name}`;
}

function finalizeOne(builder: DirBuilder, path: string): FileTreeDirNode {
  const children = finalize(builder, path);
  // No files of its own and one directory child: fold the child into this row.
  if (builder.files.length === 0 && children.length === 1) {
    const only = children[0];
    if (only && only.kind === 'directory') {
      return {
        kind: 'directory',
        name: `${builder.name}/${only.name}`,
        path: only.path,
        children: only.children,
        fileCount: only.fileCount,
      };
    }
  }
  let fileCount = 0;
  for (const child of children) {
    if (child.kind === 'file') {
      fileCount += 1;
    } else {
      fileCount += child.fileCount;
    }
  }
  return { kind: 'directory', name: builder.name, path, children, fileCount };
}

export function buildFileTree(files: readonly IndexedFileChange[]): FileTreeNode[] {
  const root = newDir('');
  for (const { change, fileIndex } of files) {
    insertFile(root, {
      kind: 'file',
      name: baseName(change.path),
      path: change.path,
      change,
      fileIndex,
    });
  }
  return finalize(root, '');
}

export type FileTreeRow =
  | {
      readonly kind: 'directory';
      readonly node: FileTreeDirNode;
      readonly depth: number;
      readonly expanded: boolean;
    }
  | { readonly kind: 'file'; readonly node: FileTreeFileNode; readonly depth: number };

/** `rows` is a shared accumulator: per-level spreads were O(n*depth) and overflow the stack past
 * ~65k. */
export function flattenTreeRows(
  nodes: readonly FileTreeNode[],
  isExpanded: (path: string) => boolean,
  depth = 0,
  rows: FileTreeRow[] = [],
): FileTreeRow[] {
  for (const node of nodes) {
    if (node.kind === 'file') {
      rows.push({ kind: 'file', node, depth });
    } else {
      const expanded = isExpanded(node.path);
      rows.push({ kind: 'directory', node, depth, expanded });
      if (expanded) flattenTreeRows(node.children, isExpanded, depth + 1, rows);
    }
  }
  return rows;
}

interface FilteredTree {
  readonly filter: string;
  readonly indexed: IndexedFileChange[];
  readonly tree: FileTreeNode[];
}

// Per files array, last filter: the tree view and the step order fold the same list, so one
// keystroke builds the tree once. A new array (changed list) misses by identity.
const filteredTrees = new WeakMap<readonly FileChange[], FilteredTree>();

export function filteredTree(files: readonly FileChange[], filter: string): FilteredTree {
  const hit = filteredTrees.get(files);
  if (hit?.filter === filter) return hit;
  const indexed = filterFiles(files, filter);
  const built = { filter, indexed, tree: buildFileTree(indexed) };
  filteredTrees.set(files, built);
  return built;
}

/** Filtered tree fully expanded in tree mode, the flat sort otherwise. */
export function orderedFilePaths(
  files: readonly FileChange[],
  filter: string,
  listMode: 'tree' | 'flat',
): string[] {
  const { indexed, tree } = filteredTree(files, filter);
  if (listMode === 'flat') return buildFlatList(indexed).map((node) => node.path);
  return flattenTreeRows(tree, () => true).flatMap((row) =>
    row.kind === 'file' ? [row.node.path] : [],
  );
}

export function adjacentInOrder(
  order: readonly string[],
  path: string,
  dir: 'next' | 'previous',
): string | null {
  const at = order.indexOf(path);
  return at === -1 ? null : (order[dir === 'next' ? at + 1 : at - 1] ?? null);
}

/** Render cap for the `capped` FileTree: 500 rows, then a "Show more" row. */
export const FILE_TREE_PAGE_SIZE = 500;

/** Common leading directory truncated, comparing directory segments only so filenames never fold
 * away. `undefined` unless a rename/copy. */
export function renameDisplay(change: FileChange): { from: string; to: string } | undefined {
  if (change.originalPath === undefined) return undefined;
  const fromSegments = change.originalPath.split('/');
  const toSegments = change.path.split('/');
  let shared = 0;
  while (
    shared < fromSegments.length - 1 &&
    shared < toSegments.length - 1 &&
    fromSegments[shared] === toSegments[shared]
  ) {
    shared++;
  }
  return {
    from: fromSegments.slice(shared).join('/'),
    to: toSegments.slice(shared).join('/'),
  };
}
