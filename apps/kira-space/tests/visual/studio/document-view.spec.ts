import { expect, look, studioTest as test } from '../../ui/fixtures';
import { connectFirst, createConnection } from '../../ui/studio/support/connect';
import { mongoCreateArgs, newConnectionControl } from '../../ui/studio/support/connectionArgs';
import {
  DB_PATH,
  mongoConnectionSummary,
  WIDGETS_PATH,
  widgetsFixture,
} from '../../ui/studio/support/mongoFixture';
import { expandRow, findRow } from '../../ui/studio/support/tree';
import { settleFonts } from './support/settle';

const CONNECTION_ID = 'conn-visual-documents';
const SUMMARY = mongoConnectionSummary(CONNECTION_ID, 'VisualDocuments', 'red');
const FIXTURE = widgetsFixture(CONNECTION_ID);

test('document view at rest', async ({ relaunch }) => {
  const { window: page } = await relaunch({
    control: [
      ...newConnectionControl(mongoCreateArgs('VisualDocuments'), SUMMARY),
      ...FIXTURE.control,
    ],
    stream: FIXTURE.port,
  });
  await createConnection(page, 'mongodb', 'VisualDocuments');
  await connectFirst(page);
  await expandRow(page, '');
  await expandRow(page, DB_PATH);
  await (await findRow(page, WIDGETS_PATH)).dblclick();
  await expect(page.locator('[data-testid="document-row"]').first()).toBeVisible({
    timeout: 15_000,
  });

  await settleFonts(page);
  await look(page, 'document-view.png', { picture: false });
});
