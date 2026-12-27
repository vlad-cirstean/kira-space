import { controlSnapshots, portSnapshots } from '../../../ipc/mysql/mysql.fixture';
import type { ControlSnapshot } from '../../../ipc/support/types';
import { expect, studioTest as test } from '../../fixtures';
import {
  capturedPath,
  connectAndCheckVersion,
  filterByFirstId,
  runSelectOne,
} from '../support/ipcSql';
import { expandRow, findRow } from '../support/tree';

const DB_PATH = capturedPath(controlSnapshots as ControlSnapshot[], 'kira_test');
const ORDER_ITEMS_PATH = capturedPath(controlSnapshots as ControlSnapshot[], 'order_items');

test('mysql (frontend, mocked IPC) — connect, tree, filter-by-value quoting, console', async ({
  relaunch,
  consoleErrors,
}) => {
  const { window: page, stream } = await relaunch({
    control: controlSnapshots,
    stream: portSnapshots,
  });

  await connectAndCheckVersion(page, /^MySQL 8\.4\./);

  await expandRow(page, '');
  const dbRow = await expandRow(page, DB_PATH);
  await expect(dbRow).toHaveAttribute('data-kind', 'database');
  const orderItemsRow = await findRow(page, ORDER_ITEMS_PATH);
  await expect(orderItemsRow).toHaveAttribute('data-kind', 'table');
  const routinesFolder = page.locator('[data-testid="tree-row"]', { hasText: 'Routines' });
  await expect(routinesFolder).toBeVisible();

  const { idValue } = await filterByFirstId(page, await findRow(page, ORDER_ITEMS_PATH));
  const whereInput = page.locator('[data-testid="filter-where-input"]');
  // The load-bearing assertion of this adapter split: backtick, not double-quote.
  await expect(whereInput).toHaveValue(`\`id\` = '${idValue}'`);

  // The read request the filter actually produced, not only what it rendered.
  const ops = await stream.ops();
  const filteredRead = ops.find(
    (o) =>
      o.op === 'data:read' && (o.payload as { filter?: string }).filter === `\`id\` = '${idValue}'`,
  );
  expect(filteredRead).toBeTruthy();

  await whereInput.fill('');
  await whereInput.press('Enter');

  await runSelectOne(page, DB_PATH);

  expect(consoleErrors).toEqual([]);
});
