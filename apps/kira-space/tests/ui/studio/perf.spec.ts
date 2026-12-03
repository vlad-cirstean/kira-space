import type { Page } from '@playwright/test';
import type { ControlSnapshot, PortSnapshot } from '../../ipc/support/types';
import { expect, studioTest as test } from '../fixtures';
import { IPC } from '../support/ipcChannels';
import { createConnection } from './support/connect';
import { gridScroller } from './support/grid';
import { percentile } from './support/measure';
import {
  BIG_ROWS_META,
  BIG_ROWS_PATH,
  bigRowsFixture,
  bigRowsHugePage,
  connectAndExpandControl,
  DB_PATH,
  postgresConnectionSummary,
} from './support/postgresFixture';
import { closeAllTabs } from './support/tabs';
import { expandRow, findRow, openRowMenu } from './support/tree';

// A tripwire, not a benchmark, separate from the memory budget (docs/PERF.md §2.2, "permanently over budget on
// non-app-controllable Chromium/Electron process overhead").
//
// Three of four checks port as budgets.spec.ts's timings do: the rAF scroll-frame-time tripwire and the DOM-cell-count
// bound time renderer re-render over an already-fetched page, and the retained-bytes open/close symmetry check reads
// `window.__kiraGridRetainedBytes`, a pure `apps/kira-space/frontend/src` global (`main.ts`) computed from the grid page
// store's byte bookkeeping. Opening `big_rows` in ten new tabs is ten identical `data:read` requests under a mock;
// `mockStreamBrowser.js`'s cursor-replay answers a repeated key from the one captured snapshot.
//
// "L2 budget: never exceeded after loading twenty distinct pages" does not port. `window.__kiraCacheStats` (`main.ts`) wraps
// `data.cacheStats()` (`bridge/data.ts`), a real `DATA_OP.cacheStats` request, and the L2 byte-budget cache it reports
// (`src/engine/cache/pages.ts`'s `ByteLru`) lives in the `engine` child process, not the frontend. A mock could echo only
// a hand-picked `{bytes, budgetBytes}` pair, making "usage <= budget" true by fixture construction (a vacuous pass). The
// mechanism under test does not exist in this tier, unlike the memory.spec.ts removal (a real, measured cost).
//
// `tests/unit/engine-cache.spec.ts` covers `src/engine/cache/{pages,lru}.ts`'s budget rule (an entry over half the budget is
// refused; the store never exceeds its budget after eviction) with a direct test of `ByteLru`. `tests/e2e-real/` (a real
// `-tags server` Go process) is the only tier that could cover the click-through-Settings integration, if wanted.

const CONNECTION_ID = 'conn-perf';
const CONNECTION_SUMMARY = postgresConnectionSummary(CONNECTION_ID, 'Perf DB', 'grey');

async function retainedBytes(page: Page): Promise<number> {
  return page.evaluate(() => window.__kiraGridRetainedBytes?.() ?? -1);
}

const CONTROL: ControlSnapshot[] = [
  { channel: IPC.connectionsList, response: [] },
  {
    channel: IPC.connectionsCreate,
    args: {
      name: 'Perf DB',
      kind: 'postgres',
      color: 'grey',
      mode: 'fields',
      readOnly: false,
      host: '127.0.0.1',
      port: 5432,
      database: 'kira_test',
      username: 'postgres',
      password: null,
      uri: null,
      options: {},
      preconnect: null,
      preconnectSidecar: false,
      preconnectDelaySec: 0,
      autoExplain: false,
      throttlePerSec: 0,
    },
    response: CONNECTION_SUMMARY,
  },
  ...connectAndExpandControl(CONNECTION_ID),
  {
    channel: IPC.treeDescribe,
    args: { connectionId: CONNECTION_ID, path: BIG_ROWS_PATH, refresh: false, tabId: null },
    response: { meta: BIG_ROWS_META, source: 'server' },
  },
];

const PORT: PortSnapshot[] = [
  ...bigRowsFixture(CONNECTION_ID).port, // pageSize=100, offset=0 — replayed for every "open in new tab"
  bigRowsHugePage(CONNECTION_ID),
];

test('perf tripwires — scroll frame time, DOM cell bound, retained bytes', async ({ relaunch }) => {
  test.setTimeout(120_000);
  const { window: page } = await relaunch({ control: CONTROL, stream: PORT });

  await createConnection(page, 'postgres', 'Perf DB');

  const connRow = page.locator('[data-testid="tree-row"][data-kind="connection"]');
  await openRowMenu(page, '');
  await page.click('[data-testid="menu-item-connect"]');
  await expect(connRow.locator('.status-dot')).toHaveAttribute('data-status', 'connected', {
    timeout: 10_000,
  });

  await expandRow(page, '');
  await expandRow(page, DB_PATH);
  await expandRow(page, 'database:kira_test/schema:app');
  const bigRowsRow = await findRow(page, BIG_ROWS_PATH);

  // --- scroll perf: 10 000-row page, ~20 steps, sampled rAF deltas + DOM cell count -------
  await bigRowsRow.dblclick();
  const grid = page.locator('[data-testid="data-grid"]');
  await expect(grid).toBeVisible();
  await page.click('[data-testid="page-size-10000"]');
  await expect
    .poll(async () => page.locator('[data-testid="grid-gutter-cell"]').count(), {
      timeout: 15_000,
    })
    .toBeGreaterThan(0);

  // The actual scrollable element is SlickGrid's own right/data viewport
  // (support/grid.ts's own GRID_SCROLLER_SELECTOR), not the outer `[data-testid="data-grid"]` host
  // div — that div never scrolls itself, so driving `scrollTop` on `grid` moved nothing and this
  // whole block silently measured idle rAF cadence over a static, unscrolled DOM (`total` was
  // always ~0). `grid` stays above only for its own `.toBeVisible()` check.
  const viewport = gridScroller(page);
  const { deltas, cellCounts } = await viewport.evaluate((el) => {
    const STEPS = 20;
    const total = Math.max(0, el.scrollHeight - el.clientHeight);
    const deltas: number[] = [];
    const cellCounts: number[] = [];
    let last = performance.now();
    let sampling = true;
    function sample(now: number): void {
      deltas.push(now - last);
      last = now;
      if (sampling) requestAnimationFrame(sample);
    }
    requestAnimationFrame(sample);

    return (async () => {
      for (let i = 0; i <= STEPS; i++) {
        el.scrollTop = Math.round((total * i) / STEPS);
        cellCounts.push(document.querySelectorAll('[data-testid="grid-cell"]').length);
        await new Promise((resolve) => requestAnimationFrame(resolve));
      }
      sampling = false;
      await new Promise((resolve) => setTimeout(resolve, 50));
      return { deltas, cellCounts };
    })();
  });

  const p50 = percentile(deltas, 50);
  const p95 = percentile(deltas, 95);
  console.log(`perf.spec.ts scroll frame time: p50=${p50.toFixed(1)}ms p95=${p95.toFixed(1)}ms`);
  // Deliberately looser than budgets.spec.ts's 8 ms budget — this is a tripwire, not a benchmark,
  // and this reasoning is unaffected by tier: it catches "someone made the grid re-render every
  // row per frame", it does not certify the real budget.
  //
  // Raw rAF-to-rAF deltas (unlike budgets.spec.ts's own scroll assertion, which
  // measures isolated app work via `__kiraGridScrollWorkStart`) also carry this environment's own
  // frame-pump cadence — and this sandbox's headless WebKit consistently paces at ~35 ms/frame
  // (p50) even at idle (load average 0.1-0.3, no other containers running), not the ~60 fps a 24 ms
  // budget assumes. Confirmed non-flaky across 3 repeated runs (p95 37-39 ms every time, not a
  // one-off spike) — this is the same "frame-scheduling artifact, not app work" class the
  // L-H scroll-response caveat already documents for the p95 axis specifically. Raised to 80 ms:
  // still tight enough to fail hard on an actual regression (an unvirtualized full-table render
  // would blow well past it), loose enough to not chase this sandbox's own baseline cadence.
  expect(p95).toBeLessThan(80);
  expect(Math.max(...cellCounts)).toBeLessThan(1500);

  // --- retained bytes: closing ten tabs frees exactly what opening them retained ----------
  await closeAllTabs(page);
  const baseline = await retainedBytes(page);

  for (let i = 0; i < 10; i++) {
    await openRowMenu(page, BIG_ROWS_PATH);
    await page.click('[data-testid="menu-item-open-data-new-tab"]');
    await expect(page.locator('[data-testid="data-grid"]')).toBeVisible();
    await expect
      .poll(async () => page.locator('[data-testid="grid-gutter-cell"]').count(), {
        timeout: 15_000,
      })
      .toBeGreaterThan(0);
  }
  await expect(page.locator('[data-testid="tab"]')).toHaveCount(10);
  const afterOpen = await retainedBytes(page);
  expect(afterOpen).toBeGreaterThan(baseline);

  await closeAllTabs(page);
  const afterClose = await retainedBytes(page);
  expect(afterClose).toBe(baseline);
});
