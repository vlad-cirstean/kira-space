import { controlSnapshots, portSnapshots } from '../../../ipc/clickhouse/clickhouse.fixture';
import type { ControlSnapshot } from '../../../ipc/support/types';
import { expect, part, studioTest as test } from '../../fixtures';
import {
  capturedPath,
  connectAndCheckVersion,
  filterByFirstId,
  runSelectOne,
} from '../support/ipcSql';
import { assertTooltipShows } from '../support/tooltip';
import { expandRow, findRow, openRowMenu } from '../support/tree';

// Clickhouse's frontend half, same shape as mysql's.

const DB_PATH = capturedPath(controlSnapshots as ControlSnapshot[], 'kira_test', 'database');
const ORDER_ITEMS_PATH = capturedPath(
  controlSnapshots as ControlSnapshot[],
  'order_items',
  'table',
);

test('clickhouse (frontend, mocked IPC) — tree, filter-by-value quoting, delete gating, definition, console', async ({
  relaunch,
  consoleErrors,
}) => {
  const { window: page, stream } = await relaunch({
    control: controlSnapshots,
    stream: portSnapshots,
  });

  await connectAndCheckVersion(page, /^ClickHouse 2\d\./);

  await expandRow(page, '');
  const dbRow = await expandRow(page, DB_PATH);
  await expect(dbRow).toHaveAttribute('data-kind', 'database');
  const orderItemsRow = await findRow(page, ORDER_ITEMS_PATH);
  await expect(orderItemsRow).toHaveAttribute('data-kind', 'table');
  const viewsFolder = await findRow(page, `${DB_PATH}#view`);
  await expect(viewsFolder).toBeVisible();
  await expect(viewsFolder).toContainText('Views');
  const matviewsFolder = await findRow(page, `${DB_PATH}#matview`);
  await expect(matviewsFolder).toBeVisible();
  await expect(matviewsFolder).toContainText('Materialized views');
  await expect(
    page.locator('[data-testid="tree-row"]').filter({ hasText: 'INFORMATION_SCHEMA' }),
  ).toHaveCount(0);

  const { idCell, idValue } = await filterByFirstId(page, await findRow(page, ORDER_ITEMS_PATH));
  const whereInput = page.locator('[data-testid="filter-where-input"]');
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

  const addRowButton = page.locator('[data-testid="toolbar-add-row"]');
  await expect(addRowButton).toBeEnabled();
  const deleteRowButton = page.locator('[data-testid="toolbar-delete-row"]');
  await expect(deleteRowButton).toBeDisabled();
  await assertTooltipShows(page, deleteRowButton, /doesn’t support deleting rows/, 1_000, true);

  await idCell.dblclick();
  await expect(page.locator('[data-testid="grid-cell-input"]')).toHaveCount(0);

  await openRowMenu(page, ORDER_ITEMS_PATH);
  await page.click('[data-testid="menu-item-open-definition"]');
  const definitionView = page.locator('[data-testid="definition-view"]');
  await expect(definitionView).toBeVisible();
  const tableSection = page.locator(
    '[data-testid="definition-properties"][data-title="Table properties"]',
  );
  await expect(tableSection).toBeVisible();
  await expect(tableSection).toContainText('MergeTree');
  await expect(tableSection).toContainText('Sorting key');
  await expect(page.locator(part('grid-header-key'), { hasText: 'PK' })).toHaveCount(0);

  await runSelectOne(page, DB_PATH);

  expect(consoleErrors).toEqual([]);
});
