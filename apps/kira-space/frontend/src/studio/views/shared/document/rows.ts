// The row model the virtualized document list reads: one memoized parse per page row, the per-path
// expansion set, and the exact row height. Plain Maps/Sets keyed by row and path, never reactive, with
// `rowsVersion` as the one reactive surface (like documents/page.ts's `pageVersion`): a `reactive()` tree
// would Proxy every node of every document on the page, which is the frame budget this protects.

import { formatBytes } from '@workbench/behaviour/format';
import { registerTabRuntimeCleanup } from '@workbench/state/tabRuntime';
import { defineStore } from 'pinia';
import { reactive } from 'vue';
import { type BsonType, type DocNode, parseDocument, parseIdLabel } from './ejson';

// A registered source replaces a direct `documentRow` import from views/documents/page.ts, which
// views/console/ may not make (biome.json's views/<kind>/* rule). The view owning a scope (a document
// tab id, or a console result key) registers where its rows come from, and every function below calls the
// same-shaped local `documentRow()`.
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
  /** null => raw-text fallback. */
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
  /** Paths toggled from the scope's default: opened when the scope is closed by default, closed
   *  when it opens nested fields by default. */
  expandedPaths: Map<number, Set<string>>;
  // `rowHeight` for an expanded row is one integer (the visible-line count), a few bytes against a whole
  // DocNode tree in `parseCache`. Deriving it from `parseCache`/`visibleLines` each call meant `pruneRows`
  // evicting parseCache outside the window made every rowHeights recompute after a scroll re-parse every
  // expanded document. `lineCounts` is not touched by `pruneRows`; it is invalidated only where the count
  // can change: `togglePath` (this row's expansion set) and a full `resetRows`/`dropRows` (page or scope
  // gone). `null` caches the "no root, raw fallback" case so an unparseable document is not re-parsed per call.
  lineCounts: Map<number, number | null>;
  /** Changes on every reset, never reused by a recreated entry: an off-thread result carries the
   *  generation it was requested for and is dropped when it no longer matches. */
  generation: number;
  /** Sum and count of the non-null `lineCounts`, for the estimate `knownRowHeight` gives rows
   *  nothing has counted yet. */
  knownSum: number;
  knownCount: number;
}

const HEAD_H = 26; // --kira-h-md
const LINE_H = 18; // --kira-h-xs, OperationsPanel's own row height
const BODY_PADDING_V = 8; // --kira-s-2 top + bottom, DocumentTree.vue's own body padding
const EDITING_H = 220; // the fixed editor panel height (unchanged from the pre-P27 row)
const ESTIMATE_LINES = 8; // an expanded row's line count before any row on the page is counted

function countNodes(node: DocNode): number {
  let n = 1;
  for (const child of node.children) n += countNodes(child);
  return n;
}

export const useDocumentRowsStore = defineStore('documentRows', () => {
  const rowSources = new Map<string, RowSource>();
  const tabRows = new Map<string, TabRows>();
  /** Scopes whose documents open with every nested field expanded (proof window). */
  const openScopes = new Set<string>();
  let nextGeneration = 0;

  /** The only reactive thing in this module — bumped on every parse-cache/expansion-set change. */
  const rowsVersion = reactive({ n: 0 });

  /** Bumped when line counts are added (window fill, worker prime). Separate from `rowsVersion` so
   *  a count fill does not re-run every mounted tree's visible lines. */
  const lineCountsVersion = reactive({ n: 0 });

  /** Where `scope`'s rows come from: a document tab registers documents/page.ts's `documentRow` on mount
   *  and unregisters on unmount; a console result set does the same with console/resultPages.ts's. */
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
      // `bodyByteLength` comes from the wire's chunk offsets (see `RowSource`), avoiding a re-encode of `doc.body` to UTF-8 for its length.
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
    // This row's visible-line count just changed: the one cached answer that must not survive this call.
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

  /**
   * Ascending, flattened, exactly what the expanded body renders: the first layer always, plus the
   * descendants of every path in the expansion set. `depth` drives the indent.
   */
  function visibleLines(tabId: string, row: number): readonly DocLine[] {
    const parsed = parseRow(tabId, row);
    if (!parsed?.root) return [];
    const out: DocLine[] = [];
    walk(tabId, row, parsed.root, 0, out);
    return out;
  }

  /** Called from `state.ts`'s `load()` after `setPage` — a new page has new rows; every parse and
   *  every path is stale. */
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

  /** Prunes `parseCache` to the visible window (widened by VirtualList's overscan, already in the caller's
   *  `start`/`end` from `DocumentView.vue`'s `onVisibleRange`). The O(rowCount) parse a page's initial load
   *  needs (VirtualList's exact-height math wants every expanded row's line count, and every document
   *  defaults to expanded) is not retained once the window moves on.
   *
   *  `expandedPaths` is pruned only for a row whose set is empty: a row with a nested field drilled into keeps
   *  its expansion memory regardless of scroll position. `lineCounts` is never pruned: `rowHeight` needs it
   *  for every row on the page, at a few bytes/row against a whole `DocNode` tree. */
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

  /** Releases everything held for one scope: a closed document tab, or a closed console result set whose
   *  key nothing can match again (`nextSeq` in state.ts). Unlike `resetRows`, which keeps the entry because
   *  the scope is about to hold a new page, `dropRows` is for a scope never coming back. Registered as a
   *  tab-runtime cleanup (a document tab's scope is its tab id, covered by `state/tabRuntime.ts`); console
   *  result scopes are dropped explicitly by console/state.ts, since a result set's lifetime is shorter than its tab's. */
  function dropRows(scope: string): void {
    tabRows.delete(scope);
    openScopes.delete(scope);
    rowsVersion.n++;
  }

  registerTabRuntimeCleanup(dropRows);

  /** Playwright-only (main.ts's `window.__kiraRetention`): `parseCache`'s row count and the total `DocNode`
   *  count across cached trees, neither visible to `totalRetainedBytes()` (the page store's `byteSize` sum). */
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
   * The exact pixel height of row `i`, with no measurement: a head plus, when expanded, one line per visible
   * node; or the fixed editor height while this row is being edited or fell back to raw text (an
   * arbitrarily wrapped `<pre>` is not exactly measurable either, so it gets the same fixed allowance).
   *
   * `isExpanded` is caller-supplied (state.ts's `isDocumentExpanded`): this module and state.ts would
   * otherwise import each other (documents/page.ts already does, for `resetRows`), and one circular edge is
   * enough. `hasSearchPreview` is a caller-supplied flag too (DocumentView.vue's documents/search.ts-derived
   * state), adding one line for the collapsed row's `<mark>`-highlighted preview.
   *
   * `editingRow` is a page-row index, not a document id: the caller knows which row it started editing, so
   * this never decodes an id just to ask "is this the one being edited". With `isExpanded`, a collapsed,
   * unedited, non-preview row (the common case outside the rendered window) returns `HEAD_H` with no
   * `documentRow` or `parseRow` call.
   *
   * An expanded row's line count is read from `lineCounts` first (set the first time the row is asked about
   * after its expansion set changed, kept across `pruneRows` unlike `parseCache`), so toggling one row or
   * scrolling does not re-parse every other expanded document.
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
   * `rowHeight` for a caller covering a whole page: an expanded row nothing has counted gets the running
   * mean of counted rows instead of a decode and parse, so cost is bounded by what the caller fills
   * (`fillLineCounts` for the window, `primeLineCounts` for the page).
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

  /** Counts `rows` (the rendered window) exactly, on this thread; rows already counted are skipped. */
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

  /** The generation a `primeLineCounts` request must carry for the page `tabId` holds now. */
  function generationOf(tabId: string): number {
    return ensureTabRows(tabId).generation;
  }

  /**
   * Fills line counts from the worker for rows from `from` on (`-1` is the raw-fallback `null`), one batch
   * of the page at a time. A row already counted, or with nested paths expanded, keeps its answer: the
   * worker counts the first layer only, so an open-nested scope is skipped (exact `fillLineCounts` and the
   * running mean cover it). No-op when the page was replaced or the scope dropped since the request.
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
