import type { ControlSnapshot } from '../../ipc/support/types';
import { expect, studioTest as test } from '../fixtures';
import { hueBand } from '../support/adeV2';
import { IPC } from '../support/ipcChannels';
import { connectionCreateArgs, createConnection } from './support/connect';
import {
  ORDER_ITEMS_PATH,
  orderItemsFixture,
  postgresConnectionSummary,
} from './support/postgresFixture';
import { connectionRow, expandRow, findRow, openRowMenu } from './support/tree';

// P767. Frontend half of connfiles_test.go TestConnectionConfigFile (the connection `color` round
// trip): the stored colour paints the data view head and every row of the connection's tree group
// with its faint band. The head has no dot or line; the engine icon keeps its ink.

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
  await createConnection(page, 'postgres', 'Band DB');
  const connRow = connectionRow(page);
  await expect(connRow).toBeVisible();
  await openRowMenu(page, '');
  await page.click('[data-testid="menu-item-connect"]');
  await expect(connRow.locator('.status-dot')).toHaveAttribute('data-status', 'connected', {
    timeout: 10_000,
  });
  await expandRow(page, '');
  await expandRow(page, 'database:kira_test');
  await expandRow(page, 'database:kira_test/schema:app');
  const sky = hueBand('sky');

  // Tree: the connection row and a deep row share the rest band, no rail element.
  await page.mouse.move(2, 2);
  const deep = await findRow(page, ORDER_ITEMS_PATH);
  await expect(deep).toHaveAttribute('data-hue', 'sky');
  await expect(deep).toHaveCSS('background-color', sky.rest);
  await expect(connRow).toHaveAttribute('data-hue', 'sky');
  await expect(page.locator('[data-testid="tree-rail"]')).toHaveCount(0);

  // Selected: the hover band with a neutral inset ring.
  await deep.click();
  await page.mouse.move(2, 2);
  await expect(deep).toHaveAttribute('aria-selected', 'true');
  await expect(deep).toHaveCSS('background-color', sky.hover);
  expect(await deep.evaluate((el) => getComputedStyle(el).boxShadow)).not.toBe('none');

  // Head: band ground, no dot, no band line, engine icon still the ink.
  await deep.dblclick();
  const head = page.locator('[data-testid="view-head"]');
  await expect(head).toHaveAttribute('data-hue', 'sky');
  await expect(head).toHaveCSS('background-color', sky.rest);
  await expect(head.locator('[data-testid="conn-dot"]')).toHaveCount(0);
  await expect(page.locator('[data-testid="toolbar-rail"]')).toHaveCount(0);
  await expect(head.locator('.text-hue-sky').first()).toBeVisible();
});
