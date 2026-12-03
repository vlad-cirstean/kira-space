import { eachMatch, regexTextCap, runPageScan } from '../shared/page/scan';
import { createSinglePageSearch, type RunSearch } from '../shared/page/search';
import { documentRow, getPage, pageVersion } from './page';

export interface Match {
  row: number;
  start: number;
  end: number;
}

// Exported so DocumentView.vue builds the same collapsed-row string a search matched; the whole
// body is searched, so a match may be off-row.
export function previewLineFor(body: string): string {
  return body.replace(/\s+/g, ' ').trim();
}

// Loaded page only, never the server, over each document's rendered preview line: columns are
// dynamic, so no per-field search.
const runSearch: RunSearch<Match> = (tabId, q, onProgress) => {
  const page = getPage(tabId);
  // runPageScan scans on-screen rows first. A regex like `(a+)+$` on one long body still blocks the
  // main thread, as in grid/search.ts.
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
