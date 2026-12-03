import { reactive } from 'vue';

// One factory behind all five page modules: a decode cache keyed by row then subKey, plus visible-window pruning (opt-in via setVisibleWindow).
interface Entry<P> {
  page: P;
  decodeCache: Map<number, Map<string, string>>;
  viewCache: Map<number, Map<string, unknown>>;
  windowStart: number;
  windowEnd: number;
}

export interface PageStore<P extends { rowCount: number; byteSize: number }> {
  readonly pageVersion: { n: number };
  /** Raises "the page this scope resolves to changed" for setActiveResult, which has no page of its own to set or drop. */
  bumpPageVersion(): void;
  setPage(scope: string, page: P): void;
  getPage(scope: string): P | null;
  drop(scope: string): void;
  /** console/resultPages.ts's own dropForTab: every scope equal to, or prefixed by, `${prefix}:`. */
  dropForPrefix(prefix: string): void;
  totalRetainedBytes(): number;
  /** Memoized decoded text per row and `subKey` (a tabular cell's column index as a string, or 'id'/'body'/'field'/'value'). */
  cached(
    scope: string,
    row: number,
    subKey: string,
    decode: (decoder: TextDecoder) => string,
  ): string;
  /** Memoizes a page accessor's built row/cell object like `cached` does decoded text: accessors such as `cellAt` run several times
   * per cell per render. A repeat call for the same row/subKey returns the same reference; invalidated per row like `cached`. */
  cachedView<V>(scope: string, row: number, subKey: string, build: () => V): V;
  /** Prunes the decode cache to the visible window instead of clearing it, so a fling does not re-decode a mostly overlapping window. */
  setVisibleWindow(scope: string, startRow: number, endRow: number): void;
}

/** One scope's page store internals (read-only); `page` is returned whole so callers can read `byteSize` or walk chunks. */
interface RetentionEntry<P> {
  page: P;
  decodeCacheRows: number;
  decodeCacheChars: number;
  viewCacheRows: number;
}

// Keyed by the store object, not on `PageStore<P>`, so view code cannot reach a probe-only accessor.
const retentionSources = new WeakMap<object, () => RetentionEntry<unknown>[]>();

/** Playwright-only (main.ts's `window.__kiraRetention`): per-scope decode/view caches that `totalRetainedBytes()` cannot see. */
function retentionEntries<P extends { rowCount: number; byteSize: number }>(
  store: PageStore<P>,
): RetentionEntry<P>[] {
  const source = retentionSources.get(store as object);
  return (source?.() ?? []) as RetentionEntry<P>[];
}

export function createPageStore<P extends { rowCount: number; byteSize: number }>(opts?: {
  onSet?(scope: string): void;
}): PageStore<P> {
  const pages = new Map<string, Entry<P>>();
  const decoder = new TextDecoder();
  const pageVersion = reactive({ n: 0 });

  const store: PageStore<P> = {
    pageVersion,

    bumpPageVersion() {
      pageVersion.n++;
    },

    setPage(scope, page) {
      // A tripwire: code that mutates this fails loudly in dev instead of diverging from `byteSize`.
      Object.freeze(page);
      pages.set(scope, {
        page,
        decodeCache: new Map(),
        viewCache: new Map(),
        windowStart: 0,
        windowEnd: 0,
      });
      pageVersion.n++;
      opts?.onSet?.(scope);
    },

    getPage(scope) {
      return pages.get(scope)?.page ?? null;
    },

    drop(scope) {
      if (pages.delete(scope)) pageVersion.n++;
    },

    dropForPrefix(prefix) {
      let changed = false;
      const withColon = `${prefix}:`;
      for (const scope of pages.keys()) {
        if (scope === prefix || scope.startsWith(withColon)) {
          pages.delete(scope);
          changed = true;
        }
      }
      if (changed) pageVersion.n++;
    },

    totalRetainedBytes() {
      let total = 0;
      for (const entry of pages.values()) total += entry.page.byteSize;
      return total;
    },

    cached(scope, row, subKey, decode) {
      const entry = pages.get(scope);
      if (!entry) return decode(decoder);
      let rowCache = entry.decodeCache.get(row);
      if (!rowCache) {
        rowCache = new Map();
        entry.decodeCache.set(row, rowCache);
      }
      let value = rowCache.get(subKey);
      if (value === undefined) {
        value = decode(decoder);
        rowCache.set(subKey, value);
      }
      return value;
    },

    cachedView<V>(scope: string, row: number, subKey: string, build: () => V): V {
      const entry = pages.get(scope);
      if (!entry) return build();
      let rowCache = entry.viewCache.get(row);
      if (!rowCache) {
        rowCache = new Map();
        entry.viewCache.set(row, rowCache);
      }
      if (rowCache.has(subKey)) return rowCache.get(subKey) as V;
      const value = build();
      rowCache.set(subKey, value);
      return value;
    },

    setVisibleWindow(scope, startRow, endRow) {
      const entry = pages.get(scope);
      if (!entry) return;
      if (entry.windowStart === startRow && entry.windowEnd === endRow) return;
      for (const row of entry.decodeCache.keys()) {
        if (row < startRow || row >= endRow) entry.decodeCache.delete(row);
      }
      for (const row of entry.viewCache.keys()) {
        if (row < startRow || row >= endRow) entry.viewCache.delete(row);
      }
      entry.windowStart = startRow;
      entry.windowEnd = endRow;
    },
  };

  retentionSources.set(store, () => {
    const out: RetentionEntry<P>[] = [];
    for (const entry of pages.values()) {
      let decodeCacheChars = 0;
      for (const rowCache of entry.decodeCache.values()) {
        for (const text of rowCache.values()) decodeCacheChars += text.length;
      }
      out.push({
        page: entry.page,
        decodeCacheRows: entry.decodeCache.size,
        decodeCacheChars,
        viewCacheRows: entry.viewCache.size,
      });
    }
    return out as RetentionEntry<unknown>[];
  });

  return store;
}

export interface PageModuleApi<P> {
  pageVersion: { n: number };
  bumpPageVersion(): void;
  setPage(scope: string, page: P): void;
  getPage(scope: string): P | null;
  drop(scope: string): void;
  dropForPrefix(prefix: string): void;
  totalRetainedBytes(): number;
  setVisibleWindow(scope: string, startRow: number, endRow: number): void;
  /** Playwright-only (main.ts's `window.__kiraRetention`, C1). */
  pageStoreEntries(): RetentionEntry<P>[];
}

/** The public surface every page module re-exports; `cached`/`cachedView` stay private to it. */
export function pageModuleApi<P extends { rowCount: number; byteSize: number }>(
  store: PageStore<P>,
): PageModuleApi<P> {
  return {
    pageVersion: store.pageVersion,
    bumpPageVersion: store.bumpPageVersion,
    setPage: store.setPage,
    getPage: store.getPage,
    drop: store.drop,
    dropForPrefix: store.dropForPrefix,
    totalRetainedBytes: store.totalRetainedBytes,
    setVisibleWindow: store.setVisibleWindow,
    pageStoreEntries: () => retentionEntries(store),
  };
}
