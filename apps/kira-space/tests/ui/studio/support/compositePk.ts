import type { PortSnapshot } from '../../../ipc/support/types';
import type { Relaunch, UiLocator, UiPage } from '../../fixtures';
import { expect } from '../../fixtures';
import { connectAndExpand, connectionCreateArgs } from './connect';
import { newConnectionControl } from './connectionArgs';
import { gridCell } from './grid';
import {
  COMPOSITE_PK_PATH,
  compositePkConnectAndOpen,
  postgresConnectionSummary,
} from './postgresFixture';
import { findRow } from './tree';

/** Launches, connects and opens the three-row composite key table. */
export async function openCompositePk(
  relaunch: Relaunch,
  connectionId: string,
  name: string,
  stream?: PortSnapshot[],
): Promise<UiPage> {
  const fixture = compositePkConnectAndOpen(connectionId);
  const { window: page } = await relaunch({
    control: [
      ...newConnectionControl(
        connectionCreateArgs(name),
        postgresConnectionSummary(connectionId, name, 'green'),
      ),
      ...fixture.control,
    ],
    stream: stream ?? fixture.port,
  });
  await connectAndExpand(page, name, 'green');
  await (await findRow(page, COMPOSITE_PK_PATH)).dblclick();
  await expect(gridCell(page, 0, 'name')).toHaveText('tenant 1 / entity 1');
  return page;
}

/** Types into the first insert cell and tabs on: the next input opens. */
export async function expectInsertTab(page: UiPage, row: UiLocator): Promise<void> {
  const cellOf = (column: string) =>
    row.locator(`[data-testid="grid-cell-insert"][data-column="${column}"]`);
  await cellOf('tenant_id').click();
  await page.keyboard.type('9');
  await page.keyboard.press('Tab');
  await page.keyboard.type('8');
  await page.keyboard.press('Tab');
  await expect(cellOf('tenant_id')).toHaveText('9');
  await expect(cellOf('entity_id')).toHaveText('8');
}
