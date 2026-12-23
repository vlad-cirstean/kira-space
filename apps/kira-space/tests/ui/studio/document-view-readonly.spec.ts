import type { UiLocator, UiPage } from '@workbench/testing/ui/driver/api';
import { expect } from '@workbench/testing/ui/driver/expect';
import type { ControlSnapshot } from '../../ipc/support/types';
import { studioTest as test } from '../fixtures';
import { connectFirst, createConnection } from './support/connect';
import { mongoCreateArgs, newConnectionControl } from './support/connectionArgs';
import {
  DB_PATH as MONGO_DB_PATH,
  mongoConnectionSummary,
  WIDGETS_PATH,
  widgetsFixture,
} from './support/mongoFixture';
import { expandRow, findRow } from './support/tree';

const CONNECTION_ID = 'conn-doc-ro';
const CONNECTION_SUMMARY = {
  ...mongoConnectionSummary(CONNECTION_ID, 'Mongo RO', 'red'),
  readOnly: true,
};
const FIXTURE = widgetsFixture(CONNECTION_ID);

const CONTROL: ControlSnapshot[] = [
  ...newConnectionControl(mongoCreateArgs('Mongo RO'), CONNECTION_SUMMARY),
  ...FIXTURE.control,
];

const tooltip = (page: UiPage): UiLocator => page.locator('[data-slot="tooltip-content"]');

async function assertTooltipShows(
  page: UiPage,
  trigger: UiLocator,
  text: string | RegExp,
): Promise<void> {
  await trigger.hover();
  await expect(tooltip(page)).toBeVisible({ timeout: 3_000 });
  await expect(tooltip(page)).toContainText(text);
}

test('a read-only MongoDB connection disables Add/Edit/Delete on the document view', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({ control: CONTROL, stream: FIXTURE.port });

  await createConnection(page, 'mongodb', 'Mongo RO');

  await connectFirst(page);
  await expandRow(page, '');
  await expandRow(page, MONGO_DB_PATH);

  await (await findRow(page, WIDGETS_PATH)).dblclick();
  const view = page.locator('[data-testid="document-view"]');
  await expect(view).toBeVisible();
  await expect(page.locator('[data-testid="document-row"]').first()).toBeVisible({
    timeout: 15_000,
  });

  const pagerBox = await page.locator('[data-testid="document-pager"]').boundingBox();
  const pageSizeBox = await page.locator('[data-testid="document-page-size-picker"]').boundingBox();
  if (!pagerBox || !pageSizeBox) {
    throw new Error('document-pager or document-page-size-picker has no bounding box');
  }
  expect(pagerBox.x).toBeLessThan(pageSizeBox.x);

  const addButton = page.locator('[data-testid="document-add"]');
  await expect(addButton).toBeDisabled();
  await assertTooltipShows(page, addButton.locator('xpath=..'), 'Connection is read-only');

  const deleteButton = page.locator('[data-testid="document-delete"]').first();
  await expect(deleteButton).toBeDisabled();

  const editButton = page.locator('[data-testid="document-edit"]').first();
  await expect(editButton).toBeDisabled();
  await assertTooltipShows(page, editButton.locator('xpath=..'), 'Connection is read-only');
});
