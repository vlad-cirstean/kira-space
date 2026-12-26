import type { UiPage } from '../../fixtures';
import { expect, studioTest as test } from '../fixtures';
import { connectAndExpand, connectionCreateArgs } from './support/connect';
import { newConnectionControl } from './support/connectionArgs';
import { gridCell } from './support/grid';
import {
  COMPOSITE_PK_PATH,
  compositePkConnectAndOpen,
  postgresConnectionSummary,
} from './support/postgresFixture';
import { findRow } from './support/tree';

const ID = 'conn-grid-edit-keys';
const FIXTURE = compositePkConnectAndOpen(ID);
const CONTROL = [
  ...newConnectionControl(
    connectionCreateArgs('Edit Keys DB'),
    postgresConnectionSummary(ID, 'Edit Keys DB', 'green'),
  ),
  ...FIXTURE.control,
];

async function openTable(page: UiPage) {
  await connectAndExpand(page, 'Edit Keys DB', 'green');
  await (await findRow(page, COMPOSITE_PK_PATH)).dblclick();
  await expect(gridCell(page, 0, 'name')).toHaveText('tenant 1 / entity 1');
}

async function expectSelected(page: UiPage, row: number, columns: readonly string[]) {
  for (const column of ['tenant_id', 'entity_id', 'name']) {
    const cell = gridCell(page, row, column);
    if (columns.includes(column)) await expect(cell).toHaveAttribute('data-selected', 'true');
    else await expect(cell).not.toHaveAttribute('data-selected', 'true');
  }
}

test('Tab and Shift+Tab in the cell editor commit the value and step', async ({ relaunch }) => {
  const { window: page } = await relaunch({ control: CONTROL, stream: FIXTURE.port });
  await openTable(page);
  const input = page.locator('[data-testid="grid-cell-input"]');

  await gridCell(page, 0, 'entity_id').dblclick();
  await input.fill('7');
  await page.keyboard.press('Tab');
  await expect(input).toHaveCount(0);
  await expect(gridCell(page, 0, 'entity_id')).toHaveText('7');
  await expect(gridCell(page, 0, 'entity_id')).toHaveAttribute('data-pending', 'true');
  await expectSelected(page, 0, ['name']);

  await gridCell(page, 0, 'name').dblclick();
  await input.fill('renamed');
  await page.keyboard.press('Shift+Tab');
  await expect(input).toHaveCount(0);
  await expect(gridCell(page, 0, 'name')).toHaveText('renamed');
  await expectSelected(page, 0, ['entity_id']);
});
