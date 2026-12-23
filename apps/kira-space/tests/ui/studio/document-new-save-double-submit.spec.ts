import { DATA_OP } from '@shared/protocol/dataOps';
import { expect } from '@workbench/testing/ui/driver/expect';
import type { ControlSnapshot, PortSnapshot } from '../../ipc/support/types';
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

// Regression: two Save clicks ran two `insertOne`s without `_id`, so both documents landed.

const CONNECTION_ID = 'conn-doc-save';
const FIXTURE = widgetsFixture(CONNECTION_ID);
const CONTROL: ControlSnapshot[] = [
  ...newConnectionControl(
    mongoCreateArgs('Mongo Save'),
    mongoConnectionSummary(CONNECTION_ID, 'Mongo Save', 'green'),
  ),
  ...FIXTURE.control,
];
const PORT: PortSnapshot[] = [
  ...FIXTURE.port,
  {
    op: DATA_OP.mutate,
    payload: {
      connectionId: CONNECTION_ID,
      path: WIDGETS_PATH,
      ops: [{ kind: 'insert', values: { $document: '{\n  \n}' } }],
    },
    response: { kind: 'mutate', affectedRows: 1 },
    delayMs: 1500,
  },
  {
    op: DATA_OP.invalidate,
    payload: { connectionId: CONNECTION_ID, path: WIDGETS_PATH },
    response: { kind: 'invalidate' },
  },
];

test('a double click on the new-document Save inserts once', async ({ relaunch }) => {
  const { window: page, stream } = await relaunch({ control: CONTROL, stream: PORT });

  await createConnection(page, 'mongodb', 'Mongo Save');

  await connectFirst(page);
  await expandRow(page, '');
  await expandRow(page, MONGO_DB_PATH);
  await (await findRow(page, WIDGETS_PATH)).dblclick();
  await expect(page.locator('[data-testid="document-row"]').first()).toBeVisible({
    timeout: 15_000,
  });

  await page.click('[data-testid="document-add"]');
  await page.locator('[data-testid="document-new-save"]').dblclick();
  await expect(page.locator('[data-testid="document-new"]')).toHaveCount(0, { timeout: 15_000 });

  const mutates = (await stream.ops()).filter((op) => op.op === DATA_OP.mutate);
  expect(mutates).toHaveLength(1);
});
