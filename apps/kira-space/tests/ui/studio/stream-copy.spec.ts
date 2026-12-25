import { DATA_OP } from '@shared/protocol/dataOps';
import {
  controlSnapshots as kafkaControl,
  portSnapshots as kafkaPorts,
} from '../../ipc/kafka/kafka.fixture';
import type { ControlSnapshot, PortSnapshot } from '../../ipc/support/types';
import { clipboard, expect, type Relaunch, studioTest as test } from '../fixtures';
import { contract } from '../support/contract';
import { installClipboardSpy, lastClipboardWrite } from './support/clipboard';
import { connectFirst } from './support/connect';
import { assertTooltipShows, CUT_TIP } from './support/tooltip';
import { expandRow, findRow } from './support/tree';

// J-STR-010, UI half: a tombstone and a null-key record show a null marker; copy as JSON keeps null
// and header order.

const TOPIC_PATH = 'topic:orders';
const ROWS = contract<(string | null)[][]>('studio-kafka-browse', 'read:shapes');

const ordersRead = kafkaPorts.find(
  (s) => s.op === DATA_OP.read && (s.payload as { path: string }).path === TOPIC_PATH,
) as PortSnapshot;
const SHAPES_READ = {
  ...ordersRead,
  response: {
    kind: 'read',
    page: {
      kind: 'stream',
      keys: ROWS.map((r) => r[0]),
      headers: ROWS.map((r) => r[1]),
      attrs: ROWS.map((r) => r[2]),
      timestamps: ROWS.map((r) => r[3]),
      bodies: ROWS.map((r) => r[4]),
      position: {
        offset: null,
        pageSize: 100,
        hasMore: false,
        nextToken: null,
        prevToken: null,
        strategy: 'offsetWindow',
      },
      visibilityTimeoutSeconds: null,
    },
    source: 'server',
  },
} as PortSnapshot;

const expectedCopy = (r: (string | null)[]) => ({
  key: r[0],
  headers: JSON.parse(r[1] as string),
  attributes: JSON.parse(r[2] as string),
  timestamp: r[3],
  body: r[4],
});

async function openTopic(relaunch: Relaunch, read: PortSnapshot) {
  const { window: page } = await relaunch({
    control: kafkaControl as ControlSnapshot[],
    stream: [read, ...kafkaPorts.filter((s) => s !== ordersRead)],
  });
  await connectFirst(page);
  await expandRow(page, '');
  await (await findRow(page, TOPIC_PATH)).dblclick();
  const view = page.locator(`[data-testid="stream-view"][data-path="${TOPIC_PATH}"]`);
  const rows = view.locator('[data-testid="stream-row"]');
  await expect(rows).toHaveCount(3, { timeout: 15_000 });
  return { page, rows };
}

test('a cut message body says why it is cut', async ({ relaunch }) => {
  const read = structuredClone(SHAPES_READ);
  (read.response as { page: { cutRows?: number[] } }).page.cutRows = [1];
  const { page, rows } = await openTopic(relaunch, read);
  await assertTooltipShows(page, rows.nth(1).locator('[data-testid="stream-truncated"]'), CUT_TIP);
});

test('a tombstone shows a null marker and copies as JSON null; repeated headers keep their repeats', async ({
  relaunch,
}) => {
  const { page, rows } = await openTopic(relaunch, SHAPES_READ);
  await installClipboardSpy(page);

  await expect(rows.nth(0).locator('[data-testid="stream-body-null"]')).toBeVisible();
  await expect(rows.nth(2).locator('[data-testid="stream-body-null"]')).toHaveCount(0);

  for (const [index, row] of ROWS.entries()) {
    await rows.nth(index).click({ button: 'right' });
    await page.click('[data-testid="menu-item-copy-row"]');
    await expect.poll(async () => lastClipboardWrite(page)).not.toBe('');
    const copied = JSON.parse(await lastClipboardWrite(page));
    expect(copied).toEqual(expectedCopy(row));
    await clipboard.write(page, '');
  }

  await rows.nth(0).click({ button: 'right' });
  await expect(page.locator('[data-testid="menu-item-copy-body"]')).toHaveCount(0);
  await page.keyboard.press('Escape');
  await rows.nth(1).click({ button: 'right' });
  await expect(page.locator('[data-testid="menu-item-copy-body"]')).toHaveCount(1);
});
