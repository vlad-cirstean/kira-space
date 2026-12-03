import { eachMatch, regexTextCap, runPageScan } from '../shared/page/scan';
import { createSinglePageSearch, type RunSearch } from '../shared/page/search';
import { documentRow, getPage, pageVersion } from './page';

export interface Match {
  row: number;
  start: number;
  end: number;
}

// Exported so DocumentView.vue builds the same collapsed-row string a search matched, and wraps the match using the same offsets.
// The search covers the whole body (whitespace collapsed, never truncated), so a match can exist where the row shows none of it.
export function previewLineFor(body: string): string {
  return body.replace(/\s+/g, ' ').trim();
}

// Loaded page only, never the server, and each document's rendered preview line, not the raw EJSON: columns are dynamic, so no per-field search as views/grid/search.ts.
const runSearch: RunSearch<Match> = (tabId, q, onProgress) => {
  const page = getPage(tabId);
  // runPageScan scans on-screen rows first.
  // A regex like `(a+)+$` on one long body still blocks the main thread; same regex-only partial mitigation as grid/search.ts.
  return runPageScan(
    page,
    tabId,
    () => (row, pattern, out) => {
      const doc = documentRow(tabId, row);
      if (!doc) return;
      const text = previewLineFor(doc.body);
      eachMatch(pattern, text, (start, end) => out.push({ row, start, end }), regexTextCap(q));
    },
    q,
    onProgress,
  );
};

export const { searchState, matchedRows, pageSearchApi } = createSinglePageSearch<Match>(
  runSearch,
  {
    getPage,
    pageVersion,
  },
);
