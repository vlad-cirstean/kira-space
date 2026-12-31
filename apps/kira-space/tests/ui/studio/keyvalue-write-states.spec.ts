import { controlSnapshots as redisControl } from '../../ipc/redis/redis.fixture';
import type { PortSnapshot } from '../../ipc/support/types';
import { expect, studioTest as test, type UiPage } from '../fixtures';
import { calls } from '../support/ipcCalls';
import { IPC } from '../support/ipcChannels';
import { installClipboardSpy, lastClipboardWrite } from './support/clipboard';
import { acceptConfirm, cancelConfirm } from './support/dialogs';
import { readSnapshot } from './support/engineFixture';
import { openRedisBrowse, REDIS_DB0 } from './support/redisFixture';
import { openBrowseLeaf } from './support/tree';
import { invalidateSnapshot, mutateSnapshot, sentMutates } from './support/writes';

// Key/value writes: Save is held while one is out, and a delete answered after its tab closed still
// re-reads the listing that holds the key.

const CONNECTION_ID = 'test-redis';
const NS = `${REDIS_DB0}/namespace:session`;
const KEY_PATH = `${NS}/key:session%3Aabc`;
const read = readSnapshot(CONNECTION_ID, KEY_PATH, {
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
const mutateOf = (ops: unknown[]) =>
  mutateSnapshot(CONNECTION_ID, KEY_PATH, ops, {
    response: { kind: 'mutate', affectedRows: 1 },
    hold: true,
  });
const INVALIDATE = invalidateSnapshot(CONNECTION_ID, KEY_PATH);
const UPDATE = mutateOf([
  { kind: 'update', key: { _key: 'session:abc' }, changes: { $value: 'new' } },
]);
const DELETE = mutateOf([{ kind: 'delete', key: { _key: 'session:abc' } }]);

async function openBrowseNamespace(page: UiPage) {
  await openRedisBrowse(page);
  const browse = page.locator('[data-testid="browse-view"]');
  await browse.locator(`[data-testid="browse-row"][data-path="${NS}"]`).dblclick();
}

async function openKey(page: UiPage) {
  await openBrowseLeaf(page, KEY_PATH);
  await expect(
    page
      .locator(`[data-testid="keyvalue-view"][data-path="${KEY_PATH}"]`)
      .locator('[data-testid="keyvalue-row"]')
      .first(),
  ).toBeVisible({ timeout: 15_000 });
}

test('Save is held while the write is out and sends once', async ({ relaunch }) => {
  const { window: page, stream } = await relaunch({
    control: redisControl,
    stream: [read, INVALIDATE, UPDATE],
  });
  await openBrowseNamespace(page);
  await openKey(page);
  await page.click('[data-testid="keyvalue-edit"]');
  await page.fill('[data-testid="keyvalue-edit-input"]', 'new');
  const save = page.locator('[data-testid="keyvalue-edit-save"]');
  await save.click();
  await expect(save).toHaveAttribute('aria-busy', 'true');
  await page.locator('[data-testid="keyvalue-edit-input"]').press('Enter');
  await stream.release();

  await expect(page.locator('[data-testid="keyvalue-edit-popover"]')).toHaveCount(0, {
    timeout: 15_000,
  });
  expect(await sentMutates(stream)).toHaveLength(1);
});

test('a press outside asks before a changed value is dropped', async ({ relaunch }) => {
  const { window: page } = await relaunch({ control: redisControl, stream: [read] });
  await openBrowseNamespace(page);
  await openKey(page);
  await page.click('[data-testid="keyvalue-edit"]');
  await page.fill('[data-testid="keyvalue-edit-input"]', 'new');
  await page.click('[data-testid="status-bar"]');
  await cancelConfirm(page);
  await expect(page.locator('[data-testid="keyvalue-edit-input"]')).toHaveValue('new');
  await page.click('[data-testid="status-bar"]');
  await acceptConfirm(page);
  await expect(page.locator('[data-testid="keyvalue-edit-popover"]')).toHaveCount(0);

  await page.click('[data-testid="keyvalue-edit"]');
  await expect(page.locator('[data-testid="keyvalue-edit-input"]')).toHaveValue('old');
  await page.click('[data-testid="status-bar"]');
  await expect(page.locator('[data-testid="keyvalue-edit-popover"]')).toHaveCount(0);
});

test('a new key typed and left is there at the next opening', async ({ relaunch }) => {
  const { window: page } = await relaunch({ control: redisControl, stream: [read] });
  await openBrowseNamespace(page);
  await openKey(page);
  await page.click('[data-testid="keyvalue-add"]');
  await page.fill('[data-testid="keyvalue-add-name"]', 'typed');
  await page.click('[data-testid="status-bar"]');
  await expect(page.locator('[data-testid="keyvalue-add-popover"]')).toHaveCount(0);
  await page.click('[data-testid="keyvalue-add"]');
  await expect(page.locator('[data-testid="keyvalue-add-name"]')).toHaveValue('typed');
});

test('a delete answered after its tab closed still re-reads the listing', async ({
  relaunch,
  consoleErrors,
}) => {
  const {
    window: page,
    stream,
    control,
  } = await relaunch({ control: redisControl, stream: [read, INVALIDATE, DELETE] });
  await openBrowseNamespace(page);
  await openKey(page);
  const relisted = () =>
    calls(control, IPC.treeChildren).filter((c) => (c.args as { refresh?: boolean }).refresh)
      .length;
  const before = relisted();

  await page.click('[data-testid="keyvalue-delete"]');
  await acceptConfirm(page);
  await page
    .locator(`[data-testid="tab"][data-tab-kind="keyvalue"] [data-testid="tab-close"]`)
    .click();
  await expect(page.locator('[data-testid="keyvalue-view"]')).toHaveCount(0);
  await stream.release();

  await expect.poll(relisted, { timeout: 15_000 }).toBe(before + 1);
  expect(await sentMutates(stream)).toHaveLength(1);
  expect(consoleErrors).toEqual([]);
});

test('Copy name on a browse row copies it and announces it', async ({ relaunch }) => {
  const { window: page } = await relaunch({
    control: redisControl,
    stream: [read] as PortSnapshot[],
  });
  await openBrowseNamespace(page);
  await installClipboardSpy(page);
  await page
    .locator('[data-testid="browse-view"]')
    .locator(`[data-testid="browse-row"][data-path="${KEY_PATH}"]`)
    .click({ button: 'right' });
  await page.click('[data-testid="menu-item-copy-name"]');
  await expect.poll(() => lastClipboardWrite(page)).toBe('session:abc');
  await expect(page.locator('[data-testid="app-live-region"]')).toHaveText('Copied name');
});
