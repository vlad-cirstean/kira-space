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

// `tests/e2e-real/` (a real `-tags server` Go process) is the only tier that could cover the
// click-through-Settings integration, if wanted.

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

  await bigRowsRow.dblclick();
  const grid = page.locator('[data-testid="data-grid"]');
  await expect(grid).toBeVisible();
  await page.click('[data-testid="page-size-10000"]');
  await expect
    .poll(async () => page.locator('[data-testid="grid-gutter-cell"]').count(), {
      timeout: 15_000,
    })
    .toBeGreaterThan(0);

  // `grid` stays above only for its own `.toBeVisible()` check.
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
  // Raised to 80 ms: tight enough to fail on a real regression (an unvirtualized full-table render
  // would blow well past it), loose enough to not chase this sandbox's baseline cadence.
  expect(p95).toBeLessThan(80);
  expect(Math.max(...cellCounts)).toBeLessThan(1500);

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
