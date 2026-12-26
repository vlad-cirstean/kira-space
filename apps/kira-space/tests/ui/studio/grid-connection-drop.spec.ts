import { DATA_OP } from '@shared/protocol/dataOps';
import type { ControlSnapshot, PortSnapshot } from '../../ipc/support/types';
import { expect, type Relaunch, settle, studioTest as test, type UiPage } from '../fixtures';
import { calls } from '../support/ipcCalls';
import { IPC } from '../support/ipcChannels';
import { emitWailsEvent } from '../support/mockRuntime';
import { expectWrapsSelection } from '../support/wrapSelection';
import { connectAndExpand, connectionCreateArgs } from './support/connect';
import { newConnectionControl } from './support/connectionArgs';
import { swapSession } from './support/connectionState';
import { gridCell } from './support/grid';
import {
  COMPOSITE_PK_PATH,
  compositePkConnectAndOpen,
  connectionsDisconnectSnapshot,
  POSTGRES_CAPS,
  postgresConnectionSummary,
} from './support/postgresFixture';
import { assertTooltipShows } from './support/tooltip';
import { findRow, openRowMenu } from './support/tree';

const CONNECTION_ID = 'conn-grid-drop';
const FIXTURE = compositePkConnectAndOpen(CONNECTION_ID);
const CONTROL: ControlSnapshot[] = [
  ...newConnectionControl(
    connectionCreateArgs('Drop DB', 'green'),
    postgresConnectionSummary(CONNECTION_ID, 'Drop DB', 'green'),
  ),
  ...FIXTURE.control,
  connectionsDisconnectSnapshot(CONNECTION_ID),
];
const PORT: PortSnapshot[] = FIXTURE.port;

test('a dropped connection keeps the page read-only and staged edits survive the reconnect', async ({
  relaunch,
}) => {
  const { window: page, stream } = await relaunch({ control: CONTROL, stream: PORT });
  await connectAndExpand(page, 'Drop DB', 'green');
  await (await findRow(page, COMPOSITE_PK_PATH)).dblclick();
  await expect(gridCell(page, 0, 'name')).toBeVisible();

  await gridCell(page, 0, 'name').dblclick();
  await expectWrapsSelection(page, page.locator('[data-testid="grid-cell-input"]'));
  await page.locator('[data-testid="grid-cell-input"]').fill('first edit');
  await page.keyboard.press('Enter');
  await gridCell(page, 1, 'name').dblclick();
  await page.locator('[data-testid="grid-cell-input"]').fill('open edit');

  await openRowMenu(page, '');
  await page.click('[data-testid="menu-item-disconnect"]');

  await expect(page.locator('[data-testid="grid-stale"]')).toBeVisible();
  await expect(page.locator('[data-testid="reconnect-panel"]')).toHaveCount(0);
  await expect(gridCell(page, 0, 'name')).toBeVisible();
  await expect(page.locator('[data-testid="pending-count-chip"]')).toHaveText('2 rows pending');
  await expect(page.locator('[data-testid="grid-cell-input"]')).toHaveCount(0);

  await gridCell(page, 2, 'name').click();
  await expect(page.locator('[data-testid="cell-editor-panel"]')).toContainText('Connection lost');
  await gridCell(page, 2, 'name').dblclick();
  await expect(page.locator('[data-testid="grid-cell-input"]')).toHaveCount(0);
  await expect(page.locator('[data-testid="toolbar-commit-changes"]')).toBeDisabled();
  await expect(page.locator('[data-testid="toolbar-preview-command"]')).toBeDisabled();
  await expect(page.locator('[data-testid="toolbar-add-row"]')).toBeDisabled();
  const deleteRow = page.locator('[data-testid="toolbar-delete-row"]');
  await expect(deleteRow).toBeDisabled();
  await assertTooltipShows(page, deleteRow, 'Connection lost', 1_000, true);
  await expect(page.locator('[data-testid="toolbar-discard-changes"]')).toBeEnabled();
  await expect(page.locator('[data-testid="grid-writable-badge"]')).toHaveText('Read-only');

  await page.click('[data-testid="grid-stale-reconnect"]');
  await expect(page.locator('[data-testid="grid-stale"]')).toHaveCount(0);
  await expect(page.locator('[data-testid="toolbar-commit-changes"]')).toBeEnabled();
  await expect(page.locator('[data-testid="pending-count-chip"]')).toHaveText('2 rows pending');

  expect((await stream.ops()).filter((o) => o.op === DATA_OP.mutate)).toHaveLength(0);
});

async function openGrid(relaunch: Relaunch, stream: PortSnapshot[] = PORT) {
  const started = await relaunch({ control: CONTROL, stream });
  const page = started.window;
  await connectAndExpand(page, 'Drop DB', 'green');
  await (await findRow(page, COMPOSITE_PK_PATH)).dblclick();
  await expect(gridCell(page, 0, 'name')).toBeVisible();
  const reads = async () =>
    (await started.stream.ops()).filter((o) => o.op === DATA_OP.read).length;
  const connects = () => calls(started.control, IPC.connectionsConnect).length;
  return { ...started, page, reads, connects };
}

async function disconnect(page: UiPage): Promise<void> {
  await openRowMenu(page, '');
  await page.click('[data-testid="menu-item-disconnect"]');
  await expect(page.locator('[data-testid="grid-stale"]')).toBeVisible();
}

test('a new session leaves the page stale until Reconnect reads it, without a connect', async ({
  relaunch,
}) => {
  const { page, reads, connects } = await openGrid(relaunch);
  await gridCell(page, 0, 'name').dblclick();
  await page.locator('[data-testid="grid-cell-input"]').fill('staged');
  await page.keyboard.press('Enter');
  const connected = connects();

  await swapSession(page, CONNECTION_ID, POSTGRES_CAPS);
  await expect(page.locator('[data-testid="grid-stale"]')).toBeVisible();
  await expect(page.locator('[data-testid="toolbar-commit-changes"]')).toBeDisabled();
  await settle(page, 'a new session must not read by itself', 300);
  expect(await reads()).toBe(1);

  await page.click('[data-testid="grid-stale-reconnect"]');
  await expect(page.locator('[data-testid="grid-stale"]')).toHaveCount(0);
  await expect(page.locator('[data-testid="toolbar-commit-changes"]')).toBeEnabled();
  await expect.poll(reads).toBe(2);
  expect(connects()).toBe(connected);
});

test('a reconnect whose read fails keeps the old rows', async ({ relaunch }) => {
  const read = FIXTURE.port[0];
  const failed: PortSnapshot = {
    ...read,
    response: undefined,
    error: { code: 'E_QUERY', message: 'read timed out' },
  };
  const { page } = await openGrid(relaunch, [read, failed]);
  await disconnect(page);
  await page.click('[data-testid="grid-stale-reconnect"]');
  await expect(page.locator('[data-testid="error-strip"]')).toContainText('read timed out');
  await expect(gridCell(page, 0, 'name')).toBeVisible();
});

test('a connect that answers with an error keeps the page and its strip', async ({ relaunch }) => {
  const { page, control, reads, connects } = await openGrid(relaunch);
  await disconnect(page);
  control.respond(IPC.connectionsConnect, {
    connectionId: CONNECTION_ID,
    status: 'error',
    serverVersion: null,
    error: 'connection refused',
    since: 1735689600003,
    caps: null,
  });
  const connected = connects();

  await page.click('[data-testid="grid-stale-reconnect"]');
  await expect.poll(connects).toBe(connected + 1);
  await settle(page, 'a failed connect must not read', 300);
  await expect(page.locator('[data-testid="grid-stale"]')).toBeVisible();
  await expect(gridCell(page, 0, 'name')).toBeVisible();
  expect(await reads()).toBe(1);
});

test('Refresh while disconnected connects once, then reads once', async ({ relaunch }) => {
  const { page, reads, connects } = await openGrid(relaunch);
  await disconnect(page);
  const connected = connects();

  await page.click('[data-testid="toolbar-refresh"]');
  await expect(page.locator('[data-testid="grid-stale"]')).toHaveCount(0);
  await expect.poll(reads).toBe(2);
  await settle(page, 'no second read or connect may follow', 300);
  expect(await reads()).toBe(2);
  expect(connects()).toBe(connected + 1);
});

// F5 is the window's own key on GPUI and a native menu accelerator on the web.
async function refreshShortcut(page: UiPage): Promise<void> {
  if (process.env.KIRA_UI_DRIVER === 'gpui') await page.keyboard.press('F5');
  else await emitWailsEvent(page, IPC.viewRefresh, undefined);
}

test('F5 while disconnected connects once, then reads once', async ({ relaunch }) => {
  const { page, reads, connects } = await openGrid(relaunch);
  await disconnect(page);
  const connected = connects();
  await gridCell(page, 0, 'name').click();

  await refreshShortcut(page);
  await expect(page.locator('[data-testid="grid-stale"]')).toHaveCount(0);
  await expect.poll(reads).toBe(2);
  await settle(page, 'no second read or connect may follow', 300);
  expect(await reads()).toBe(2);
  expect(connects()).toBe(connected + 1);
});

test('the first read of a restored tab survives its own reconnect', async ({ relaunch }) => {
  const { window: page, stream } = await relaunch({
    control: [
      ...FIXTURE.control,
      {
        channel: IPC.connectionsList,
        response: [postgresConnectionSummary(CONNECTION_ID, 'Drop DB', 'green')],
      },
      {
        channel: IPC.tabsList,
        response: [
          {
            id: 'tab-restored-data',
            connectionId: CONNECTION_ID,
            workspaceId: null,
            path: COMPOSITE_PK_PATH,
            kind: 'data',
            order: 0,
            active: true,
            state: {},
          },
        ],
      },
    ],
    stream: [{ ...FIXTURE.port[0], hold: true }],
  });

  await page.click('[data-testid="reconnect-load"]');
  await expect(page.locator('[data-testid="toolbar-stop"]')).toBeEnabled();
  await settle(page, 'the reconnect must not start a second read', 300);
  await expect(page.locator('[data-testid="toolbar-stop"]')).toBeEnabled();
  await stream.release();
  await expect(gridCell(page, 0, 'name')).toBeVisible({ timeout: 15_000 });
  expect((await stream.ops()).filter((o) => o.op === DATA_OP.read)).toHaveLength(1);
});
