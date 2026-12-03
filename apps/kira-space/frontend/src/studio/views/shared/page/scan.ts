import { cellText, isNull, type TabularPage, type TextColumnChunk } from '@shared/protocol/page';
import { compileSearchPattern } from '../../../editor/searchPattern';
import { visibleRowsOf } from './visibleRows';

// Shared rAF-chunked driver for the per-view searches; stream/search.ts is a simpler scanner and does not use it.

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
  /** Ascending rows with a match, uncapped: filter mode shows every matching row even when `matches` was truncated. */
  matchedRows: number[];
}

export interface SearchHandle<M> {
  cancel(): void;
  done: Promise<ScanResult<M>>;
}

const CHUNK_ROWS = 2000;

// CHUNK_ROWS budgets by rows, but frame cost scales with columns: 60 columns did 120 000 decode+regex pairs per rAF
// callback, far past the 8-12 ms frame budget. chunkRowsForColumns converts this into a cell budget; Math.min caps at CHUNK_ROWS.
const CELL_BUDGET_PER_FRAME = CHUNK_ROWS * 2; // keyValueRowScanner (2 columns) is unaffected
export function chunkRowsForColumns(columnCount: number): number {
  if (columnCount <= 0) return CHUNK_ROWS;
  return Math.min(CHUNK_ROWS, Math.max(1, Math.ceil(CELL_BUDGET_PER_FRAME / columnCount)));
}

// ~101 B retained per match: ~5 MB at 50 000 (far past what a person navigates), 96 MB at a million.
const MAX_SCAN_MATCHES = 50_000;

/** Compiles via editor/searchPattern.ts so toggles match the find bar. Throws SyntaxError synchronously for an invalid regex. */
function compilePattern(q: SearchQuery): RegExp {
  return compileSearchPattern(q.text, q);
}

// A nested quantifier (`(a+)+$`) backtracks catastrophically on one long cell; chunking bounds rows per frame, not one
// in-flight `exec`, so Stop cannot run. The cap bounds the worst case; a full fix needs a worker. Only regex mode applies it.
export const REGEX_SCAN_TEXT_CAP = 10_000;

export function regexTextCap(q: SearchQuery): number | undefined {
  return q.regex ? REGEX_SCAN_TEXT_CAP : undefined;
}

export function cellMatch<C>(
  row: number,
  col: C,
  start: number,
  end: number,
): { row: number; col: C; start: number; end: number } {
  return { row, col, start, end };
}

/** Calls `emit` for every match, guarding zero-width ones (`x*`). Resets `pattern.lastIndex`; `maxLength` truncates `text` first. */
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

// A new keystroke cancels and restarts. Priority rows scan first, then the ascending pass rebuilds `matches` from row 0 (scanned twice).
// `appendCapped` stops at `MAX_SCAN_MATCHES` (or `opts.cap`, tests only) while `found` keeps the true total.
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

export function emptyScan<M>(): SearchHandle<M> {
  return { cancel() {}, done: Promise.resolve({ matches: [], found: 0, matchedRows: [] }) };
}

// Priority is the tab's visible rows; only the per-row scanner differs.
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

/** Tabular scan body over every non-null cell. `regexTextCap` goes to eachMatch's `maxLength`. */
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

/** Field/value scan for keyvalue and console's keyvalue branch; chunks are never null, so no isNull check. */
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
