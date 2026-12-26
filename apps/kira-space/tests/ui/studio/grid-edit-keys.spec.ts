import type { UiPage } from '../../fixtures';
import { expect, studioTest as test } from '../fixtures';
import { openCompositePk } from './support/compositePk';
import { gridCell } from './support/grid';

const ID = 'conn-grid-edit-keys';

async function expectSelected(page: UiPage, row: number, columns: readonly string[]) {
  for (const column of ['tenant_id', 'entity_id', 'name']) {
    const cell = gridCell(page, row, column);
    if (columns.includes(column)) await expect(cell).toHaveAttribute('data-selected', 'true');
    else await expect(cell).not.toHaveAttribute('data-selected', 'true');
  }
}

test('Tab and Shift+Tab in the cell editor commit the value and step', async ({ relaunch }) => {
  const page = await openCompositePk(relaunch, ID, 'Edit Keys DB');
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
