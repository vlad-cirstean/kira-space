/** Pure half of `FileTree.vue`: folds a flat `readonly FileChange[]` into a directory tree, aggregates counts,
 *  collapses single-child chains, flattens and filters. No DOM, no Vue (see `refBadges.ts`). */
import type { FileChange, FileChangeKind } from '@kira/git-ipc';
import { CHANGE_TONE, type ChangeKind, TONE_TEXT } from '@theme/lib/statusTone';
import { compareNatural, matchesQuery } from '@workbench/behaviour/match';

/** per-file status letter — the letter is always shown (§6.1: no colour-only meaning). */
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

/** Text colour class per kind (§6.1: "the same colour as in the Explorer"), from CHANGE_TONE.
 *  Unmerged is a conflict: error, same as removed. */
export const STATUS_COLOR_CLASS: Readonly<Record<FileChangeKind, string>> = Object.fromEntries(
  Object.entries(KIND_CHANGE).map(([k, v]) => [k, TONE_TEXT[CHANGE_TONE[v]]]),
) as Record<FileChangeKind, string>;

export interface FileTreeFileNode {
  readonly kind: 'file';
  readonly name: string;
  readonly path: string;
  readonly change: FileChange;
  /** Index into the *original*, unfiltered `files` array `commit.detail` returned — what
   *  `DetailState.selectFile` takes, so a node found after filtering still opens the right diff. */
  readonly fileIndex: number;
}

export interface FileTreeDirNode {
  readonly kind: 'directory';
  /** The directory's own display name — a collapsed chain reads `src/main/java`, not `src`. */
  readonly name: string;
  /** Full path from the tree's root, `/`-joined, collapsed chains included. Identity key for expand/collapse
   *  (`isExpanded(path)`). */
  readonly path: string;
  readonly children: readonly FileTreeNode[];
  readonly fileCount: number;
}

export type FileTreeNode = FileTreeFileNode | FileTreeDirNode;

interface IndexedFileChange {
  readonly change: FileChange;
  readonly fileIndex: number;
}

/** "case-insensitive substring, not fuzzy, not regex" over the *full path*. An empty
 *  (or all-whitespace) filter matches everything, preserving each change's original index. */
export function filterFiles(files: readonly FileChange[], filter: string): IndexedFileChange[] {
  return files
    .map((change, fileIndex) => ({ change, fileIndex }))
    .filter(({ change }) => matchesQuery(change.path, filter));
}

/** Flat-mode order: alphabetical by full path, the order a fully expanded tree visits leaves, so toggling tree/flat
 *  never reshuffles. */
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

/** A directory node under construction — mutable only while folding, never exposed. */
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

/** Folds one `DirBuilder` into its immutable form: children first (chains collapse bottom-up), then a directory
 *  collapses into its one child iff it has exactly one child and that is a directory (`src/main/java/` is one row,
 *  like VS Code). `pathPrefix` is passed down so a collapsed name keeps the right `path`. */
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
  // Collapse: this directory has no files of its own and exactly one child, which is itself a
  // directory — fold that child's name/path/children straight into this row instead of nesting.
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

/** Folds a flat, filtered file list into the tree: directories aggregate descendant file counts and single-child
 *  directory chains collapse into one row. */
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

/** Walks the tree respecting `isExpanded`, producing the flat rows the renderer paints and arrow navigation steps
 *  through; a collapsed directory's descendants are absent from both. */
// `rows` is an accumulator every level pushes into: a per-level sub-array spread was O(n*depth) and a spread past
// ~65k elements throws `RangeError`.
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

/** Review file paths in the order the list shows them: the filtered tree fully expanded in tree
 *  mode, the flat sort otherwise. */
export function orderedFilePaths(
  files: readonly FileChange[],
  filter: string,
  listMode: 'tree' | 'flat',
): string[] {
  const indexed = filterFiles(files, filter);
  if (listMode === 'flat') return buildFlatList(indexed).map((node) => node.path);
  return flattenTreeRows(buildFileTree(indexed), () => true).flatMap((row) =>
    row.kind === 'file' ? [row.node.path] : [],
  );
}

/** The path after/before `path` in `order`, or null at an end or when unlisted. */
export function adjacentInOrder(
  order: readonly string[],
  path: string,
  dir: 'next' | 'previous',
): string | null {
  const at = order.indexOf(path);
  return at === -1 ? null : (order[dir === 'next' ? at + 1 : at - 1] ?? null);
}

/** Render cap page for the `capped` FileTree (an unbounded parent): 500 rows, then a "Show more" row. */
export const FILE_TREE_PAGE_SIZE = 500;

/** `originalPath -> path` with the common leading directory truncated, comparing directory segments only so filenames
 *  never fold away. `undefined` for anything but a rename/copy. */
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
