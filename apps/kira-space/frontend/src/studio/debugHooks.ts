import type { CacheStats, CountRequestWire, CountResponse } from '@shared/protocol/dataOps';
import { pageChunks } from '@shared/protocol/page';
import { data } from './bridge/data';
import { useTreeStore } from './project/state/tree';
import { planCount as consolePlanCount } from './views/console/explainResults';
import {
  pageStoreEntries as consolePageStoreEntries,
  totalRetainedBytes as consoleRetainedBytes,
} from './views/console/resultPages';
import { searchState as consoleSearchState } from './views/console/search';
import {
  pageStoreEntries as documentPageStoreEntries,
  totalRetainedBytes as documentRetainedBytes,
} from './views/documents/page';
import { searchState as documentSearchState } from './views/documents/search';
import { pageStoreEntries as gridPageStoreEntries, totalRetainedBytes } from './views/grid/page';
import { searchState as gridSearchState } from './views/grid/search';
import { useDocumentRowsStore } from './views/shared/document/rows';
import {
  pageStoreEntries as keyValuePageStoreEntries,
  totalRetainedBytes as keyValueRetainedBytes,
} from './views/shared/keyvalue/page';
import { searchState as keyValueSearchState } from './views/shared/keyvalue/search';
import {
  type ScrollTraceResult,
  start as startScrollTrace,
  stop as stopScrollTrace,
} from './views/shared/slick/scrollTrace';
import {
  pageStoreEntries as streamPageStoreEntries,
  totalRetainedBytes as streamRetainedBytes,
} from './views/stream/page';
import { useStreamSearchStore } from './views/stream/search';

/**
 * Retention for one of the five page stores: decode/view caches `__kiraRetainedBytes` cannot see.
 */
interface KiraRetentionStoreStats {
  entries: number;
  pageBytes: number;
  decodeCacheRows: number;
  decodeCacheChars: number;
  viewCacheRows: number;
}

interface KiraRetentionSnapshot {
  stores: {
    grid: KiraRetentionStoreStats;
    documents: KiraRetentionStoreStats;
    keyvalue: KiraRetentionStoreStats;
    stream: KiraRetentionStoreStats;
    console: KiraRetentionStoreStats;
  };
  documentRows: { tabScopes: number; parseCacheRows: number; docNodeCount: number };
  searchMatches: {
    grid: number;
    documents: number;
    keyvalue: number;
    console: number;
    stream: number;
  };
  /**
   * Distinct `chunk.data.buffer` identities across page stores and their summed bytes: a multi-page
   * frame shares one ArrayBuffer.
   */
  frameBuffers: { count: number; bytes: number };
  /** explainResults.ts's plan store, separate from `stores.console`. */
  explainPlans: number;
}

function storeStats<P extends { byteSize: number }>(
  entries: readonly {
    page: P;
    decodeCacheRows: number;
    decodeCacheChars: number;
    viewCacheRows: number;
  }[],
): KiraRetentionStoreStats {
  let pageBytes = 0;
  let decodeCacheRows = 0;
  let decodeCacheChars = 0;
  let viewCacheRows = 0;
  for (const e of entries) {
    pageBytes += e.page.byteSize;
    decodeCacheRows += e.decodeCacheRows;
    decodeCacheChars += e.decodeCacheChars;
    viewCacheRows += e.viewCacheRows;
  }
  return { entries: entries.length, pageBytes, decodeCacheRows, decodeCacheChars, viewCacheRows };
}

function sumMatches(state: Record<string, { matches: readonly unknown[] }>): number {
  let n = 0;
  for (const entry of Object.values(state)) n += entry.matches.length;
  return n;
}

function frameBufferStats(allEntries: readonly { page: Parameters<typeof pageChunks>[0] }[]): {
  count: number;
  bytes: number;
} {
  const seen = new Set<ArrayBufferLike>();
  let bytes = 0;
  for (const { page } of allEntries) {
    for (const chunk of pageChunks(page)) {
      const buf = chunk.data.buffer;
      if (!seen.has(buf)) {
        seen.add(buf);
        bytes += buf.byteLength;
      }
    }
  }
  return { count: seen.size, bytes };
}

declare global {
  interface Window {
    /**
     * Playwright-only: exact retained bytes, so a tab close freeing its page is asserted
     * deterministically.
     */
    __kiraGridRetainedBytes?: () => number;
    /** Sum across all five page stores, for the symmetry assertion. */
    __kiraRetainedBytes?: () => number;
    /**
     * Playwright-only: the `data` bridge and tree-state accessor, so a leak test can drive many
     * count() requests.
     */
    __kiraCount?: (req: CountRequestWire) => Promise<CountResponse>;
    __kiraCacheStats?: () => Promise<CacheStats>;
    __kiraTreeConnectionIds?: () => string[];
    /**
     * Playwright-only: KiraSlickGrid.render() calls it at entry, so a scroll budget measures render
     * work independent of refresh rate.
     */
    __kiraGridScrollWorkStart?: (t: number) => void;
    /**
     * Playwright-only: retention probe for caches `__kiraRetainedBytes` cannot see; deterministic,
     * no heap API.
     */
    __kiraRetention?: () => KiraRetentionSnapshot;
    /**
     * A real-fling scroll trace driven from DevTools on real hardware (dev build); not gated in CI.
     * See scrollTrace.ts.
     */
    __kiraScrollTrace?: { start: () => void; stop: () => ScrollTraceResult | null };
    /**
     * Runtime tuning of the SlickGrid scroll chase from the console, so the real-Mac A/B needs one
     * build; `undefined` means the default.
     */
    __kiraGridTuning?: {
      /**
       * Milliseconds without a native scroll event before a catch-up render may run; overrides
       * CHASE_QUIET_MS. `0` fires on the next rAF (docs/PERF.md).
       */
      chaseQuietMsOverride?: number;
      /**
       * Whether the per-frame gate is on: a catch-up render runs only when no native `scroll`
       * arrived since the last frame. `false` A/Bs it alone.
       */
      chaseFrameGateOverride?: boolean;
      /**
       * Whether a render pass samples the scroll offset itself for velocity; the host `scroll`
       * listener is one sample behind. `false` is the old behaviour.
       */
      freshVelocitySampleOverride?: boolean;
    };
  }
}
// Every window.__kira* assignment is test or DevTools only and must never ship:
// __KIRA_DEBUG_HOOKS__ is a vite `define`. verify-packaging.sh S6/S7 guard this.
export function installStudioDebugHooks(): void {
  if (__KIRA_DEBUG_HOOKS__) {
    window.__kiraScrollTrace = { start: startScrollTrace, stop: stopScrollTrace };
    window.__kiraGridTuning = {};
    window.__kiraGridRetainedBytes = totalRetainedBytes;
    window.__kiraRetainedBytes = () =>
      totalRetainedBytes() +
      consoleRetainedBytes() +
      documentRetainedBytes() +
      keyValueRetainedBytes() +
      streamRetainedBytes();
    window.__kiraRetention = () => {
      const gridEntries = gridPageStoreEntries();
      const documentEntries = documentPageStoreEntries();
      const keyValueEntries = keyValuePageStoreEntries();
      const streamEntries = streamPageStoreEntries();
      const consoleEntries = consolePageStoreEntries();
      return {
        stores: {
          grid: storeStats(gridEntries),
          documents: storeStats(documentEntries),
          keyvalue: storeStats(keyValueEntries),
          stream: storeStats(streamEntries),
          console: storeStats(consoleEntries),
        },
        documentRows: useDocumentRowsStore().retentionSnapshot(),
        searchMatches: {
          grid: sumMatches(gridSearchState),
          documents: sumMatches(documentSearchState),
          keyvalue: sumMatches(keyValueSearchState),
          console: sumMatches(consoleSearchState),
          stream: sumMatches(useStreamSearchStore().searchState),
        },
        frameBuffers: frameBufferStats([
          ...gridEntries,
          ...documentEntries,
          ...keyValueEntries,
          ...streamEntries,
          ...consoleEntries,
        ]),
        explainPlans: consolePlanCount(),
      };
    };
    window.__kiraCount = data.count;
    window.__kiraCacheStats = data.cacheStats;
    window.__kiraTreeConnectionIds = () => Array.from(useTreeStore().knownConnectionIds());
  }
}
