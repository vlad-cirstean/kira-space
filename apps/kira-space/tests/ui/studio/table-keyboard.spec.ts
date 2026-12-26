import { DATA_OP } from '@shared/protocol/dataOps';
import type { Locator } from '@workbench/testing/ui/driver/api';
import {
  controlSnapshots as redisControl,
  portSnapshots as redisPorts,
} from '../../ipc/redis/redis.fixture';
import {
  controlSnapshots as sqsControl,
  portSnapshots as sqsPorts,
} from '../../ipc/sqs/sqs.fixture';
import { expect, part, type Relaunch, studioTest as test } from '../fixtures';
import { connectFirst } from './support/connect';
import { openRedisBrowse, REDIS_DB0 } from './support/redisFixture';
import { expandRow, findRow, openBrowseLeaf, openRowMenu } from './support/tree';

// The list tables: the column grip, the cell stops of a stream row, and selection by the keys.

const REDIS_USER1_NS = `${REDIS_DB0}/namespace:user/namespace:1`;
const REDIS_BIGHASH = `${REDIS_USER1_NS}/key:user%3A1%3Abighash`;
const EDITOR = '[data-testid="cell-editor-panel"]';

async function openQueue(relaunch: Relaunch) {
  const { window: page } = await relaunch({ control: sqsControl, stream: sqsPorts });
  await connectFirst(page);
  await expandRow(page, '');
  await (await findRow(page, 'queue:orders-queue')).dblclick();
  const view = page.locator('[data-testid="stream-view"][data-path="queue:orders-queue"]');
  await view.locator('[data-testid="stream-poll"]').click();
  const rows = view.locator('[data-testid="stream-row"] [role="option"][data-nav-key]');
  await expect(rows).toHaveCount(5, { timeout: 15_000 });
  return { page, view, rows };
}

async function widthOf(cell: Locator): Promise<number> {
  return (await cell.boundingBox())?.width ?? 0;
}

test('stream column grip steps by the keys and keeps its width', async ({ relaunch }) => {
  const { page, view } = await openQueue(relaunch);
  const grip = view.locator('[data-testid="stream-column-resize-key"]');
  const cell = view.locator('[data-testid="stream-key"]').first();
  const follows = async (width: number) => {
    await expect(grip).toHaveAttribute('aria-valuenow', String(width));
    await expect.poll(async () => Math.abs((await widthOf(cell)) - width)).toBeLessThanOrEqual(1);
  };

  await grip.focus();
  await expect(grip).toHaveAttribute('aria-valuemin', '40');
  await follows(160);
  await page.keyboard.press('ArrowRight');
  await follows(170);
  await page.keyboard.press('ArrowLeft');
  await page.keyboard.press('ArrowLeft');
  await follows(150);
  await expect(grip).toBeFocused();
  await page.keyboard.press('Home');
  await follows(40);
  await page.keyboard.press('ArrowLeft');
  await page.keyboard.press('End');
  await follows(40);
  await expect(view.locator('[data-testid="stream-column-resize-timestamp"]')).toHaveAttribute(
    'aria-valuenow',
    '160',
  );

  await (await findRow(page, 'queue:drain-queue')).dblclick();
  await expect(
    page.locator('[data-testid="stream-view"][data-path="queue:drain-queue"]'),
  ).toBeVisible();
  await page.locator('[data-testid="tab"]').first().click();
  await follows(40);
});

test('stream value cells are stops after their row and pick the value', async ({ relaunch }) => {
  const { page, view, rows } = await openQueue(relaunch);
  const row = view.locator('[data-testid="stream-row"]').first();
  const key = row.locator('[data-testid="stream-key"]');
  const target = page.locator('[data-testid="cell-editor-target"]');

  await rows.first().focus();
  await page.keyboard.press('Tab');
  await expect(key).toBeFocused();
  await page.keyboard.press('Tab');
  await expect(row.locator('[data-testid="stream-timestamp"]')).toBeFocused();

  await key.focus();
  await page.keyboard.press('Enter');
  await expect(page.locator(EDITOR)).toBeVisible();
  await expect(target).toContainText('.key');
  await expect(rows.first()).toHaveAttribute('aria-selected', 'true');
  await row.locator('[data-testid="stream-body"]').focus();
  await page.keyboard.press('Space');
  await expect(target).toContainText('.body');

  await page.keyboard.press('ArrowDown');
  await expect(rows.nth(1)).toBeFocused();
  // The row takes the selection; the editor keeps the value it was given.
  await expect(rows.nth(1)).toHaveAttribute('aria-selected', 'true');
  await expect(target).toContainText('.body');

  await page.keyboard.press('Tab');
  await expect(
    view.locator('[data-testid="stream-row"]').nth(1).locator('[data-testid="stream-key"]'),
  ).toBeFocused();
  await page.keyboard.press('Shift+Tab');
  await expect(rows.nth(1)).toBeFocused();
});

test('stream rows are selected by the keys after a column step', async ({ relaunch }) => {
  const { page, view, rows } = await openQueue(relaunch);
  await view.locator('[data-testid="stream-column-resize-key"]').focus();
  await page.keyboard.press('ArrowRight');

  await rows.first().focus();
  await expect(rows.first()).toHaveAttribute('aria-selected', 'true');
  await page.keyboard.press('ArrowDown');
  await expect(rows.nth(1)).toBeFocused();
  await expect(rows.nth(1)).toHaveAttribute('aria-selected', 'true');
  await expect(rows.first()).toHaveAttribute('aria-selected', 'false');
  await page.keyboard.press('End');
  await expect(rows.nth(4)).toBeFocused();
  await expect(rows.nth(4)).toHaveAttribute('aria-selected', 'true');
  await page.keyboard.press('Home');
  await expect(rows.first()).toHaveAttribute('aria-selected', 'true');
  await expect(view.locator('[data-testid="stream-row"] [data-nav-key][tabindex="0"]')).toHaveCount(
    1,
  );
  await expect(page.locator(EDITOR)).toHaveCount(0);
});

test('key-value rows are selected by the keys and only Space opens the editor', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({ control: redisControl, stream: redisPorts });
  await openRedisBrowse(page);
  const browse = page.locator('[data-testid="browse-view"]');
  await browse
    .locator(`[data-testid="browse-row"][data-path="${REDIS_DB0}/namespace:user"]`)
    .dblclick();
  await browse.locator(`[data-testid="browse-row"][data-path="${REDIS_USER1_NS}"]`).dblclick();
  await openBrowseLeaf(page, REDIS_BIGHASH);
  const view = page.locator(`[data-testid="keyvalue-view"][data-path="${REDIS_BIGHASH}"]`);
  const rows = view.locator('[data-testid="keyvalue-row"]');
  await expect(rows.first()).toBeVisible({ timeout: 15_000 });
  await expect(rows.first().locator('[data-testid="keyvalue-field"]')).toBeVisible();
  await expect(rows.first().locator('[data-testid="keyvalue-value"]')).toBeVisible();

  await rows.first().focus();
  await page.keyboard.press('ArrowDown');
  await expect(rows.nth(1)).toBeFocused();
  await expect(rows.nth(1)).toHaveAttribute('aria-selected', 'true');
  await expect(rows.first()).toHaveAttribute('aria-selected', 'false');
  await page.keyboard.press('End');
  await expect(rows.last()).toHaveAttribute('aria-selected', 'true');
  await page.keyboard.press('Home');
  await expect(rows.first()).toHaveAttribute('aria-selected', 'true');
  await expect(view.locator('[data-testid="keyvalue-row"][tabindex="0"]')).toHaveCount(1);
  await expect(page.locator(EDITOR)).toHaveCount(0);
  await page.keyboard.press('Space');
  await expect(page.locator(EDITOR)).toBeVisible();
});

test('console key-value rows are selected by the keys', async ({ relaunch }) => {
  const ports = structuredClone(redisPorts);
  const exec = ports.find((p) => p.op === DATA_OP.execute);
  if (!exec) throw new Error('redis fixture has no execute snapshot');
  const reply = (exec.response as { pages: { fields: string[]; values: string[] }[] }).pages[0];
  reply.fields = ['alpha', 'bravo'];
  reply.values = ['1', '2'];
  const { window: page } = await relaunch({ control: redisControl, stream: ports });
  await connectFirst(page);
  await expandRow(page, '');
  await openRowMenu(page, REDIS_DB0);
  await page.click('[data-testid="menu-item-open-console"]');
  const view = page.locator('[data-testid="console-view"]');
  await view.locator(part('editor-lines')).click();
  await page.keyboard.type('DBSIZE');
  await page.click('[data-testid="console-run-statement"]');
  const rows = view.locator('[data-testid="console-result-kv-row"]');
  await expect(rows).toHaveCount(2);

  await rows.first().focus();
  await page.keyboard.press('ArrowDown');
  await expect(rows.nth(1)).toBeFocused();
  await expect(rows.nth(1)).toHaveAttribute('aria-selected', 'true');
  await expect(rows.first()).toHaveAttribute('aria-selected', 'false');
});
