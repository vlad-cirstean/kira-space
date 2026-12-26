import type { ControlSnapshot } from '../../ipc/support/types';
import { expect, settle, studioTest as test, type UiPage } from '../fixtures';
import { calls } from '../support/ipcCalls';
import { IPC } from '../support/ipcChannels';
import { installClipboardSpy, lastClipboardWrite } from './support/clipboard';
import { connectAndExpand, connectionCreateArgs } from './support/connect';
import { newConnectionControl } from './support/connectionArgs';
import {
  ORDER_ITEMS_PATH,
  orderItemsFixture,
  postgresConnectionSummary,
} from './support/postgresFixture';
import { closeAllTabs } from './support/tabs';
import { openRowMenu } from './support/tree';

// The Definition tab's read: Refresh is held while one is out, a failure shows without retrying by
// itself, and a tab closed mid-read takes nothing with it.

const CONNECTION_ID = 'conn-definition-states';
const FIXTURE = orderItemsFixture(CONNECTION_ID);

const definition = (statement: string) => ({
  path: ORDER_ITEMS_PATH,
  kind: 'table' as const,
  qualifiedName: 'app.order_items',
  statements: [statement],
  language: 'sql' as const,
  origin: 'composed' as const,
  notes: [],
  constraints: [],
  documentSchema: null,
  sections: [],
  generatedAt: '2026-01-01T00:00:00.000Z',
});

const read = (refresh: boolean, rest: Partial<ControlSnapshot>): ControlSnapshot => ({
  channel: IPC.treeDefinition,
  args: { connectionId: CONNECTION_ID, path: ORDER_ITEMS_PATH, refresh, tabId: null },
  ...rest,
});
const ok = { response: { definition: definition('CREATE TABLE a ()'), source: 'server' } };
const FAILED = { error: { code: 'E_QUERY', message: 'definition read failed' } };

const base: ControlSnapshot[] = [
  ...newConnectionControl(
    connectionCreateArgs('Definition States', 'blue'),
    postgresConnectionSummary(CONNECTION_ID, 'Definition States', 'blue'),
  ),
  ...FIXTURE.control,
];

async function openDefinition(page: UiPage) {
  await openRowMenu(page, ORDER_ITEMS_PATH);
  await page.click('[data-testid="menu-item-open-definition"]');
  const view = page.locator('[data-testid="definition-view"]');
  await expect(view).toBeVisible();
  return view;
}

test('Refresh is held while the read is out', async ({ relaunch }) => {
  const { window: page, control } = await relaunch({
    control: [...base, read(false, ok), read(true, { ...ok, hold: true })],
    stream: FIXTURE.port,
  });
  await connectAndExpand(page, 'Definition States', 'blue');
  await openDefinition(page);
  const refresh = page.locator('[data-testid="definition-refresh"]');
  await expect(refresh).toBeEnabled();

  await refresh.click();
  await expect(refresh).toBeDisabled();
  control.release(IPC.treeDefinition);
  await expect(refresh).toBeEnabled();
  expect(calls(control, IPC.treeDefinition)).toHaveLength(2);
});

test('a failed read shows its error, asks once, and Refresh clears it', async ({ relaunch }) => {
  const { window: page, control } = await relaunch({
    control: [...base, read(false, FAILED), read(true, ok)],
    stream: FIXTURE.port,
  });
  await connectAndExpand(page, 'Definition States', 'blue');
  await openDefinition(page);
  const error = page.locator('[data-testid="definition-error"]');
  await expect(error).toContainText('definition read failed');
  await settle(page, 'a failed read must not repeat by itself', 300);
  expect(calls(control, IPC.treeDefinition)).toHaveLength(1);

  await page.click('[data-testid="definition-refresh"]');
  await expect(error).toHaveCount(0);
  await expect(page.locator('[data-testid="definition-refresh"]')).toBeEnabled();
  expect(calls(control, IPC.treeDefinition)).toHaveLength(2);
});

test('a tab closed while its read is out reopens and reads again', async ({
  relaunch,
  consoleErrors,
}) => {
  const { window: page, control } = await relaunch({
    control: [...base, read(false, { ...ok, hold: true }), read(false, ok)],
    stream: FIXTURE.port,
  });
  await connectAndExpand(page, 'Definition States', 'blue');
  await openDefinition(page);
  await closeAllTabs(page);
  control.release(IPC.treeDefinition);

  await openDefinition(page);
  await expect(page.locator('[data-testid="definition-refresh"]')).toBeEnabled();
  await expect(page.locator('[data-testid="definition-error"]')).toHaveCount(0);
  expect(consoleErrors).toEqual([]);
});

test('Copy name on a column copies it and announces it', async ({ relaunch }) => {
  const { window: page } = await relaunch({
    control: [...base, read(false, ok)],
    stream: FIXTURE.port,
  });
  await connectAndExpand(page, 'Definition States', 'blue');
  const view = await openDefinition(page);
  await installClipboardSpy(page);
  const column = view
    .locator('[data-testid="definition-columns"]')
    .locator('[data-testid="definition-row"]')
    .filter({ hasText: 'order_id' });
  await column.click({ button: 'right' });
  await page.click('[data-testid="menu-item-copy-name"]');
  await expect.poll(() => lastClipboardWrite(page)).toBe('order_id');
  await expect(page.locator('[data-testid="app-live-region"]')).toHaveText('Copied name');
});
