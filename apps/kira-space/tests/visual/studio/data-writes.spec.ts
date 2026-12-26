// The data views' editors and write dialogs, for the look compare only. No committed picture.
import type { ControlSnapshot, PortSnapshot } from '../../ipc/support/types';
import { expect, look, studioTest as test } from '../../ui/fixtures';
import {
  connectAndExpand,
  connectFirst,
  connectionCreateArgs,
  createConnection,
  openConsoleFromMenu,
} from '../../ui/studio/support/connect';
import {
  mariadbCreateArgs,
  mongoCreateArgs,
  newConnectionControl,
} from '../../ui/studio/support/connectionArgs';
import { typeInto } from '../../ui/studio/support/editor';
import { explainSnap } from '../../ui/studio/support/explainContract';
import { gridCell } from '../../ui/studio/support/grid';
import {
  DB_PATH,
  mariadbConnectionSummary,
  ORDER_ITEMS_PATH,
  orderItemsFixture,
} from '../../ui/studio/support/mariadbFixture';
import {
  mongoConnectionSummary,
  openWidgets,
  widgetsFixture,
} from '../../ui/studio/support/mongoFixture';
import * as pg from '../../ui/studio/support/postgresFixture';
import { openS3Browse, s3Control } from '../../ui/studio/support/s3Fixture';
import { expandRow, findRow } from '../../ui/studio/support/tree';
import { openRedisKey } from './support/redisKey';
import { settleFonts } from './support/settle';

test('data grid with a staged edit', async ({ relaunch }) => {
  const id = 'conn-visual-staged';
  const fixture = orderItemsFixture(id);
  const { window: page } = await relaunch({
    control: [
      ...newConnectionControl(
        mariadbCreateArgs('VisualStaged'),
        mariadbConnectionSummary(id, 'VisualStaged', 'amber'),
      ),
      ...fixture.control,
    ],
    stream: fixture.port,
  });
  await createConnection(page, 'mariadb', 'VisualStaged');
  await connectFirst(page);
  await expandRow(page, '');
  await expandRow(page, DB_PATH);
  await (await findRow(page, ORDER_ITEMS_PATH)).dblclick();
  await gridCell(page, 0, 'quantity').dblclick();
  await page.keyboard.press('Control+a');
  await page.keyboard.type('7');
  await page.keyboard.press('Enter');
  await settleFonts(page);
  await look(page, 'data-grid-staged.png', { picture: false });
});

test('redis string key with its editor open', async ({ relaunch }) => {
  const rows = { fields: ['value'], values: ['token-abc'] };
  const page = await openRedisKey(relaunch, 'string', rows, 64);
  await look(page, 'redis-string-key.png', { picture: false });
  await page.click('[data-testid="keyvalue-edit"]');
  await expect(page.locator('[data-testid="keyvalue-edit-input"]')).toBeVisible();
  await settleFonts(page);
  await look(page, 'redis-string-edit.png', { picture: false });
});

test('mongo document editor', async ({ relaunch }) => {
  const id = 'conn-visual-doc-edit';
  const fixture = widgetsFixture(id);
  const { window: page } = await relaunch({
    control: [
      ...newConnectionControl(
        mongoCreateArgs('Mongo Edit'),
        mongoConnectionSummary(id, 'Mongo Edit', 'green'),
      ),
      ...fixture.control,
    ],
    stream: fixture.port,
  });
  await openWidgets(page, 'Mongo Edit');
  await page.locator('[data-testid="document-edit"]').first().click();
  await expect(page.locator('[data-testid="document-edit-save"]')).toBeEnabled();
  await settleFonts(page);
  await look(page, 'document-editor.png', { picture: false });
});

test('console explain plan', async ({ relaunch }) => {
  const id = 'conn-visual-explain';
  const fixture = pg.orderItemsFixture(id);
  const control: ControlSnapshot[] = [
    ...newConnectionControl(
      connectionCreateArgs('Explain DB', 'green'),
      pg.postgresConnectionSummary(id, 'Explain DB', 'green'),
    ),
    ...fixture.control,
    explainSnap('pg#flagged'),
  ];
  const stream: PortSnapshot[] = fixture.port;
  const { window: page } = await relaunch({ control, stream });
  await connectAndExpand(page, 'Explain DB', 'green');
  await openConsoleFromMenu(page, pg.ORDER_ITEMS_PATH);
  const view = page.locator('[data-testid="console-view"]');
  await typeInto(view, page, 'SELECT count(*) FROM t JOIN c ON c.t_id = t.id WHERE cat > 3');
  await page.click('[data-testid="console-explain"]');
  await expect(view.locator('[data-testid="explain-issues"]')).toBeVisible();
  await settleFonts(page);
  await look(page, 'console-explain.png', { picture: false });
});

test('s3 upload dialog', async ({ relaunch }) => {
  const { window: page } = await relaunch({ control: s3Control, stream: [] });
  await openS3Browse(page);
  await page.click('[data-testid="browse-upload"]');
  await page.click('[data-testid="upload-choose-file"]');
  await expect(page.locator('[data-testid="upload-chosen-file"]')).toContainText('report.csv');
  await settleFonts(page);
  await look(page.locator('[data-testid="upload-dialog"]'), 's3-upload-dialog.png', {
    picture: false,
  });
});
