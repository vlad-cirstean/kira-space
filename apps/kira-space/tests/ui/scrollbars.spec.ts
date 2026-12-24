import { DATA_OP } from '@shared/protocol/dataOps';
import { registerScrollbarScenarios } from '@workbench/testing/ui/scenarios/scrollbars';
import { test } from './fixtures';
import { modeTab } from './studio/support/apiMode';
import { connectAndExpand, connectionCreateArgs } from './studio/support/connect';
import { newConnectionControl } from './studio/support/connectionArgs';
import { largeTabularPage, type StudioPortSnapshot } from './studio/support/mockStream';
import {
  ORDER_ITEMS_PATH,
  orderItemsFixture,
  postgresConnectionSummary,
} from './studio/support/postgresFixture';
import { findRow } from './studio/support/tree';

// Thumbs hidden until the pointer is inside the scroller. Without a DOM the scroller is the data
// grid, and the mocks give it more rows and columns than it can show.

const CONNECTION_ID = 'conn-scrollbars';
const NAME = 'Scrollbars';
const FIXTURE = orderItemsFixture(CONNECTION_ID);
const STREAM: StudioPortSnapshot[] = FIXTURE.port.map((snap) =>
  snap.op === DATA_OP.read && (snap.payload as { path?: string }).path === ORDER_ITEMS_PATH
    ? {
        ...snap,
        response: { kind: 'read', page: largeTabularPage(150, 30, 16), source: 'server' },
      }
    : snap,
);

registerScrollbarScenarios({
  test,
  launch: {
    control: [
      ...newConnectionControl(
        connectionCreateArgs(NAME, 'green'),
        postgresConnectionSummary(CONNECTION_ID, NAME, 'green'),
      ),
      ...FIXTURE.control,
    ],
    stream: STREAM,
  },
  async openGrid(page) {
    await modeTab(page, 'studio').click();
    await connectAndExpand(page, NAME, 'green');
    await (await findRow(page, ORDER_ITEMS_PATH)).dblclick();
    await page.getByTestId('grid-cell').first().waitFor();
  },
});
