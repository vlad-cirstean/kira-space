import { DATA_OP } from '@shared/protocol/dataOps';
import { expect, settle, studioTest as test } from '../fixtures';
import { openConsoleFromMenu } from './support/connect';
import { connectPostgres, ITEMS_CONTROL, ITEMS_PORT } from './support/copyScenarios';
import { typeInto } from './support/editor';
import { ORDER_ITEMS_PATH } from './support/postgresFixture';
import { findRow } from './support/tree';

test('a chord pressed in a grid never runs the console behind it', async ({ relaunch }) => {
  const { window: page, stream } = await relaunch({ control: ITEMS_CONTROL, stream: ITEMS_PORT });
  await connectPostgres(page);

  await openConsoleFromMenu(page, ORDER_ITEMS_PATH);
  const view = page.locator('[data-testid="console-view"]');
  await typeInto(view, page, 'DELETE FROM app.order_items;');

  await (await findRow(page, ORDER_ITEMS_PATH)).dblclick();
  const grid = page.locator('[data-testid="data-grid"]');
  const cell = grid.locator('[data-testid="grid-cell"]').first();
  await expect(cell).toBeVisible();
  await cell.click();

  await page.keyboard.press('ControlOrMeta+Enter');
  await page.keyboard.press('ControlOrMeta+Shift+Enter');
  await settle(page, 'a hidden console must not run', 500);
  const executed = (await stream.ops()).filter((request) => request.op === DATA_OP.execute);
  expect(executed).toEqual([]);
});
