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

// Search scope stays the tab id; this file alone resolves the tab's active result set via `activePage`, so shared
// page cleanup handlers need no per-result key scheme. `col` is a page column index for tabular, always 0 for a
// document, 0 field / 1 value for key-value.
export interface Match {
  row: number;
  col: number;
  start: number;
  end: number;
}

// Searches the active result set's loaded page only, never the server (§8.5's D28, every other
// view's own precedent).
const runSearch: RunSearch<Match> = (tabId, q, onProgress) => {
  const page = useConsoleViewStore().activePage(tabId);
  if (!page || q.text === '') return emptyScan();

  // Rows ConsoleResultGrid.vue has on screen, keyed by tabId (only the active result set is rendered).
  const priority = { priority: visibleRowsOf(tabId) ?? undefined };

  // Only grid/search.ts and keyvalue/search.ts were capped; a regex like `(a+)+$` on one long console cell still
  // blocked the main thread. Same mitigation: only regex has user-controlled quantifiers.
  const cap = regexTextCap(q);

  if (page.kind === 'tabular') {
    return runChunkedScan<Match>(
      page.rowCount,
      tabularRowScanner(page, cellMatch, cap),
      q,
      onProgress,
      // P21 round 3 performance finding 1: cell-based chunk budget for the tabular branch only —
      // the document/keyvalue branches below have no per-row column multiplier to correct for.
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

  // A console result is tabular, document or keyvalue, never StreamPage: narrow as resultPages.ts's keyValueRow()
  // does.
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
  // Page identity, not the counter every console tab's load/close bumps (Part 11 F4 pattern).
  pageOf: (tabId) => useConsoleViewStore().activePage(tabId),
});
