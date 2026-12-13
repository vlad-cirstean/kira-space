import { expect, test } from './fixtures';
import { openActivity, openPlan, openTask } from './support/adeV2';
import { contract } from './support/contract';
import { calls } from './support/ipcCalls';
import { IPC } from './support/ipcChannels';

// Contract ade-tracked-updates; backend half: flows/adeflow TestTrackedUpdates
// (trackedupdates_test.go).

const t = (id: string) => `[data-testid="${id}"]`;

interface Update {
  taskId: string;
  itemKey: string;
  kind: string;
  branchId: string;
  label: string;
  concepts: string[];
  counts: Record<string, number>;
  changedAt: number;
  observedAt: number;
}
const fx = contract<{ updates: Update[] }>(
  'ade-tracked-updates',
  'AdeTaskService.TrackedUpdates#changed',
);
const crFx = fx.updates.find((u) => u.kind === 'changeRequest');
if (!crFx) throw new Error('contract lacks a change request update');

const cr: Update = {
  ...crFx,
  taskId: 'T_bill',
  itemKey: 'cr:b_bill',
  branchId: 'b_bill',
  observedAt: 1700,
};
const branch: Update = {
  taskId: 'T_auth',
  itemKey: 'branch:b_auth',
  kind: 'branch',
  branchId: 'b_auth',
  label: 'feat/oauth-login',
  concepts: ['remoteCommits'],
  counts: {},
  changedAt: 0,
  observedAt: 1600,
};

test('contract: a dot marks the task and the branch, and the Details list lists each change', async ({
  relaunch,
}) => {
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskTrackedUpdates, response: { updates: [cr, branch] } },
  ]);
  await expect(
    page.locator(`${t('ade-card')}[data-task-id="T_bill"] ${t('ade-task-updated')}`),
  ).toBeVisible();
  await expect(
    page.locator(`${t('ade-card')}[data-task-id="T_cart"] ${t('ade-task-updated')}`),
  ).toHaveCount(0);

  await openTask(page, 'T_bill');
  await expect(page.locator(t('ade-branch-updated-b_bill'))).toBeVisible();
  await expect(page.locator(t('ade-branch-updated-b_billdash'))).toHaveCount(0);

  await openActivity(page, 'T_bill');
  const strip = page.locator(t('ade-task-chain'));
  await expect(strip).toBeVisible();
  await expect(strip.locator(t('ade-task-update-cr:b_bill'))).toContainText(
    '3 new request comments',
  );
  await expect(strip.locator(t('ade-task-update-cr:b_bill'))).toContainText(
    'Request checks failing',
  );
});

// The mark call is held so its refetch does not bring the static reply back.
test('Mark seen sends the item key and clears its line', async ({ relaunch }) => {
  const { window: page, control } = await openPlan(relaunch, [
    { channel: IPC.adeTaskTrackedUpdates, response: { updates: [cr] } },
    { channel: IPC.adeTaskMarkTrackedSeen, hold: true },
  ]);
  await openActivity(page, 'T_bill');
  await page.locator(t('ade-task-update-seen-cr:b_bill')).click();
  await expect.poll(() => calls(control, IPC.adeTaskMarkTrackedSeen)).toHaveLength(1);
  expect(calls(control, IPC.adeTaskMarkTrackedSeen)[0]?.args).toEqual({
    taskId: 'T_bill',
    itemKeys: ['cr:b_bill'],
    observedAt: 1700,
  });
  await expect(page.locator(t('ade-task-update-cr:b_bill'))).toHaveCount(0);
});

// The popover on the card's updated dot is the frontend half too.
test('the card dot opens the list; Mark seen sends the key and removes the dot', async ({
  relaunch,
}) => {
  const { window: page, control } = await openPlan(relaunch, [
    { channel: IPC.adeTaskTrackedUpdates, response: { updates: [cr] } },
    { channel: IPC.adeTaskMarkTrackedSeen, hold: true },
  ]);
  const dot = page.locator(`${t('ade-card')}[data-task-id="T_bill"] ${t('ade-task-updated')}`);
  await dot.click();
  await expect(page.locator(t('ade-task-update-cr:b_bill'))).toContainText(
    '3 new request comments',
  );
  await page.locator(t('ade-task-update-seen-cr:b_bill')).click();
  await expect.poll(() => calls(control, IPC.adeTaskMarkTrackedSeen)).toHaveLength(1);
  expect(calls(control, IPC.adeTaskMarkTrackedSeen)[0]?.args).toEqual({
    taskId: 'T_bill',
    itemKeys: ['cr:b_bill'],
    observedAt: 1700,
  });
  await expect(dot).toHaveCount(0);
});

test('Mark all seen sends an empty key list', async ({ relaunch }) => {
  const { window: page, control } = await openPlan(relaunch, [
    { channel: IPC.adeTaskTrackedUpdates, response: { updates: [cr] } },
    { channel: IPC.adeTaskMarkTrackedSeen, hold: true },
  ]);
  await openTask(page, 'T_bill');
  await page.locator(t('ade-task-updated')).first().click();
  await page.locator(t('ade-task-updates-seen-all')).click();
  await expect.poll(() => calls(control, IPC.adeTaskMarkTrackedSeen)).toHaveLength(1);
  expect(calls(control, IPC.adeTaskMarkTrackedSeen)[0]?.args).toEqual({
    taskId: 'T_bill',
    itemKeys: [],
    observedAt: 1700,
  });
  await expect(page.locator(t('ade-task-updates-seen-all'))).toHaveCount(0);
});

test('a concept the settings turned off shows no dot', async ({ relaunch }) => {
  const quiet: Update = { ...cr, concepts: ['titleChanged'], counts: {} };
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskTrackedUpdates, response: { updates: [quiet] } },
  ]);
  await expect(page.locator(t('ade-card'))).not.toHaveCount(0);
  await expect(page.locator(t('ade-task-updated'))).toHaveCount(0);
});

test('no updates: no dot and no update rows', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch);
  await openTask(page, 'T_bill');
  await expect(page.locator(t('ade-task-updated'))).toHaveCount(0);
  await expect(page.locator(t('ade-task-updates-seen-all'))).toHaveCount(0);
});
