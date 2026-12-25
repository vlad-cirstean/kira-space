import type { ReviewRemovedEntry } from '@kira/git-ipc';
import { DATA_OP } from '@shared/protocol/dataOps';
import { registerScrollbarScenarios } from '@workbench/testing/ui/scenarios/scrollbars';
import { reviewTest, test } from './fixtures';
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
import { contract } from './support/contract';
import { GIT, reviewControl, t } from './support/reviewHunkDiff';

// Thumbs hidden until the pointer is inside the scroller. Without a DOM the scrollers are the data
// grid, given more rows and columns than it can show, and the review window's removed lines: a list
// that scrolls, holding a text block that scrolls.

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

const [REMOVED] = contract<{ entries: ReviewRemovedEntry[] }>(
  'git-review-removed',
  'git:review.removed.list#removed',
).entries;
const LONG = { ...REMOVED, text: Array.from({ length: 40 }, (_, i) => `line ${i}`).join('\n') };
const ENTRIES = [LONG, { ...REMOVED, id: 'second' }, { ...REMOVED, id: 'third' }];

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
  nested: {
    test: reviewTest,
    launch: {
      control: reviewControl(),
      gitStream: {
        ...GIT,
        extraResults: { ...GIT.extraResults, 'review.removed.list': { entries: ENTRIES } },
      },
    },
    outerOf: 'ade-review-removed-toggle-body',
    innerOf: `ade-review-removed-text-${LONG.id}`,
    inner: (page) => page.locator(t('ade-review-removed-text')).first(),
    outerOnly: (page) => page.locator(t('ade-review-removed-path')).first(),
  },
});
