import type { PortSnapshot } from '../../ipc/support/types';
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

// The row menu acts on the record under the pointer, also when a search hides rows above it.

const CONNECTION_ID = 'conn-record-safety';
const FIXTURE = compositePkConnectAndOpen(CONNECTION_ID);
const PORT: PortSnapshot[] = FIXTURE.port;

test('Edit from the cell menu under a row filter edits the clicked record', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({
    control: [
      ...newConnectionControl(
        connectionCreateArgs('Record DB', 'green'),
        postgresConnectionSummary(CONNECTION_ID, 'Record DB', 'green'),
      ),
      ...FIXTURE.control,
    ],
    stream: PORT,
  });
  await connectAndExpand(page, 'Record DB', 'green');
  await (await findRow(page, COMPOSITE_PK_PATH)).dblclick();
  await expect(gridCell(page, 0, 'name')).toBeVisible();

  await page.click('[data-testid="toolbar-search"]');
  await page.fill('[data-testid="search-input"]', 'entity 2|tenant 2');
  await page.click('[data-testid="search-regex"]');
  await page.click('[data-testid="search-filter-rows"]');
  await expect(gridCell(page, 0, 'name')).toHaveCount(0);

  await gridCell(page, 1, 'name').click({ button: 'right' });
  await page.click('[data-testid="menu-item-edit"]');
  await page.locator('[data-testid="grid-cell-input"]').fill('typed here');
  await page.keyboard.press('Enter');

  await expect(gridCell(page, 1, 'name')).toHaveText('typed here');
  await expect(gridCell(page, 2, 'name')).toHaveText('tenant 2 / entity 1');
});
