import type { Relaunch, UiPage } from '../../fixtures';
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
    stream: fixture.port,
  });
  await connectAndExpand(page, name, 'green');
  await (await findRow(page, COMPOSITE_PK_PATH)).dblclick();
  await expect(gridCell(page, 0, 'name')).toHaveText('tenant 1 / entity 1');
  return page;
}
