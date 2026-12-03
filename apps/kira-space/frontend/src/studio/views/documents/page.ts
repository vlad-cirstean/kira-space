import type { DocumentPage } from '@shared/protocol/page';
import { compareNatural } from '@workbench/behaviour/match';
import { useDocumentPageStatsStore } from '../shared/document/pageStatsStore';
import { useDocumentRowsStore } from '../shared/document/rows';
import { type DocumentRow, documentIdOf, documentRowOf } from '../shared/page/rowViews';
import { createPageStore, pageModuleApi } from '../shared/page/store';

// A new page has new rows — every memoized parse and every nested-expansion path
// views/shared/document/rows.ts holds for this tab is stale. The reset comes first so the page-stats
// request captures the new page's generation.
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

/** One document's id, decoded without its body. */
export function documentId(tabId: string, row: number): string | null {
  const page = getPage(tabId);
  return page ? documentIdOf(store, tabId, page, row) : null;
}

export function documentRow(tabId: string, row: number): DocumentRow | null {
  const page = getPage(tabId);
  return page ? documentRowOf(store, tabId, page, row) : null;
}

// The projection picker's candidate list (ProjectionMenu.vue), the filter/sort autocomplete
// (views/shared/mongoFieldSample.ts) and the toolbar's Fields tooltip (DocumentView.vue) all need
// every top-level field name seen on the loaded page; a document collection has no catalog, so this
// is the closest equivalent. `_id` is left out: it is always returned regardless of projection
// (mongo/read.ts) and has its own column.
//
// Not routed through views/shared/document/rows.ts's memoized parse: DocumentView.vue's `rows` is
// lazy, so reusing the shared cache would make this the one thing re-materialising it per load. A
// plain top-level `JSON.parse` + `Object.keys` per row is transient, instead of caching a full
// recursive DocNode tree per row in `rows.ts`'s `parseCache`.
//
// Reactive readers (toolbar, filter row) use `pageFieldNames`, filled by the parse worker off the
// main thread. This synchronous pass is the explicit-action fallback (the projection menu opened
// before the worker answered), memoized per page object (setPage freezes and replaces the page, so
// identity is the page version).
const fieldNamesCache = new WeakMap<DocumentPage, string[]>();

/** The worker's field names for the current page; `null` until it has answered. */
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
