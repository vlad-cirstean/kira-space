import { DATA_OP } from '@shared/protocol/dataOps';
import type { UiLocator, UiPage } from '@workbench/testing/ui/driver/api';
import { otherDriver } from '@workbench/testing/ui/driver/web';
import { center } from '@workbench/testing/ui/panelResize';
import {
  controlSnapshots as redisControl,
  portSnapshots as redisPorts,
} from '../../ipc/redis/redis.fixture';
import {
  controlSnapshots as sqsControl,
  portSnapshots as sqsPorts,
} from '../../ipc/sqs/sqs.fixture';
import { expect, part, type Relaunch, studioTest as test } from '../fixtures';
import { connectFirst, openConsoleFromMenu } from './support/connect';
import { openRedisBrowse, REDIS_DB0 } from './support/redisFixture';
import { expandRow, findRow, openBrowseLeaf } from './support/tree';

// The list tables: the column grip, the cell stops of a stream row, and selection by the keys.

const REDIS_USER1_NS = `${REDIS_DB0}/namespace:user/namespace:1`;
const REDIS_BIGHASH = `${REDIS_USER1_NS}/key:user%3A1%3Abighash`;
const EDITOR = '[data-testid="cell-editor-panel"]';
const QUEUE = 'queue:orders-queue';

/** Presses each key and expects its row to hold the focus and alone be selected. */
async function movesSelect(page: UiPage, rows: UiLocator, moves: [key: string, at: number][]) {
  let was = 0;
  for (const [key, at] of moves) {
    await page.keyboard.press(key);
    await expect(rows.nth(at)).toBeFocused();
    await expect(rows.nth(at)).toHaveAttribute('aria-selected', 'true');
    await expect(rows.nth(was)).toHaveAttribute('aria-selected', 'false');
    was = at;
  }
}

async function openQueue(relaunch: Relaunch) {
  const { window: page } = await relaunch({ control: sqsControl, stream: sqsPorts });
  await connectFirst(page);
  await expandRow(page, '');
  await (await findRow(page, QUEUE)).dblclick();
  const view = page.locator(`[data-testid="stream-view"][data-path="${QUEUE}"]`);
  await view.locator('[data-testid="stream-poll"]').click();
  const rows = view.locator('[data-testid="stream-row"] [role="option"][data-nav-key]');
  await expect(rows).toHaveCount(5, { timeout: 15_000 });
  return { page, view, rows };
}

async function widthOf(cell: UiLocator): Promise<number> {
  return (await cell.boundingBox())?.width ?? 0;
}

test('stream column grip: grey hover, grey drag', async ({ relaunch }) => {
  const { page, view } = await openQueue(relaunch);
  const grip = view.locator('[data-testid="stream-column-resize-key"]');
  await grip.hover();
  await expect(grip).toHaveCSS('background-color', 'rgb(82, 82, 91)');
  const at = await center(grip);
  await page.mouse.down();
  await page.mouse.move(at.x + 30, at.y, { steps: 4 });
  // GPUI paints the drag over the grip: the pointer may leave it.
  const painted = otherDriver(page) ? grip.locator('[data-testid="resize-grip-drag"]') : grip;
  await expect(painted).toHaveCSS('background-color', 'rgb(142, 142, 151)');
  await page.mouse.up();
});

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
  await movesSelect(page, rows, [
    ['ArrowDown', 1],
    ['End', 4],
    ['Home', 0],
  ]);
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
  for (const path of [`${REDIS_DB0}/namespace:user`, REDIS_USER1_NS]) {
    await browse.locator(`[data-testid="browse-row"][data-path="${path}"]`).dblclick();
  }
  await openBrowseLeaf(page, REDIS_BIGHASH);
  const view = page.locator(`[data-testid="keyvalue-view"][data-path="${REDIS_BIGHASH}"]`);
  const rows = view.locator('[data-testid="keyvalue-row"]');
  await expect(rows.first().locator('[data-testid="keyvalue-field"]')).toBeVisible({
    timeout: 15_000,
  });
  await expect(rows.first().locator('[data-testid="keyvalue-value"]')).toBeVisible();

  await rows.first().focus();
  const last = (await rows.count()) - 1;
  await movesSelect(page, rows, [
    ['ArrowDown', 1],
    ['End', last],
    ['Home', 0],
  ]);
  await expect(view.locator('[data-testid="keyvalue-row"][tabindex="0"]')).toHaveCount(1);
  await expect(page.locator(EDITOR)).toHaveCount(0);
  await page.keyboard.press('Space');
  await expect(page.locator(EDITOR)).toBeVisible();
});

test('console key-value rows are selected by the keys', async ({ relaunch }) => {
  const exec = redisPorts.find((p) => p.op === DATA_OP.execute);
  if (!exec) throw new Error('redis fixture has no execute snapshot');
  const reply = exec.response as { pages: object[] };
  const page0 = { ...reply.pages[0], fields: ['alpha', 'bravo'], values: ['1', '2'] };
  const two = { ...exec, response: { ...reply, pages: [page0] } } as typeof exec;
  const ports = redisPorts.map((p) => (p === exec ? two : p));
  const { window: page } = await relaunch({ control: redisControl, stream: ports });
  await connectFirst(page);
  await expandRow(page, '');
  await openConsoleFromMenu(page, REDIS_DB0);
  const view = page.locator('[data-testid="console-view"]');
  await view.locator(part('editor-lines')).click();
  await page.keyboard.type('DBSIZE');
  await page.click('[data-testid="console-run-statement"]');
  const rows = view.locator('[data-testid="console-result-kv-row"]');
  await expect(rows).toHaveCount(2);

  await rows.first().focus();
  await movesSelect(page, rows, [['ArrowDown', 1]]);
});
