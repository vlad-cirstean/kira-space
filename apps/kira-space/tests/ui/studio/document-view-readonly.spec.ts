import type { ControlSnapshot, PortSnapshot } from '../../ipc/support/types';
import {
  expect,
  type Relaunch,
  studioTest as test,
  type UiLocator,
  type UiPage,
} from '../fixtures';
import { connectFirst, createConnection } from './support/connect';
import { mongoCreateArgs, newConnectionControl } from './support/connectionArgs';
import {
  DB_PATH as MONGO_DB_PATH,
  mongoConnectionSummary,
  WIDGETS_PATH,
  widgetsFixture,
} from './support/mongoFixture';
import { CUT_TIP } from './support/tooltip';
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

async function openWidgets(relaunch: Relaunch, stream: PortSnapshot[]): Promise<UiPage> {
  const { window: page } = await relaunch({ control: CONTROL, stream });
  await createConnection(page, 'mongodb', 'Mongo RO');
  await connectFirst(page);
  await expandRow(page, '');
  await expandRow(page, MONGO_DB_PATH);
  await (await findRow(page, WIDGETS_PATH)).dblclick();
  await expect(page.locator('[data-testid="document-row"]').first()).toBeVisible({
    timeout: 15_000,
  });
  return page;
}

test('a cut document says why it is cut', async ({ relaunch }) => {
  const [read] = structuredClone(FIXTURE.port);
  (read.response as { page: { cutRows?: number[] } }).page.cutRows = [0];
  const page = await openWidgets(relaunch, [read]);
  await assertTooltipShows(page, page.locator('[data-testid="document-truncated"]'), CUT_TIP);
});

test('the document find bar counts documents', async ({ relaunch }) => {
  const page = await openWidgets(relaunch, FIXTURE.port);
  await page.click('[data-testid="document-toolbar-search"]');
  await expect(page.locator('[data-testid="document-search-scope"]')).toContainText(
    /loaded documents?$/,
  );
});

test('a read-only MongoDB connection disables Add/Edit/Delete on the document view', async ({
  relaunch,
}) => {
  const page = await openWidgets(relaunch, FIXTURE.port);
  const view = page.locator('[data-testid="document-view"]');
  await expect(view).toBeVisible();

  const pagerBox = await page.locator('[data-testid="document-pager"]').boundingBox();
  const pageSizeBox = await page.locator('[data-testid="document-page-size-picker"]').boundingBox();
  if (!pagerBox || !pageSizeBox) {
    throw new Error('document-pager or document-page-size-picker has no bounding box');
  }
  expect(pagerBox.x).toBeLessThan(pageSizeBox.x);

  const addButton = page.locator('[data-testid="document-add"]');
  await expect(addButton).toBeDisabled();
  await assertTooltipShows(
    page,
    page.locator(':has(> [data-testid="document-add"])'),
    'Connection is read-only',
  );

  const deleteButton = page.locator('[data-testid="document-delete"]').first();
  await expect(deleteButton).toBeDisabled();

  const editButton = page.locator('[data-testid="document-edit"]').first();
  await expect(editButton).toBeDisabled();
  await assertTooltipShows(
    page,
    page.locator(':has(> [data-testid="document-edit"])').first(),
    'Connection is read-only',
  );
});
