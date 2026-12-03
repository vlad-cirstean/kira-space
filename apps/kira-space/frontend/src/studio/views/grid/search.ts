import {
  cellMatch,
  chunkRowsForColumns,
  regexTextCap,
  runPageScan,
  tabularRowScanner,
} from '../shared/page/scan';
import { createSinglePageSearch, type RunSearch } from '../shared/page/search';
import { getPage, pageVersion } from './page';

export interface Match {
  row: number;
  col: number; // index into the page's own columns/chunks, not the display order
  start: number;
  end: number;
}

const runSearch: RunSearch<Match> = (tabId, q, onProgress) => {
  const page = getPage(tabId);
  return runPageScan(
    page,
    tabId,
    // A user regex runs on untrusted cell content: cap scanned text per cell (partial ReDoS mitigation,
    // `REGEX_SCAN_TEXT_CAP`); literal and whole-word searches cannot backtrack.
    (p) => tabularRowScanner(p, cellMatch, regexTextCap(q)),
    q,
    onProgress,
    // P21 round 3 performance finding 1: a cell-based chunk budget, not a flat 2 000 rows — see
    // scan.ts's own comment on chunkRowsForColumns.
    { chunkRows: page ? chunkRowsForColumns(page.columns.length) : undefined },
  );
};

export const { searchState, matchedRows, pageSearchApi } = createSinglePageSearch<Match>(
  runSearch,
  {
    getPage,
    pageVersion,
  },
);
