import type { Page } from '@playwright/test';
import type { ControlSnapshot } from '../../ipc/support/types';
import { expect, look, studioTest as test } from '../../ui/fixtures';
import { connectFirst, createConnection } from '../../ui/studio/support/connect';
import { mariadbCreateArgs, newConnectionControl } from '../../ui/studio/support/connectionArgs';
import { gridCell } from '../../ui/studio/support/grid';
import {
  DB_PATH,
  mariadbConnectionSummary,
  ORDER_ITEMS_PATH,
  orderItemsFixture,
} from '../../ui/studio/support/mariadbFixture';
import { expandRow, findRow } from '../../ui/studio/support/tree';
import { settleFonts } from './support/settle';

const CONNECTION_ID = 'conn-visual-data-view';
const CONNECTION_SUMMARY = mariadbConnectionSummary(CONNECTION_ID, 'VisualDataView', 'amber');
const FIXTURE = orderItemsFixture(CONNECTION_ID);

const CONTROL: ControlSnapshot[] = [
  ...newConnectionControl(mariadbCreateArgs('VisualDataView'), CONNECTION_SUMMARY),
  ...FIXTURE.control,
];

async function connectAndOpenGrid(page: Page): Promise<void> {
  await createConnection(page, 'mariadb', 'VisualDataView');

  await connectFirst(page);
  await expandRow(page, '');
  await expandRow(page, DB_PATH);

  const row = await findRow(page, ORDER_ITEMS_PATH);
  await row.dblclick();
  await expect(page.locator('[data-testid="data-grid"]')).toBeVisible();
  await expect(page.locator('[data-testid="grid-row"]').first()).toBeVisible({ timeout: 15_000 });
}

test('data grid at rest (P6)', async ({ relaunch }) => {
  const { window: page } = await relaunch({ control: CONTROL, stream: FIXTURE.port });
  await connectAndOpenGrid(page);

  await settleFonts(page);
  await look(page, 'data-grid.png');
});

test('data grid with a filter typed', async ({ relaunch }) => {
  const { window: page } = await relaunch({ control: CONTROL, stream: FIXTURE.port });
  await connectAndOpenGrid(page);

  await page.locator('[data-testid="filter-where-input"]').fill('id <= 5');
  await settleFonts(page);
  await look(page, 'data-grid-filtered.png', { picture: false });
});

test('data grid with a cell open in the editor', async ({ relaunch }) => {
  const { window: page } = await relaunch({ control: CONTROL, stream: FIXTURE.port });
  await connectAndOpenGrid(page);

  await gridCell(page, 0, 'quantity').click();
  await expect(page.locator('[data-testid="cell-editor-panel"]')).toBeVisible();
  await settleFonts(page);
  await look(page, 'data-grid-cell-editor.png', { picture: false });
});
