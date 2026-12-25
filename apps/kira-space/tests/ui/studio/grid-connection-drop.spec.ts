import { DATA_OP } from '@shared/protocol/dataOps';
import type { ControlSnapshot, PortSnapshot } from '../../ipc/support/types';
import { expect, studioTest as test } from '../fixtures';
import { expectWrapsSelection } from '../support/wrapSelection';
import { connectAndExpand, connectionCreateArgs } from './support/connect';
import { newConnectionControl } from './support/connectionArgs';
import { gridCell } from './support/grid';
import {
  COMPOSITE_PK_PATH,
  compositePkConnectAndOpen,
  connectionsDisconnectSnapshot,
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
  await expect(page.locator('[data-testid="cell-editor-panel"]')).toContainText(
    'Connection lost',
    1_000,
    true,
  );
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
