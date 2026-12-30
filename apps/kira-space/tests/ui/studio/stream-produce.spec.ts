import { DATA_OP } from '@shared/protocol/dataOps';
import {
  controlSnapshots as kafkaControl,
  portSnapshots as kafkaPorts,
} from '../../ipc/kafka/kafka.fixture';
import type { ControlSnapshot, PortSnapshot } from '../../ipc/support/types';
import { expect, settle, studioTest as test } from '../fixtures';
import { contract } from '../support/contract';
import { expectWrapsSelection } from '../support/wrapSelection';
import { connectFirst } from './support/connect';
import { expandRow, findRow } from './support/tree';
import { wireOps } from './support/wireOps';
import { invalidateSnapshot, mutateSnapshot, sentMutates, sentOps } from './support/writes';

// J-STR-011, UI half. The composer needs a non-empty body; empty and absent bodies are engine-only.

const TOPIC_PATH = 'topic:orders';
const COLUMNS = ['$key', '$body', '$headers'];
const OPS = contract<{ ops: unknown[] }>('studio-kafka-produce', 'mutate:ops').ops;
const SEND = wireOps(OPS.slice(0, 1), COLUMNS);
const SEND_NO_KEY = wireOps(OPS.slice(1, 2), COLUMNS);
const MALFORMED = contract<{ Code: string; Message: string }>(
  'studio-kafka-produce',
  'mutate:malformedHeadersError',
);
const values = (op: unknown) => (op as { values: Record<string, string | null> }).values;

const mutateOf = (ops: unknown[], reply: Partial<PortSnapshot>) =>
  mutateSnapshot('test-kafka', TOPIC_PATH, ops, reply);

const INVALIDATE = invalidateSnapshot('test-kafka', TOPIC_PATH);
const READ = kafkaPorts.find(
  (s) => s.op === DATA_OP.read && (s.payload as { path: string }).path === TOPIC_PATH,
) as PortSnapshot;

async function openStream(page: import('@workbench/testing/ui/driver/api').UiPage) {
  await connectFirst(page);
  await expandRow(page, '');
  await (await findRow(page, TOPIC_PATH)).dblclick();
  const view = page.locator(`[data-testid="stream-view"][data-path="${TOPIC_PATH}"]`);
  await expect(view.locator('[data-testid="stream-row"]').first()).toBeVisible({
    timeout: 15_000,
  });
  return view;
}

async function openTopic(page: import('@workbench/testing/ui/driver/api').UiPage) {
  await openStream(page);
  await page.click('[data-testid="stream-add-message"]');
}

async function compose(
  page: import('@workbench/testing/ui/driver/api').UiPage,
  fields: { key?: string; body: string; headers?: string },
) {
  if (fields.key) await page.fill('[data-testid="stream-add-message-key"]', fields.key);
  await page.fill('[data-testid="stream-add-message-body"]', fields.body);
  if (fields.headers) {
    await page.fill('[data-testid="stream-add-message-headers"]', fields.headers);
  }
}

test('composing a message with repeated headers sends the contract insert', async ({
  relaunch,
}) => {
  const { window: page, stream } = await relaunch({
    control: kafkaControl as ControlSnapshot[],
    stream: [
      mutateOf(SEND, { response: { kind: 'mutate', affectedRows: 1 } }),
      INVALIDATE,
      READ,
      mutateOf(SEND_NO_KEY, { response: { kind: 'mutate', affectedRows: 1 } }),
      INVALIDATE,
      READ,
      ...kafkaPorts,
    ],
  });
  await openTopic(page);
  const first = values(OPS[0]);
  await compose(page, {
    key: first.$key as string,
    body: first.$body as string,
    headers: first.$headers as string,
  });
  await page.click('[data-testid="stream-add-message-submit"]');
  await expect(page.locator('[data-testid="stream-add-message-panel"]')).toHaveCount(0);

  await page.click('[data-testid="stream-add-message"]');
  await compose(page, { body: values(OPS[1]).$body as string });
  await page.click('[data-testid="stream-add-message-submit"]');
  await expect(page.locator('[data-testid="stream-add-message-panel"]')).toHaveCount(0);

  expect(await sentOps(stream)).toEqual([SEND, SEND_NO_KEY]);
});

test('a malformed headers object is refused with the engine text and nothing is sent twice', async ({
  relaunch,
}) => {
  const bad = '{"a":';
  const { window: page, stream } = await relaunch({
    control: kafkaControl as ControlSnapshot[],
    stream: [
      mutateOf(
        wireOps([{ kind: 'insert', values: { $key: null, $body: 'b', $headers: bad } }], COLUMNS),
        { error: { code: MALFORMED.Code, message: MALFORMED.Message } },
      ),
      ...kafkaPorts,
    ],
  });
  await openTopic(page);
  await compose(page, { body: 'b', headers: bad });
  await page.click('[data-testid="stream-add-message-submit"]');
  await expect(page.locator('[data-testid="stream-add-message-error"]')).toContainText(
    MALFORMED.Message,
  );
  await expect(page.locator('[data-testid="stream-add-message-body"]')).toHaveValue('b');
  expect(await sentMutates(stream)).toHaveLength(1);
});

test('a bracket or quote typed over a selection wraps it in the composer fields', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({
    control: kafkaControl as ControlSnapshot[],
    stream: [READ],
  });
  await openTopic(page);
  await expectWrapsSelection(page, page.locator('[data-testid="stream-add-message-body"]'));
  await expectWrapsSelection(page, page.locator('[data-testid="stream-add-message-headers"]'));
});

test('Enter in the key field sends nothing', async ({ relaunch }) => {
  const { window: page, stream } = await relaunch({
    control: kafkaControl as ControlSnapshot[],
    stream: [...kafkaPorts],
  });
  await openTopic(page);
  await compose(page, { key: 'k1', body: 'hello' });
  await page.locator('[data-testid="stream-add-message-key"]').press('Enter');
  await expect(page.locator('[data-testid="stream-add-message-submit"]')).toBeEnabled();
  expect(await sentMutates(stream)).toHaveLength(0);
});

test('a second click on the partition and calendar buttons closes their popover', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({
    control: kafkaControl as ControlSnapshot[],
    stream: kafkaPorts,
  });
  const view = await openStream(page);
  for (const [button, popover] of [
    ['stream-filter-partition', 'stream-partition-menu'],
    ['stream-filter-timestamp-calendar', 'stream-filter-timestamp-calendar-popover'],
  ]) {
    const toggle = view.locator(`[data-testid="${button}"]`);
    await toggle.click();
    await expect(page.locator(`[data-testid="${popover}"]`)).toBeVisible();
    await toggle.click();
    await settle(page, 'a reopen would draw in the next frame');
    await expect(page.locator(`[data-testid="${popover}"]`)).toHaveCount(0);
  }
});

test('a press outside closes the composer and reopening shows the text', async ({ relaunch }) => {
  const { window: page, stream } = await relaunch({
    control: kafkaControl as ControlSnapshot[],
    stream: [READ],
  });
  await openTopic(page);
  await compose(page, { key: 'k1', body: 'kept' });
  const panel = page.locator('[data-testid="stream-add-message-panel"]');
  await page.click('[data-testid="status-bar"]');
  await expect(panel).toHaveCount(0);
  await page.click('[data-testid="stream-add-message"]');
  await expect(page.locator('[data-testid="stream-add-message-key"]')).toHaveValue('k1');
  await expect(page.locator('[data-testid="stream-add-message-body"]')).toHaveValue('kept');
  // A second press on the button closes it and does not reopen it.
  await page.click('[data-testid="stream-add-message"]');
  await settle(page, 'a reopen would draw in the next frame');
  await expect(panel).toHaveCount(0);
  expect(await sentMutates(stream)).toHaveLength(0);
});
