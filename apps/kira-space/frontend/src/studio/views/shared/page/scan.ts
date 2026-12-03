import { cellText, isNull, type TabularPage, type TextColumnChunk } from '@shared/protocol/page';
import { compileSearchPattern } from '../../../editor/searchPattern';
import { visibleRowsOf } from './visibleRows';

// Shared rAF-chunked driver for the per-view searches (grid, documents, keyvalue, console); each
// supplies only its per-row scan body. stream/search.ts is a different, simpler scanner (one
// case-insensitive substring match over five fixed columns, no toggles) and does not use this.

export interface SearchQuery {
  text: string;
  matchCase: boolean;
  wholeWord: boolean;
  regex: boolean;
}

interface ScanResult<M> {
  matches: M[];
  /** True, uncapped count: `matches.length` until `MAX_SCAN_MATCHES`, then `MAX_SCAN_MATCHES`. */
  found: number;
  /** Ascending rows with at least one match, uncapped by `MAX_SCAN_MATCHES` — filter mode shows
   *  every matching row even when `matches` was truncated. */
  matchedRows: number[];
}

export interface SearchHandle<M> {
  cancel(): void;
  done: Promise<ScanResult<M>>;
}

const CHUNK_ROWS = 2000;

// CHUNK_ROWS budgets by row count, but frame cost is CHUNK_ROWS x columns: a 60-column table did
// 120 000 decode+regex pairs per rAF callback, far past the 8-12 ms scroll frame budget.
// chunkRowsForColumns turns it into a cell budget; Math.min keeps it at or under CHUNK_ROWS.
const CELL_BUDGET_PER_FRAME = CHUNK_ROWS * 2; // unaffected columnCount<=2, e.g. keyValueRowScanner
export function chunkRowsForColumns(columnCount: number): number {
  if (columnCount <= 0) return CHUNK_ROWS;
  return Math.min(CHUNK_ROWS, Math.max(1, Math.ceil(CELL_BUDGET_PER_FRAME / columnCount)));
}

// ~101 B retained per match: 38.8 MB at 400 000, 96.2 MB at a million, held until the find clears
// or the tab closes. 50 000 (~5 MB) is far past what a person navigates.
const MAX_SCAN_MATCHES = 50_000;

/** Compiles a query via editor/searchPattern.ts so the request/response find bar's toggles mean
 *  the same. Throws SyntaxError synchronously for an invalid regex, before any scan starts. */
function compilePattern(q: SearchQuery): RegExp {
  return compileSearchPattern(q.text, q);
}

// A nested quantifier (`(a+)+$`) backtracks catastrophically on one long cell. Chunking bounds rows
// between frames, not one in-flight `exec`, so the main thread blocks and Stop cannot run. A full
// fix needs a worker with a per-scan timeout; capping text per cell in regex mode bounds the worst
// case. Literal and whole-word queries compile to escapeRegExp output, so only regex mode applies it.
export const REGEX_SCAN_TEXT_CAP = 10_000;

/** REGEX_SCAN_TEXT_CAP for a regex query, none for literal/whole-word. */
export function regexTextCap(q: SearchQuery): number | undefined {
  return q.regex ? REGEX_SCAN_TEXT_CAP : undefined;
}

/** The {row, col, start, end} match every cell-addressed scanner builds. */
export function cellMatch<C>(
  row: number,
  col: C,
  start: number,
  end: number,
): { row: number; col: C; start: number; end: number } {
  return { row, col, start, end };
}

/** Calls `emit(start, end)` for every match of `pattern` in `text`, guarding zero-width matches
 *  (`x*`, `(?:)`). Resets `pattern.lastIndex` so a shared RegExp scans from the start. `maxLength`
 *  truncates `text` first (REGEX_SCAN_TEXT_CAP); callers without a user regex omit it. */
export function eachMatch(
  pattern: RegExp,
  text: string,
  emit: (start: number, end: number) => void,
  maxLength?: number,
): void {
  const scanned =
    maxLength !== undefined && text.length > maxLength ? text.slice(0, maxLength) : text;
  pattern.lastIndex = 0;
  let m = pattern.exec(scanned);
  while (m) {
    emit(m.index, m.index + m[0].length);
    if (m[0].length === 0) pattern.lastIndex++; // never loop forever on a zero-width match
    m = pattern.exec(scanned);
  }
}

// Searches the loaded page only, in chunks per animation frame; a new keystroke cancels and
// restarts.
//
// `opts.priority` is scanned first in its own frame (reported through `onProgress`), then the
// ascending pass runs from row 0 and rebuilds `matches` from scratch, so the final array is
// strictly ascending and the priority rows are scanned twice (cheap). `onProgress`'s 4th argument
// is the matches so far: the priority window's own for the priority tick, else `matches`.
//
// Both passes append through `appendCapped`: it stops growing the array at `MAX_SCAN_MATCHES`
// (or `opts.cap`, tests only) but `found` keeps the true total, so the toolbar can say "N of
// `<found>` (first `<matches.length>` shown)". Each row's matches go through a scratch buffer and
// append as one ascending run.
export function runChunkedScan<M>(
  totalRows: number,
  scanRow: (row: number, pattern: RegExp, out: M[]) => void,
  q: SearchQuery,
  onProgress: (found: number, rowsScanned: number, totalRows: number, soFar: readonly M[]) => void,
  opts?: { priority?: { from: number; to: number }; cap?: number; chunkRows?: number },
): SearchHandle<M> {
  const pattern = compilePattern(q);
  const cap = opts?.cap ?? MAX_SCAN_MATCHES;
  const chunkRows = opts?.chunkRows ?? CHUNK_ROWS;
  let cancelled = false;
  const matches: M[] = [];
  let found = 0;
  const matchedRows: number[] = [];
  const rowBuf: M[] = [];

  function appendCapped(into: M[], rowMatches: readonly M[]): void {
    if (into === matches) found += rowMatches.length;
    if (into.length >= cap) return;
    const room = cap - into.length;
    for (let i = 0; i < rowMatches.length && i < room; i++) into.push(rowMatches[i]);
  }

  const done = new Promise<ScanResult<M>>((resolve) => {
    function runMainPass(): void {
      let row = 0;
      function step(): void {
        if (cancelled) {
          resolve({ matches, found, matchedRows });
          return;
        }
        const chunkEnd = Math.min(totalRows, row + chunkRows);
        for (; row < chunkEnd; row++) {
          rowBuf.length = 0;
          scanRow(row, pattern, rowBuf);
          if (rowBuf.length > 0) matchedRows.push(row);
          appendCapped(matches, rowBuf);
        }
        onProgress(found, row, totalRows, matches);
        if (row < totalRows) requestAnimationFrame(step);
        else resolve({ matches, found, matchedRows });
      }
      requestAnimationFrame(step);
    }

    const priority = opts?.priority;
    const from = priority ? Math.max(0, priority.from) : 0;
    const to = priority ? Math.min(totalRows, priority.to) : 0;
    if (to > from) {
      requestAnimationFrame(() => {
        if (cancelled) {
          resolve({ matches, found, matchedRows });
          return;
        }
        const priorityMatches: M[] = [];
        let priorityFound = 0;
        for (let row = from; row < to; row++) {
          rowBuf.length = 0;
          scanRow(row, pattern, rowBuf);
          priorityFound += rowBuf.length;
          appendCapped(priorityMatches, rowBuf);
        }
        onProgress(priorityFound, 0, totalRows, priorityMatches);
        runMainPass();
      });
    } else {
      runMainPass();
    }
  });

  return {
    cancel() {
      cancelled = true;
    },
    done,
  };
}

// No page yet, or an empty query: a scan that never starts.
export function emptyScan<M>(): SearchHandle<M> {
  return { cancel() {}, done: Promise.resolve({ matches: [], found: 0, matchedRows: [] }) };
}

// Shared "no page or empty query -> emptyScan, else scan with the tab's visible rows as priority"
// shell; only the per-row scanner (plain, tabularRowScanner or keyValueRowScanner) differs.
export function runPageScan<M, Pg extends { rowCount: number }>(
  page: Pg | null | undefined,
  tabId: string,
  makeScanRow: (page: Pg) => (row: number, pattern: RegExp, out: M[]) => void,
  q: SearchQuery,
  onProgress: (found: number, rowsScanned: number, totalRows: number, soFar: readonly M[]) => void,
  opts?: { chunkRows?: number },
): SearchHandle<M> {
  if (!page || q.text === '') return emptyScan();
  return runChunkedScan<M>(page.rowCount, makeScanRow(page), q, onProgress, {
    priority: visibleRowsOf(tabId) ?? undefined,
    ...opts,
  });
}

/** Tabular per-row scan body: every column, skipping null cells. `make` builds the caller's Match
 *  from (row, col, start, end). `regexTextCap` is forwarded to eachMatch's `maxLength`: pass
 *  REGEX_SCAN_TEXT_CAP for a user regex, omit for literal/whole-word. */
export function tabularRowScanner<M>(
  page: Pick<TabularPage, 'columns' | 'chunks'>,
  make: (row: number, col: number, start: number, end: number) => M,
  regexTextCap?: number,
): (row: number, pattern: RegExp, out: M[]) => void {
  const decoder = new TextDecoder();
  const colCount = page.columns.length;
  const chunks = page.chunks; // a definite alias — narrowing does not persist into the closure
  return (row, pattern, out) => {
    for (let col = 0; col < colCount; col++) {
      const chunk = chunks[col];
      if (isNull(chunk, row)) continue;
      const text = cellText(chunk, row, decoder);
      eachMatch(pattern, text, (start, end) => out.push(make(row, col, start, end)), regexTextCap);
    }
  };
}

/** Two-chunk field/value scan for keyvalue and console's keyvalue branch; `cols` supplies the
 *  caller's column spelling (`'field'|'value'` or `0|1`). Chunks are never null
 *  (KeyValuePageBuilder.push takes strings), so no isNull check. `regexTextCap`: as in
 *  tabularRowScanner. */
export function keyValueRowScanner<M, C>(
  page: { fields: TextColumnChunk; values: TextColumnChunk },
  cols: [C, C],
  make: (row: number, col: C, start: number, end: number) => M,
  regexTextCap?: number,
): (row: number, pattern: RegExp, out: M[]) => void {
  const decoder = new TextDecoder();
  return (row, pattern, out) => {
    const fieldText = cellText(page.fields, row, decoder);
    eachMatch(
      pattern,
      fieldText,
      (start, end) => out.push(make(row, cols[0], start, end)),
      regexTextCap,
    );
    const valueText = cellText(page.values, row, decoder);
    eachMatch(
      pattern,
      valueText,
      (start, end) => out.push(make(row, cols[1], start, end)),
      regexTextCap,
    );
  };
}
