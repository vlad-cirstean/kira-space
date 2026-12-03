// Row model of the virtualized document list: memoized parse per row, per-path expansion set, exact
// row height. `rowsVersion` is the one reactive surface: `reactive()` would Proxy every node of
// every page document.

import { formatBytes } from '@workbench/behaviour/format';
import { registerTabRuntimeCleanup } from '@workbench/state/tabRuntime';
import { defineStore } from 'pinia';
import { reactive } from 'vue';
import { type BsonType, type DocNode, parseDocument, parseIdLabel } from './ejson';

// Registered by the scope's owner: views/console/ may not import views/documents/page.ts
// (biome.json).
type RowSource = (
  row: number,
) => { id: string; body: string; isTruncated?: boolean; bodyByteLength: number } | null;

export interface DocumentRowView {
  index: number;
  /** The raw EJSON id text — the mutation key, unchanged. */
  id: string;
  /** parseIdLabel().text — what the head shows and Copy _id copies. */
  idLabel: string;
  idType: BsonType;
  /** '7 fields' badge. */
  fieldCount: number;
  byteLabel: string;
  isTruncated: boolean;
  /** null means raw-text fallback. */
  root: DocNode | null;
}

export interface DocLine {
  node: DocNode;
  depth: number;
  expandable: boolean;
  expanded: boolean;
}

interface Parsed {
  root: DocNode | null;
  idLabel: string;
  idType: BsonType;
  byteLabel: string;
}

interface TabRows {
  parseCache: Map<number, Parsed>;
  /**
   * Paths toggled from the scope's default: opened when it is closed by default, closed when it
   * opens by default.
   */
  expandedPaths: Map<number, Set<string>>;
  // One integer per expanded row, not a DocNode tree: deriving it from `parseCache` re-parsed
  // documents after `pruneRows`. Invalidated by toggle, reset and drop; `null` caches "raw
  // fallback".
  lineCounts: Map<number, number | null>;
  /**
   * Changes on every reset: an off-thread result carries its requested generation and is dropped on
   * mismatch.
   */
  generation: number;
  /** Sum and count of non-null `lineCounts`, for `knownRowHeight`'s estimate of uncounted rows. */
  knownSum: number;
  knownCount: number;
}

const HEAD_H = 26; // --kira-h-md
const LINE_H = 18; // --kira-h-xs
const BODY_PADDING_V = 8; // top + bottom of DocumentTree.vue's body padding
const EDITING_H = 220; // the fixed editor panel height
const ESTIMATE_LINES = 8; // an expanded row's line count before any row on the page is counted

function countNodes(node: DocNode): number {
  let n = 1;
  for (const child of node.children) n += countNodes(child);
  return n;
}

export const useDocumentRowsStore = defineStore('documentRows', () => {
  const rowSources = new Map<string, RowSource>();
  const tabRows = new Map<string, TabRows>();
  /** Scopes whose documents open fully expanded (proof window). */
  const openScopes = new Set<string>();
  let nextGeneration = 0;

  /** The only reactive thing here: bumped on every parse-cache or expansion change. */
  const rowsVersion = reactive({ n: 0 });

  /**
   * Bumped when line counts are added. Separate from `rowsVersion` so a count fill does not re-run
   * every tree's visible lines.
   */
  const lineCountsVersion = reactive({ n: 0 });

  /**
   * Where `scope`'s rows come from, registered per mount: a document tab or a console result set.
   */
  function registerDocumentRows(
    scope: string,
    source: RowSource,
    opts?: { openNested?: boolean },
  ): void {
    rowSources.set(scope, source);
    if (opts?.openNested) openScopes.add(scope);
  }

  function unregisterDocumentRows(scope: string): void {
    rowSources.delete(scope);
    openScopes.delete(scope);
  }

  function documentRow(
    tabId: string,
    row: number,
  ): { id: string; body: string; isTruncated: boolean; bodyByteLength: number } | null {
    const result = rowSources.get(tabId)?.(row);
    return result
      ? {
          id: result.id,
          body: result.body,
          isTruncated: result.isTruncated ?? false,
          bodyByteLength: result.bodyByteLength,
        }
      : null;
  }

  function ensureTabRows(tabId: string): TabRows {
    let entry = tabRows.get(tabId);
    if (!entry) {
      entry = {
        parseCache: new Map(),
        expandedPaths: new Map(),
        lineCounts: new Map(),
        generation: ++nextGeneration,
        knownSum: 0,
        knownCount: 0,
      };
      tabRows.set(tabId, entry);
    }
    return entry;
  }

  function recordLineCount(entry: TabRows, row: number, lines: number | null): void {
    entry.lineCounts.set(row, lines);
    if (lines !== null) {
      entry.knownSum += lines;
      entry.knownCount++;
    }
  }

  function parseRow(tabId: string, row: number): Parsed | null {
    const doc = documentRow(tabId, row);
    if (!doc) return null;
    const entry = ensureTabRows(tabId);
    const cached = entry.parseCache.get(row);
    if (cached) return cached;
    const idLabel = parseIdLabel(doc.id);
    const parsed: Parsed = {
      root: parseDocument(doc.body),
      idLabel: idLabel.text,
      idType: idLabel.bsonType,
      byteLabel: formatBytes(doc.bodyByteLength),
    };
    entry.parseCache.set(row, parsed);
    return parsed;
  }

  function rowView(tabId: string, row: number): DocumentRowView | null {
    const doc = documentRow(tabId, row);
    const parsed = parseRow(tabId, row);
    if (!doc || !parsed) return null;
    return {
      index: row,
      id: doc.id,
      idLabel: parsed.idLabel,
      idType: parsed.idType,
      fieldCount: parsed.root ? parsed.root.children.length : 0,
      byteLabel: parsed.byteLabel,
      isTruncated: doc.isTruncated,
      root: parsed.root,
    };
  }

  function expandedPathsFor(tabId: string, row: number): Set<string> {
    const entry = ensureTabRows(tabId);
    let set = entry.expandedPaths.get(row);
    if (!set) {
      set = new Set();
      entry.expandedPaths.set(row, set);
    }
    return set;
  }

  function isPathExpanded(tabId: string, row: number, path: string): boolean {
    return openScopes.has(tabId) !== expandedPathsFor(tabId, row).has(path);
  }

  function togglePath(tabId: string, row: number, path: string): void {
    const set = expandedPathsFor(tabId, row);
    if (set.has(path)) set.delete(path);
    else set.add(path);
    const entry = ensureTabRows(tabId);
    const old = entry.lineCounts.get(row);
    if (typeof old === 'number') {
      entry.knownSum -= old;
      entry.knownCount--;
    }
    entry.lineCounts.delete(row);
    rowsVersion.n++;
  }

  function walk(tabId: string, row: number, node: DocNode, depth: number, out: DocLine[]): void {
    for (const child of node.children) {
      const expandable = child.kind !== 'scalar';
      const expanded = expandable && isPathExpanded(tabId, row, child.path);
      out.push({ node: child, depth, expandable, expanded });
      if (expanded) walk(tabId, row, child, depth + 1, out);
    }
  }

  function visibleLines(tabId: string, row: number): readonly DocLine[] {
    const parsed = parseRow(tabId, row);
    if (!parsed?.root) return [];
    const out: DocLine[] = [];
    walk(tabId, row, parsed.root, 0, out);
    return out;
  }

  function resetRows(tabId: string): void {
    const entry = tabRows.get(tabId);
    if (entry) {
      entry.parseCache.clear();
      entry.expandedPaths.clear();
      entry.lineCounts.clear();
      entry.knownSum = 0;
      entry.knownCount = 0;
      entry.generation = ++nextGeneration;
    }
    rowsVersion.n++;
  }

  /**
   * Prunes `parseCache` to the visible window. `expandedPaths` is pruned only for rows with an
   * empty set. `lineCounts` is never pruned: `rowHeight` needs every row's.
   */
  function pruneRows(scope: string, start: number, end: number): void {
    const entry = tabRows.get(scope);
    if (!entry) return;
    for (const row of entry.parseCache.keys()) {
      if (row < start || row >= end) entry.parseCache.delete(row);
    }
    for (const [row, paths] of entry.expandedPaths) {
      if ((row < start || row >= end) && paths.size === 0) entry.expandedPaths.delete(row);
    }
  }

  /**
   * Releases everything for a scope no key can match again; unlike `resetRows`, it never returns.
   * console/state.ts drops console result scopes.
   */
  function dropRows(scope: string): void {
    tabRows.delete(scope);
    openScopes.delete(scope);
    rowsVersion.n++;
  }

  registerTabRuntimeCleanup(dropRows);

  /**
   * Playwright-only (`window.__kiraRetention`): `parseCache` rows and total cached `DocNode`s,
   * which `totalRetainedBytes()` cannot see.
   */
  function retentionSnapshot(): {
    tabScopes: number;
    parseCacheRows: number;
    docNodeCount: number;
  } {
    let parseCacheRows = 0;
    let docNodeCount = 0;
    for (const entry of tabRows.values()) {
      parseCacheRows += entry.parseCache.size;
      for (const parsed of entry.parseCache.values()) {
        if (parsed.root) docNodeCount += countNodes(parsed.root);
      }
    }
    return { tabScopes: tabRows.size, parseCacheRows, docNodeCount };
  }

  /**
   * Exact pixel height of row `i`. `isExpanded` is caller-supplied (state.ts and this module would
   * otherwise import each other). Collapsed unedited rows return `HEAD_H` unparsed.
   */
  function rowHeight(
    tabId: string,
    row: number,
    editingRow: number | null,
    isExpanded: boolean,
    hasSearchPreview = false,
  ): number {
    if (row === editingRow) return HEAD_H + EDITING_H;
    if (!isExpanded) return hasSearchPreview ? HEAD_H + LINE_H : HEAD_H;
    const entry = ensureTabRows(tabId);
    let lines = entry.lineCounts.get(row);
    if (lines === undefined) {
      const parsed = parseRow(tabId, row);
      lines = parsed?.root ? visibleLines(tabId, row).length : null;
      recordLineCount(entry, row, lines);
    }
    if (lines === null) return HEAD_H + EDITING_H;
    return HEAD_H + lines * LINE_H + BODY_PADDING_V;
  }

  /**
   * `rowHeight` for a page: an uncounted expanded row gets the mean of counted rows, not a decode
   * and parse.
   */
  function knownRowHeight(
    tabId: string,
    row: number,
    editingRow: number | null,
    isExpanded: boolean,
    hasSearchPreview = false,
  ): number {
    if (row === editingRow) return HEAD_H + EDITING_H;
    if (!isExpanded) return hasSearchPreview ? HEAD_H + LINE_H : HEAD_H;
    const entry = ensureTabRows(tabId);
    const lines = entry.lineCounts.get(row);
    if (lines === null) return HEAD_H + EDITING_H;
    const count =
      lines ??
      (entry.knownCount > 0 ? Math.round(entry.knownSum / entry.knownCount) : ESTIMATE_LINES);
    return HEAD_H + count * LINE_H + BODY_PADDING_V;
  }

  function fillLineCounts(tabId: string, rows: Iterable<number>): void {
    const entry = ensureTabRows(tabId);
    let added = false;
    for (const row of rows) {
      if (entry.lineCounts.has(row)) continue;
      const parsed = parseRow(tabId, row);
      recordLineCount(entry, row, parsed?.root ? visibleLines(tabId, row).length : null);
      added = true;
    }
    if (added) lineCountsVersion.n++;
  }

  function generationOf(tabId: string): number {
    return ensureTabRows(tabId).generation;
  }

  /**
   * Fills line counts from the worker for rows from `from` on (`-1` is the raw-fallback `null`).
   * Counted or nested-expanded rows keep their answer; no-op if the page or scope is gone.
   */
  function primeLineCounts(
    tabId: string,
    generation: number,
    from: number,
    counts: Int32Array,
  ): void {
    const entry = tabRows.get(tabId);
    if (!entry || entry.generation !== generation || openScopes.has(tabId)) return;
    let added = false;
    for (let i = 0; i < counts.length; i++) {
      const row = from + i;
      if (entry.lineCounts.has(row)) continue;
      if ((entry.expandedPaths.get(row)?.size ?? 0) > 0) continue;
      recordLineCount(entry, row, counts[i] < 0 ? null : counts[i]);
      added = true;
    }
    if (added) lineCountsVersion.n++;
  }

  return {
    rowsVersion,
    lineCountsVersion,
    registerDocumentRows,
    unregisterDocumentRows,
    rowView,
    togglePath,
    visibleLines,
    resetRows,
    pruneRows,
    dropRows,
    retentionSnapshot,
    rowHeight,
    knownRowHeight,
    fillLineCounts,
    generationOf,
    primeLineCounts,
  };
});
