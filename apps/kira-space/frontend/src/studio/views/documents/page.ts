import type { DocumentPage } from '@shared/protocol/page';
import { compareNatural } from '@workbench/behaviour/match';
import { useDocumentPageStatsStore } from '../shared/document/pageStatsStore';
import { useDocumentRowsStore } from '../shared/document/rows';
import { type DocumentRow, documentIdOf, documentRowOf } from '../shared/page/rowViews';
import { createPageStore, pageModuleApi } from '../shared/page/store';

// A new page makes every memoized parse and nested-expansion path in views/shared/document/rows.ts stale.
// Reset first so the page-stats request captures the new generation.
const store = createPageStore<DocumentPage>({
  onSet: (tabId) => {
    useDocumentRowsStore().resetRows(tabId);
    const page = store.getPage(tabId);
    if (page) useDocumentPageStatsStore().request(tabId, page);
  },
});

export const {
  pageVersion,
  setPage,
  getPage,
  drop,
  totalRetainedBytes,
  setVisibleWindow,
  pageStoreEntries,
} = pageModuleApi(store);

export type { DocumentRow };

export function documentId(tabId: string, row: number): string | null {
  const page = getPage(tabId);
  return page ? documentIdOf(store, tabId, page, row) : null;
}

export function documentRow(tabId: string, row: number): DocumentRow | null {
  const page = getPage(tabId);
  return page ? documentRowOf(store, tabId, page, row) : null;
}

// Top-level field names on the loaded page (projection picker, filter autocomplete, Fields tooltip); no catalog exists, `_id` excluded (always returned).
// Plain per-row `JSON.parse` + `Object.keys`, not the rows.ts cache, which would re-materialise lazy `rows`; this sync pass is the fallback until the worker's `pageFieldNames` lands, memoized per page object.
const fieldNamesCache = new WeakMap<DocumentPage, string[]>();

/** Worker's field names for the current page; `null` until it answers. */
export function pageFieldNames(tabId: string): readonly string[] | null {
  return useDocumentPageStatsStore().fieldNamesFor(tabId);
}

export function fieldNamesOnPage(tabId: string): readonly string[] {
  const page = getPage(tabId);
  if (!page) return [];
  const ready = pageFieldNames(tabId);
  if (ready) return ready;
  const cached = fieldNamesCache.get(page);
  if (cached) return cached;
  const names = new Set<string>();
  for (let row = 0; row < page.rowCount; row++) {
    const doc = documentRow(tabId, row);
    if (!doc) continue;
    let parsed: unknown;
    try {
      parsed = JSON.parse(doc.body);
    } catch {
      continue;
    }
    if (typeof parsed !== 'object' || parsed === null || Array.isArray(parsed)) continue;
    for (const key of Object.keys(parsed as Record<string, unknown>)) {
      if (key !== '_id') names.add(key);
    }
  }
  const sorted = [...names].sort(compareNatural);
  fieldNamesCache.set(page, sorted);
  return sorted;
}
