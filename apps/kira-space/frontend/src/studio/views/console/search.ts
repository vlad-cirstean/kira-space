import { cellText, isNull } from '@shared/protocol/page';
import {
  cellMatch,
  chunkRowsForColumns,
  eachMatch,
  emptyScan,
  keyValueRowScanner,
  regexTextCap,
  runChunkedScan,
  tabularRowScanner,
} from '../shared/page/scan';
import { createPageSearch, type RunSearch } from '../shared/page/search';
import { visibleRowsOf } from '../shared/page/visibleRows';
import { pageVersion } from './resultPages';
import { useConsoleViewStore } from './state';

// Search scope stays the tab id; this file resolves the active result set via `activePage`, so shared cleanup needs no per-result key.
// `col` is a page column index for tabular, 0 for a document, 0 field / 1 value for key-value.
export interface Match {
  row: number;
  col: number;
  start: number;
  end: number;
}

// Active result set's loaded page only, never the server.
const runSearch: RunSearch<Match> = (tabId, q, onProgress) => {
  const page = useConsoleViewStore().activePage(tabId);
  if (!page || q.text === '') return emptyScan();

  // Rows ConsoleResultGrid.vue shows, keyed by tabId (only the active result set renders).
  const priority = { priority: visibleRowsOf(tabId) ?? undefined };

  // Regex like `(a+)+$` on one long console cell blocked the main thread; only regex has user-controlled quantifiers, so only it is capped (as grid and keyvalue search).
  const cap = regexTextCap(q);

  if (page.kind === 'tabular') {
    return runChunkedScan<Match>(
      page.rowCount,
      tabularRowScanner(page, cellMatch, cap),
      q,
      onProgress,
      // Cell-based chunk budget for the tabular branch only; document and keyvalue have no per-row column multiplier.
      { ...priority, chunkRows: chunkRowsForColumns(page.columns.length) },
    );
  }

  if (page.kind === 'document') {
    const decoder = new TextDecoder();
    const bodies = page.bodies;
    return runChunkedScan<Match>(
      page.rowCount,
      (row, pattern, out) => {
        if (isNull(bodies, row)) return;
        const text = cellText(bodies, row, decoder);
        eachMatch(pattern, text, (start, end) => out.push({ row, col: 0, start, end }), cap);
      },
      q,
      onProgress,
      priority,
    );
  }

  // A console result is tabular, document or keyvalue, never StreamPage; narrow as resultPages.ts keyValueRow().
  if (page.kind !== 'keyvalue') return emptyScan();
  return runChunkedScan<Match>(
    page.rowCount,
    keyValueRowScanner(page, [0, 1], cellMatch, cap),
    q,
    onProgress,
    priority,
  );
};

export const { searchState, matchedRows, pageSearchApi } = createPageSearch<Match>({
  runSearch,
  pageVersion,
  loadedRowCount: (tabId) => useConsoleViewStore().activePage(tabId)?.rowCount ?? 0,
  // Page identity, not the counter every console tab's load or close bumps.
  pageOf: (tabId) => useConsoleViewStore().activePage(tabId),
});
