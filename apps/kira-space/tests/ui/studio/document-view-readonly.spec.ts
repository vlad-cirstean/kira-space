import type { Locator, Page } from '@playwright/test';
import type { ControlSnapshot } from '../../ipc/support/types';
import { expect, studioTest as test } from '../fixtures';
import { IPC } from '../support/ipcChannels';
import { createConnection } from './support/connect';
import {
  DB_PATH as MONGO_DB_PATH,
  mongoConnectionSummary,
  WIDGETS_PATH,
  widgetsFixture,
} from './support/mongoFixture';
import { connectionRow, expandRow, findRow, openRowMenu } from './support/tree';

// Mirrors tests/ui/mutations.spec.ts's and tooltips.spec.ts's own read-only-connection scenario for
// the data grid, applied to the document view instead.

const CONNECTION_ID = 'conn-doc-ro';
const CONNECTION_SUMMARY = {
  ...mongoConnectionSummary(CONNECTION_ID, 'Mongo RO', 'red'),
  readOnly: true,
};
const FIXTURE = widgetsFixture(CONNECTION_ID);

const CONTROL: ControlSnapshot[] = [
  { channel: IPC.connectionsList, response: [] },
  {
    channel: IPC.connectionsCreate,
    args: {
      name: 'Mongo RO',
      kind: 'mongodb',
      color: 'red',
      mode: 'fields',
      readOnly: true,
      host: '127.0.0.1',
      port: 27017,
      database: 'kira_test',
      username: 'kira',
      password: null,
      uri: null,
      options: {},
      preconnect: null,
      preconnectSidecar: false,
      preconnectDelaySec: 0,
      autoExplain: false,
      throttlePerSec: 0,
    },
    response: CONNECTION_SUMMARY,
  },
  ...FIXTURE.control,
];

const tooltip = (page: Page): Locator => page.locator('[data-slot="tooltip-content"]');

async function assertTooltipShows(
  page: Page,
  trigger: Locator,
  text: string | RegExp,
): Promise<void> {
  await trigger.hover();
  await expect(tooltip(page)).toBeVisible({ timeout: 3_000 });
  // toContainText, not toHaveText: reka's TooltipContent renders a visually-hidden a11y mirror
  // span alongside the visible text, so a bare .textContent read sees the text doubled.
  await expect(tooltip(page)).toContainText(text);
}

test('a read-only MongoDB connection disables Add/Edit/Delete on the document view', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({ control: CONTROL, stream: FIXTURE.port });

  await createConnection(page, 'mongodb', 'Mongo RO');

  const connRow = connectionRow(page);
  await expect(connRow).toBeVisible();
  await openRowMenu(page, '');
  await page.click('[data-testid="menu-item-connect"]');
  await expect(connRow.locator('.status-dot')).toHaveAttribute('data-status', 'connected', {
    timeout: 10_000,
  });
  await expandRow(page, '');
  await expandRow(page, MONGO_DB_PATH);

  await (await findRow(page, WIDGETS_PATH)).dblclick();
  const view = page.locator('[data-testid="document-view"]');
  await expect(view).toBeVisible();
  await expect(page.locator('[data-testid="document-row"]').first()).toBeVisible({
    timeout: 15_000,
  });

  // Relative positions, not pixel ones (data-view.spec.ts's own pattern), so a token or spacing
  // change still cannot break this.
  const pagerBox = await page.locator('[data-testid="document-pager"]').boundingBox();
  const pageSizeBox = await page.locator('[data-testid="document-page-size-picker"]').boundingBox();
  if (!pagerBox || !pageSizeBox) {
    throw new Error('document-pager or document-page-size-picker has no bounding box');
  }
  expect(pagerBox.x).toBeLessThan(pageSizeBox.x);

  const addButton = page.locator('[data-testid="document-add"]');
  await expect(addButton).toBeDisabled();
  // The disabled <button> itself receives no pointer events in Blink, so the never-disabled
  // wrapper <span> is the real trigger and hit target (tooltips.spec.ts's own pattern).
  await assertTooltipShows(page, addButton.locator('xpath=..'), 'Connection is read-only');

  const deleteButton = page.locator('[data-testid="document-delete"]').first();
  await expect(deleteButton).toBeDisabled();

  const editButton = page.locator('[data-testid="document-edit"]').first();
  await expect(editButton).toBeDisabled();
  await assertTooltipShows(page, editButton.locator('xpath=..'), 'Connection is read-only');
});
