import { DATA_OP } from '@shared/protocol/dataOps';
import {
  controlSnapshots as sqsControl,
  portSnapshots as sqsPorts,
} from '../../ipc/sqs/sqs.fixture';
import type { ControlSnapshot, PortSnapshot } from '../../ipc/support/types';
import { expect, studioTest as test, type UiPage } from '../fixtures';
import { connectFirst } from './support/connect';
import { acceptConfirm } from './support/dialogs';
import { SQS_QUEUE_PATH } from './support/sqsFixture';
import { expandRow, findRow } from './support/tree';

// Stream writes: a send and a message delete hold their buttons while out, and a send closes its
// form.

const SQS_ID = 'test-sqs';
const POLL = sqsPorts.find((p) => p.op === DATA_OP.read) as PortSnapshot;
const FIRST_ID = (POLL.response as { page: { keys: string[] } }).page.keys[0];
const INVALIDATE: PortSnapshot = {
  op: DATA_OP.invalidate,
  payload: { connectionId: SQS_ID, path: SQS_QUEUE_PATH },
  response: { kind: 'invalidate' },
};
const mutateOf = (op: unknown): PortSnapshot =>
  ({
    op: DATA_OP.mutate,
    payload: { connectionId: SQS_ID, path: SQS_QUEUE_PATH, ops: [op] },
    response: { kind: 'mutate', affectedRows: 1 },
    delayMs: 2000,
  }) as PortSnapshot;
const SEND = mutateOf({ kind: 'insert', values: { $body: 'hello' } });
const DELETE = mutateOf({ kind: 'delete', key: { messageId: FIRST_ID } });

async function pollAndSelect(page: UiPage) {
  await connectFirst(page);
  await expandRow(page, '');
  await (await findRow(page, SQS_QUEUE_PATH)).dblclick();
  const view = page.locator(`[data-testid="stream-view"][data-path="${SQS_QUEUE_PATH}"]`);
  await view.locator('[data-testid="stream-poll"]').click();
  await view.locator('[data-testid="stream-row"]').first().click();
  return view;
}

async function compose(page: UiPage) {
  await page.click('[data-testid="stream-add-message"]');
  await page.fill('[data-testid="stream-add-message-body"]', 'hello');
}

test('a send holds its button and the delete, then closes the form', async ({ relaunch }) => {
  const { window: page, stream } = await relaunch({
    control: sqsControl as ControlSnapshot[],
    stream: [INVALIDATE, POLL, SEND],
  });
  await pollAndSelect(page);
  await compose(page);
  const submit = page.locator('[data-testid="stream-add-message-submit"]');
  await submit.click();
  await expect(submit).toBeDisabled();
  await expect(page.locator('[data-testid="stream-delete-message"]')).toBeDisabled();

  await expect(page.locator('[data-testid="stream-add-message-panel"]')).toHaveCount(0, {
    timeout: 15_000,
  });
  expect((await stream.ops()).filter((o) => o.op === DATA_OP.mutate)).toHaveLength(1);
});

test('a delete holds the delete button until it lands', async ({ relaunch }) => {
  const { window: page, stream } = await relaunch({
    control: sqsControl as ControlSnapshot[],
    stream: [INVALIDATE, POLL, DELETE],
  });
  await pollAndSelect(page);
  const remove = page.locator('[data-testid="stream-delete-message"]');
  await remove.click();
  await acceptConfirm(page);
  await expect(remove).toBeDisabled();
  await expect
    .poll(async () => (await stream.ops()).some((o) => o.op === DATA_OP.invalidate))
    .toBe(true);
  await expect(page.locator('[data-testid="stream-action-error"]')).toHaveCount(0);
  expect((await stream.ops()).filter((o) => o.op === DATA_OP.mutate)).toHaveLength(1);
});

test('a delete leaves the send form usable', async ({ relaunch }) => {
  const { window: page, stream } = await relaunch({
    control: sqsControl as ControlSnapshot[],
    stream: [INVALIDATE, POLL, { ...DELETE, delayMs: 10_000 }, SEND],
  });
  await pollAndSelect(page);
  await page.click('[data-testid="stream-delete-message"]');
  await acceptConfirm(page);
  await compose(page);
  const submit = page.locator('[data-testid="stream-add-message-submit"]');
  await expect(submit).toBeEnabled();
  await submit.click();
  await expect
    .poll(async () => (await stream.ops()).filter((o) => o.op === DATA_OP.mutate).length)
    .toBe(2);
});
