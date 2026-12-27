// Backend half: dbflow's SQLite journey asserts Go emits the event for every write.

import type { ControlSnapshot } from '../../ipc/support/types';
import { expect, settle, studioTest as test } from '../fixtures';
import { IPC } from '../support/ipcChannels';
import { emitEvent } from '../support/mockRuntime';
import { connectAndExpand, connectionCreateArgs, openConsoleFromMenu } from './support/connect';
import { newConnectionControl } from './support/connectionArgs';
import {
  ORDER_ITEMS_PATH,
  orderItemsFixture,
  postgresConnectionSummary,
} from './support/postgresFixture';

const CONNECTION_ID = 'conn-saved-sync';

test('a saved-queries change refetches the console menu once; reopening reads nothing', async ({
  relaunch,
}) => {
  const FIXTURE = orderItemsFixture(CONNECTION_ID);
  const SAVED = {
    kind: 'console' as const,
    id: 'saved-1',
    connectionId: CONNECTION_ID,
    path: ORDER_ITEMS_PATH,
    name: 'From another window',
    pinned: false,
    createdAt: '2026-01-01T00:00:00.000Z',
    usedAt: null,
    body: { text: 'SELECT 1;' },
  };
  const EDITED = { ...SAVED, name: 'Renamed elsewhere', body: { text: 'SELECT\n  1;' } };
  const LIST_ARGS = { connectionId: CONNECTION_ID, path: ORDER_ITEMS_PATH };
  const CONTROL: ControlSnapshot[] = [
    ...newConnectionControl(
      connectionCreateArgs('Saved DB', 'green'),
      postgresConnectionSummary(CONNECTION_ID, 'Saved DB', 'green'),
    ),
    ...FIXTURE.control,
    { channel: IPC.queriesListConsole, args: LIST_ARGS, response: [] },
    { channel: IPC.queriesListConsole, args: LIST_ARGS, response: [SAVED] },
    { channel: IPC.queriesListConsole, args: LIST_ARGS, response: [EDITED] },
  ];
  const { window: page, control } = await relaunch({ control: CONTROL, stream: FIXTURE.port });
  await connectAndExpand(page, 'Saved DB', 'green');
  await openConsoleFromMenu(page, ORDER_ITEMS_PATH);

  const reads = () => control.log().filter((e) => e.channel === IPC.queriesListConsole).length;
  const toggle = page.locator('[data-testid="console-saved-toggle"]');
  const entries = page.locator('[data-testid="console-saved-entry"]');

  await toggle.click();
  await expect(page.locator('[data-testid="console-saved-menu"]')).toBeVisible();
  await toggle.click();
  await settle(page, 'a reopen would draw in the next frame');
  await expect(page.locator('[data-testid="console-saved-menu"]')).toHaveCount(0);

  await toggle.click();
  await expect(page.locator('[data-testid="console-saved-menu"]')).toBeVisible();
  await expect(entries).toHaveCount(0);
  expect(reads()).toBe(1);
  await page.keyboard.press('Escape');

  await toggle.click();
  await expect(page.locator('[data-testid="console-saved-menu"]')).toBeVisible();
  await expect(entries).toHaveCount(0);
  expect(reads()).toBe(1);
  await page.keyboard.press('Escape');

  await emitEvent(page, IPC.savedQueriesChanged, {
    connectionId: CONNECTION_ID,
    kind: 'console',
  });
  await toggle.click();
  await expect(entries).toHaveCount(1);
  await expect(entries.first()).toContainText('From another window');
  expect(reads()).toBe(2);
  await page.keyboard.press('Escape');

  await toggle.click();
  await expect(entries).toHaveCount(1);
  expect(reads()).toBe(2);
  await page.keyboard.press('Escape');

  await emitEvent(page, IPC.savedQueriesChanged, {
    connectionId: CONNECTION_ID,
    kind: 'console',
  });
  await toggle.click();
  await expect(entries).toHaveCount(1);
  await expect(entries.first()).toContainText(EDITED.name);
  await expect(entries.first()).not.toContainText(SAVED.name);
  expect(reads()).toBe(3);
});
