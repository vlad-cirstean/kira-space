import type { PortSnapshot } from '../../ipc/support/types';
import { expect, studioTest as test, type UiPage } from '../fixtures';
import { primaryChord } from './support/chord';
import { expectInsertTab, openCompositePk } from './support/compositePk';
import { commitSnapshots, readSnapshot } from './support/engineFixture';
import { gridCell, gutterCell, insertRow, nullMarker } from './support/grid';
import {
  COMPOSITE_PK_COLUMNS,
  COMPOSITE_PK_PATH,
  compositePkConnectAndOpen,
} from './support/postgresFixture';

const ID = 'conn-grid-edit-keys';

const readOf = (rows: string[][]): PortSnapshot =>
  readSnapshot(ID, COMPOSITE_PK_PATH, {
    kind: 'tabular',
    columns: COMPOSITE_PK_COLUMNS,
    rows,
    position: {
      offset: 0,
      pageSize: 100,
      hasMore: false,
      nextToken: null,
      prevToken: null,
      strategy: 'keyset',
    },
    truncatedCells: 0,
  });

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

test('opening a cell selects its value', async ({ relaunch }) => {
  const page = await openCompositePk(relaunch, ID, 'Edit Keys DB');
  await gridCell(page, 0, 'entity_id').dblclick();
  await page.keyboard.type('7');
  await expect(page.locator('[data-testid="grid-cell-input"]')).toHaveValue('7');
});

test('Tab in the grid steps through each row and its gutter', async ({ relaunch }) => {
  const page = await openCompositePk(relaunch, ID, 'Edit Keys DB');
  const all = ['tenant_id', 'entity_id', 'name'];
  await gridCell(page, 0, 'entity_id').click();
  await page.keyboard.press('Tab');
  await expectSelected(page, 0, ['name']);
  await page.keyboard.press('Tab');
  await expectSelected(page, 1, all);
  await page.keyboard.press('Tab');
  await expectSelected(page, 1, ['tenant_id']);
  await page.keyboard.press('Shift+Tab');
  await expectSelected(page, 1, all);
  await page.keyboard.press('Shift+Tab');
  await expectSelected(page, 0, ['name']);
});

test('duplicate needs a row selection; insert cells are blank inputs', async ({ relaunch }) => {
  const page = await openCompositePk(relaunch, ID, 'Edit Keys DB');
  const duplicate = await primaryChord(page, 'd');

  await gridCell(page, 0, 'name').click();
  await page.keyboard.press(duplicate);
  await gridCell(page, 1, 'name').click();
  await expect(insertRow(page)).toHaveCount(0);

  await gutterCell(page, 0).click();
  await page.keyboard.press(duplicate);
  await expect(insertRow(page)).toHaveCount(1);

  await page.click('[data-testid="toolbar-add-row"]');
  await expect(insertRow(page)).toHaveCount(2);
  await expect(gutterCell(page, 4)).toHaveText('+');
  const blank = insertRow(page).nth(1);
  await expect(nullMarker(blank)).toHaveCount(0);

  await expectInsertTab(page, blank);
});

test('a refresh of the same page keeps the selection', async ({ relaunch }) => {
  const page = await openCompositePk(relaunch, ID, 'Edit Keys DB');
  await gridCell(page, 2, 'name').click();
  await page.click('[data-testid="toolbar-refresh"]');
  await expect(gridCell(page, 2, 'name')).toHaveText('tenant 2 / entity 1');
  await expectSelected(page, 2, ['name']);
});

test('a save that removes the selected row selects no other record', async ({ relaunch }) => {
  const page = await openCompositePk(relaunch, ID, 'Edit Keys DB', [
    ...compositePkConnectAndOpen(ID).port,
    ...commitSnapshots(ID, COMPOSITE_PK_PATH, [
      {
        kind: 'delete',
        key: { tenant_id: '1', entity_id: '2' },
        expect: { tenant_id: '1', entity_id: '2', name: 'tenant 1 / entity 2' },
      },
    ]),
    readOf([
      ['1', '1', 'tenant 1 / entity 1'],
      ['2', '1', 'tenant 2 / entity 1'],
    ]),
  ]);
  const remove = page.locator('[data-testid="toolbar-delete-row"]');
  await gutterCell(page, 1).click();
  await remove.click();
  await page.click('[data-testid="toolbar-commit-changes"]');

  await expect(gridCell(page, 1, 'name')).toHaveText('tenant 2 / entity 1', { timeout: 15_000 });
  await expectSelected(page, 1, []);
  await expect(remove).toBeDisabled();
  await page.keyboard.press('Delete');
  await expect(page.locator('[data-testid="toolbar-commit-changes"]')).toHaveCount(0);
});

test('a refresh that moves the selected record keeps it selected', async ({ relaunch }) => {
  const page = await openCompositePk(relaunch, ID, 'Edit Keys DB', [
    ...compositePkConnectAndOpen(ID).port,
    readOf([
      ['0', '1', 'tenant 0 / entity 1'],
      ['1', '1', 'tenant 1 / entity 1'],
      ['1', '2', 'tenant 1 / entity 2'],
      ['2', '1', 'tenant 2 / entity 1'],
    ]),
  ]);
  await gridCell(page, 1, 'name').click();
  await page.click('[data-testid="toolbar-refresh"]');
  await expect(gridCell(page, 0, 'name')).toHaveText('tenant 0 / entity 1');
  await expectSelected(page, 1, []);
  await expectSelected(page, 2, ['name']);
});
