import { cellMatch, keyValueRowScanner, regexTextCap, runPageScan } from '../page/scan';
import { createSinglePageSearch, type RunSearch } from '../page/search';
import { getPage, pageVersion } from './page';

// Mirrors views/grid/search.ts, narrowed to KeyValuePage's two fixed columns: `col: 'field' | 'value'` instead of an
// index, since there is no columns array.
export interface Match {
  row: number;
  col: 'field' | 'value';
  start: number;
  end: number;
}

// Searches the loaded page only, never the server.
const runSearch: RunSearch<Match> = (tabId, q, onProgress) => {
  const page = getPage(tabId);
  // KeyValueView.vue reports its visible window (VirtualList's visible-range emit): runPageScan scans it first instead of starting cold at row 0.
  return runPageScan(
    page,
    tabId,
    // Same partial ReDoS mitigation as grid/search.ts: capped only for a user-authored regex.
    (p) => keyValueRowScanner(p, ['field', 'value'], cellMatch, regexTextCap(q)),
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
