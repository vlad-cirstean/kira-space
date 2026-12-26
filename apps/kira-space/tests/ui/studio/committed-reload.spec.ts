import { DATA_OP } from '@shared/protocol/dataOps';
import {
  controlSnapshots as kafkaControl,
  portSnapshots as kafkaPorts,
} from '../../ipc/kafka/kafka.fixture';
import { controlSnapshots as redisControl } from '../../ipc/redis/redis.fixture';
import {
  controlSnapshots as sqsControl,
  portSnapshots as sqsPorts,
} from '../../ipc/sqs/sqs.fixture';
import type { ControlSnapshot, PortSnapshot } from '../../ipc/support/types';
import { expect, studioTest as test, type UiPage } from '../fixtures';
import { connectAndExpand, connectFirst, connectionCreateArgs } from './support/connect';
import { newConnectionControl } from './support/connectionArgs';
import { acceptConfirm } from './support/dialogs';
import { readSnapshot } from './support/engineFixture';
import {
  ORDER_ITEMS_PATH,
  orderItemsFixture,
  postgresConnectionSummary,
} from './support/postgresFixture';
import { openRedisBrowse, REDIS_DB0 } from './support/redisFixture';
import { SQS_QUEUE_PATH } from './support/sqsFixture';
import { expandRow, findRow, openBrowseLeaf, openRowMenu } from './support/tree';
import { invalidateSnapshot, mutateSnapshot, sentMutates } from './support/writes';

// A write, or a tree Refresh, reaches the other tabs on the same object. A queue never polls for it.

interface Ops {
  ops(): Promise<{ op: string }[]>;
}

const reads = async (stream: Ops) =>
  (await stream.ops()).filter((o) => o.op === DATA_OP.read).length;

async function duplicateTab(page: UiPage, kind: string) {
  const tabs = page.locator(`[data-testid="tab"][data-tab-kind="${kind}"]`);
  await tabs.first().click({ button: 'right' });
  await page.click('[data-testid="menu-item-duplicate-tab"]');
  await expect(tabs).toHaveCount(2);
  return tabs;
}

const TOPIC = 'topic:orders';

test('a produce reads the other tab on the topic again', async ({ relaunch }) => {
  const send = mutateSnapshot(
    'test-kafka',
    TOPIC,
    [{ kind: 'insert', values: { $key: null, $body: 'hello' } }],
    { response: { kind: 'mutate', affectedRows: 1 } },
  );
  const { window: page, stream } = await relaunch({
    control: kafkaControl as ControlSnapshot[],
    stream: [send, invalidateSnapshot('test-kafka', TOPIC), ...kafkaPorts],
  });
  await connectFirst(page);
  await expandRow(page, '');
  await (await findRow(page, TOPIC)).dblclick();
  const rows = page.locator(
    `[data-testid="stream-view"][data-path="${TOPIC}"] [data-testid="stream-row"]`,
  );
  await expect(rows.first()).toBeVisible({ timeout: 15_000 });
  await duplicateTab(page, 'stream');
  await expect(rows.first()).toBeVisible();
  await expect.poll(() => reads(stream)).toBeGreaterThan(0);
  const before = await reads(stream);

  await page.click('[data-testid="stream-add-message"]');
  await page.fill('[data-testid="stream-add-message-body"]', 'hello');
  await page.click('[data-testid="stream-add-message-submit"]');
  await expect(page.locator('[data-testid="stream-add-message-panel"]')).toHaveCount(0);

  // The tab that sent and the other one.
  await expect.poll(() => reads(stream)).toBe(before + 2);
});

test('a queue delete drops the other tab page without a poll', async ({ relaunch }) => {
  const poll = sqsPorts.find((p) => p.op === DATA_OP.read) as PortSnapshot;
  const id = (poll.response as { page: { keys: string[] } }).page.keys[0];
  const remove = mutateSnapshot(
    'test-sqs',
    SQS_QUEUE_PATH,
    [{ kind: 'delete', key: { messageId: id } }],
    { response: { kind: 'mutate', affectedRows: 1 } },
  );
  const { window: page, stream } = await relaunch({
    control: sqsControl as ControlSnapshot[],
    stream: [invalidateSnapshot('test-sqs', SQS_QUEUE_PATH), poll, remove],
  });
  await connectFirst(page);
  await expandRow(page, '');
  await (await findRow(page, SQS_QUEUE_PATH)).dblclick();
  const view = page.locator(`[data-testid="stream-view"][data-path="${SQS_QUEUE_PATH}"]`);
  const rows = view.locator('[data-testid="stream-row"]');
  await view.locator('[data-testid="stream-poll"]').click();
  await expect(rows.first()).toBeVisible();
  const tabs = await duplicateTab(page, 'stream');
  await expect(rows).toHaveCount(0);
  await view.locator('[data-testid="stream-poll"]').click();
  await rows.first().click();
  await page.click('[data-testid="stream-delete-message"]');
  await acceptConfirm(page);
  await expect(rows).toHaveCount(0);

  await tabs.first().click();
  await expect(view.locator('[data-testid="stream-poll"]')).toBeVisible();
  await expect(rows).toHaveCount(0);
  expect(await reads(stream)).toBe(2);
  expect(await sentMutates(stream)).toHaveLength(1);
});

test('a key saved in one tab is read again in the other', async ({ relaunch }) => {
  const namespace = `${REDIS_DB0}/namespace:session`;
  const key = `${namespace}/key:session%3Aabc`;
  const read = readSnapshot('test-redis', key, {
    kind: 'keyvalue',
    redisType: 'string',
    ttlMs: 9_999_000,
    memoryBytes: 64,
    fields: ['value'],
    values: ['old'],
    position: {
      offset: 0,
      pageSize: 1,
      hasMore: false,
      nextToken: null,
      prevToken: null,
      strategy: 'offset',
    },
  });
  const update = mutateSnapshot(
    'test-redis',
    key,
    [{ kind: 'update', key: { _key: 'session:abc' }, changes: { $value: 'new' } }],
    { response: { kind: 'mutate', affectedRows: 1 } },
  );
  const { window: page, stream } = await relaunch({
    control: redisControl,
    stream: [read, invalidateSnapshot('test-redis', key), update],
  });
  await openRedisBrowse(page);
  await page
    .locator(`[data-testid="browse-view"] [data-testid="browse-row"][data-path="${namespace}"]`)
    .dblclick();
  await openBrowseLeaf(page, key);
  const rows = page.locator(
    `[data-testid="keyvalue-view"][data-path="${key}"] [data-testid="keyvalue-row"]`,
  );
  await expect(rows.first()).toBeVisible({ timeout: 15_000 });
  // The browse tab previews the same key; only the two key tabs stay.
  await page
    .locator('[data-testid="tab"][data-tab-kind="browse"] [data-testid="tab-close"]')
    .click();
  await duplicateTab(page, 'keyvalue');
  await expect(rows.first()).toBeVisible();
  await expect.poll(() => reads(stream)).toBeGreaterThan(0);
  const before = await reads(stream);

  await page.click('[data-testid="keyvalue-edit"]');
  await page.fill('[data-testid="keyvalue-edit-input"]', 'new');
  await page.click('[data-testid="keyvalue-edit-save"]');
  await expect(page.locator('[data-testid="keyvalue-edit-popover"]')).toHaveCount(0);

  await expect.poll(() => reads(stream)).toBe(before + 2);
});

test('a tree refresh on a table reads its open tab again', async ({ relaunch }) => {
  const fixture = orderItemsFixture('conn-refresh');
  const summary = postgresConnectionSummary('conn-refresh', 'Refresh DB', 'blue');
  const invalidate = invalidateSnapshot('conn-refresh', ORDER_ITEMS_PATH);
  const { window: page, stream } = await relaunch({
    control: [
      ...newConnectionControl(connectionCreateArgs('Refresh DB'), summary),
      ...fixture.control,
    ],
    stream: [
      invalidate,
      { ...invalidate, payload: { ...(invalidate.payload as object), scope: 'pages' } },
      ...fixture.port,
    ],
  });
  await connectAndExpand(page, 'Refresh DB');
  await (await findRow(page, ORDER_ITEMS_PATH)).dblclick();
  await expect(page.locator('[data-testid="grid-row"]').first()).toBeVisible({
    timeout: 15_000,
  });
  await expect.poll(() => reads(stream)).toBeGreaterThan(0);
  const before = await reads(stream);

  await openRowMenu(page, ORDER_ITEMS_PATH);
  await page.click('[data-testid="menu-item-refresh"]');
  await expect.poll(() => reads(stream)).toBe(before + 1);
});
