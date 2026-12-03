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

/** What `window.__kiraRetention` reports for one of the five page stores — the decode/view
 *  caches `__kiraRetainedBytes` cannot see, since that sums `page.byteSize` only (F2). */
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
  /** F8/C7: distinct `chunk.data.buffer` identities across every page every store holds, and
   *  their summed byte length — the one figure `totalRetainedBytes()` structurally cannot see,
   *  since a multi-page ExecuteResponse frame shares one ArrayBuffer across every page it carried. */
  frameBuffers: { count: number; bytes: number };
  /** explainResults.ts's own module-level plan store (P12 round 1 finding #10) — entirely
   *  separate from `stores.console` above, which only covers resultPages.ts's page store. */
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
     * Playwright-only hook (tests/e2e/perf.spec.ts): the exact retained-bytes figure, so "closing a
     * tab frees its page immediately" is asserted deterministically, not read off a flaky RSS sample.
     */
    __kiraGridRetainedBytes?: () => number;
    /** The sum across all five page stores — what symmetry assertion should see. */
    __kiraRetainedBytes?: () => number;
    /**
     * Playwright-only hooks (tests/e2e/leaks.spec.ts): the app's `data` bridge and tree-state
     * accessor, so a leak test can drive many distinct count() requests and read L3's entry count
     * and the tree's live connection ids without real UI clicks.
     */
    __kiraCount?: (req: CountRequestWire) => Promise<CountResponse>;
    __kiraCacheStats?: () => Promise<CacheStats>;
    __kiraTreeConnectionIds?: () => string[];
    /**
     * Playwright-only hook (tests/ui/budgets.spec.ts): KiraSlickGrid.render() calls it at entry when
     * set, so a scroll-response budget measures render work independent of display refresh rate and
     * SlickGrid's scrollRenderThrottling wait.
     */
    __kiraGridScrollWorkStart?: (t: number) => void;
    /**
     * Playwright-only hook (tests/ui/leaks.spec.ts): the renderer-retention probe covering the
     * decode/view caches, document parse cache, per-tab search matches and retained frame buffers
     * that `__kiraRetainedBytes` (which sums `page.byteSize` only) cannot see. Deterministic, no
     * heap API.
     */
    __kiraRetention?: () => KiraRetentionSnapshot;
    /**
     * A real-fling scroll trace a human drives from DevTools on real hardware (dev build: View ->
     * Open DevTools, internal/shell/menutemplate.go). Not a Playwright hook, not gated in CI. See
     * views/shared/slick/scrollTrace.ts.
     */
    __kiraScrollTrace?: { start: () => void; stop: () => ScrollTraceResult | null };
    /**
     * Runtime tuning of the SlickGrid scroll chase, read from the console so the real-Mac A/B needs
     * one build. `undefined` on a field means the compiled default.
     */
    __kiraGridTuning?: {
      /** Milliseconds the viewport must go without a native scroll event before a self-scheduled
       *  catch-up render may run; overrides columns.ts's CHASE_QUIET_MS. Read fresh per chase
       *  callback. `0` fires on the next rAF unconditionally (the real-Mac A/B, docs/PERF.md). See
       *  kiraSlickGrid.ts `scheduleChase` for why the gate is scroll quiescence. */
      chaseQuietMsOverride?: number;
      /** Whether the catch-up render's per-frame gate is on: a chase runs only when no native
       *  `scroll` arrived between the previous animation frame and this one. It joins
       *  `chaseQuietMsOverride`'s wall-clock gate because that alone cannot survive a frame longer
       *  than its threshold (24ms vs a measured real-Mac p50 of 32.1ms). Defaults to `true`; `false`
       *  A/Bs the frame gate alone, while `chaseQuietMsOverride = 0` still disables both. See
       *  kiraSlickGrid.ts `scheduleChase`. */
      chaseFrameGateOverride?: boolean;
      /** Whether a render pass samples the viewport's scroll offset itself when it needs the
       *  velocity, instead of trusting the host's `scroll` listener, which SlickGrid's own listener
       *  always beats to the same event (every render one sample behind, the first render of a
       *  gesture reading "at rest"). Defaults to `true`; `false` is the pre-fix behaviour for the
       *  real-Mac A/B (docs/PERF.md). Read fresh per sample. See SlickGridHost.vue
       *  `recordOffsetSample` for the ordering citations. */
      freshVelocitySampleOverride?: boolean;
    };
  }
}
// Every window.__kira* assignment is Playwright- or DevTools-only and must never reach a packaged
// build: __KIRA_DEBUG_HOOKS__ is a vite.config.ts `define`, so a shipped build cannot enable it at
// runtime. scripts/verify-packaging.sh's S6/S7 guard this from regressing.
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
