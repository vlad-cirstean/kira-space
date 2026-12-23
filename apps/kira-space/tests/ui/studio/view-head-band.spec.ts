import { expect } from '@workbench/testing/ui/driver/expect';
import { style } from '@workbench/testing/ui/driver/web';
import type { ControlSnapshot } from '../../ipc/support/types';
import { studioTest as test } from '../fixtures';
import { hueBand } from '../support/adeV2';
import { IPC } from '../support/ipcChannels';
import { connectAndExpand, connectionCreateArgs } from './support/connect';
import {
  ORDER_ITEMS_PATH,
  orderItemsFixture,
  postgresConnectionSummary,
} from './support/postgresFixture';
import { connectionRow, findRow } from './support/tree';

const CONNECTION_ID = 'conn-band';
const FIXTURE = orderItemsFixture(CONNECTION_ID);
const SUMMARY = postgresConnectionSummary(CONNECTION_ID, 'Band DB', 'sky');

const CONTROL: ControlSnapshot[] = [
  { channel: IPC.connectionsList, response: [] },
  { channel: IPC.connectionsCreate, args: connectionCreateArgs('Band DB'), response: SUMMARY },
  ...FIXTURE.control,
];

test('a connection colour bands its data view head and tree rows, and leaves the engine icon ink', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({ control: CONTROL });
  await connectAndExpand(page, 'Band DB');
  const connRow = connectionRow(page);
  const sky = hueBand('sky');

  await page.mouse.move(2, 2);
  const deep = await findRow(page, ORDER_ITEMS_PATH);
  await expect(deep).toHaveAttribute('data-hue', 'sky');
  await expect(deep).toHaveCSS('background-color', sky.rest);
  await expect(connRow).toHaveAttribute('data-hue', 'sky');
  await expect(page.locator('[data-testid="tree-rail"]')).toHaveCount(0);

  await deep.click();
  await page.mouse.move(2, 2);
  await expect(deep).toHaveAttribute('aria-selected', 'true');
  await expect(deep).toHaveCSS('background-color', sky.hover);
  expect(await style(deep, 'box-shadow')).not.toBe('none');

  await deep.dblclick();
  const head = page.locator('[data-testid="view-head"]');
  await expect(head).toHaveAttribute('data-hue', 'sky');
  await expect(head).toHaveCSS('background-color', sky.rest);
  await expect(head.locator('[data-testid="conn-dot"]')).toHaveCount(0);
  await expect(page.locator('[data-testid="toolbar-rail"]')).toHaveCount(0);
  await expect(head.locator('.text-hue-sky').first()).toBeVisible();
});
