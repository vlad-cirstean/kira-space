import { expect, test } from './fixtures';
import { adeBoard, openPlan } from './support/adeV2';
import { contract } from './support/contract';
import { calls } from './support/ipcCalls';
import { IPC } from './support/ipcChannels';

// The task kind: chosen from the right-click menu only. Backend half: adeflow TestTaskKindMoves and
// TestReviewTaskLikeTask (contract ade-task-kinds).

const t = (id: string) => `[data-testid="${id}"]`;
const card = (id: string) => `[data-testid="ade-card"][data-task-id="${id}"]`;
const item = (id: string) => t(`menu-item-${id}`);
const head = (id: string) => `${card(id)} ${t('ade-card-head')}`;

test('contract: the Kind menu sends Review and No git tracking as UpdateTask patches', async ({
  relaunch,
}) => {
  const review = contract<{ patch: unknown }>(
    'ade-task-kinds',
    'args:AdeTaskService.UpdateTask#review',
  );
  const parked = contract<{ patch: unknown }>(
    'ade-task-kinds',
    'args:AdeTaskService.UpdateTask#parked',
  );
  const { window: page, control } = await openPlan(relaunch);
  const open = () => page.locator(head('T_alerts')).click({ button: 'right' });

  await open();
  await page.locator(item('ade-task-kind')).click();
  await page.locator(item('ade-task-kind-review')).click();
  await expect.poll(() => calls(control, IPC.adeTaskUpdateTask)).toHaveLength(1);
  expect(calls(control, IPC.adeTaskUpdateTask)[0]?.args).toMatchObject({
    taskId: 'T_alerts',
    patch: review.patch,
  });

  await open();
  await page.locator(item('ade-task-kind')).click();
  await page.locator(item('ade-task-kind-parked')).click();
  await expect.poll(() => calls(control, IPC.adeTaskUpdateTask)).toHaveLength(2);
  expect(calls(control, IPC.adeTaskUpdateTask)[1]?.args).toMatchObject({
    taskId: 'T_alerts',
    patch: parked.patch,
  });
});

test('the task panel has no Not merging switch', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch);
  await page.locator(head('T_alerts')).click();
  await expect(page.locator(t('ade-main-fields'))).toBeVisible();
  await expect(page.locator(t('ade-task-parked'))).toHaveCount(0);
});

test('a parked task shows the No git tracking tag', async ({ relaunch }) => {
  const parked = adeBoard((b) => {
    Object.assign(b.tasks.find((x) => x.id === 'T_deps') ?? {}, { kind: 'parked' });
  });
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskBoard, response: parked },
  ]);
  await page.locator(t('ade-load-all')).click();
  await expect(
    page.locator(`${card('T_deps')} ${t('ade-tag')}[data-kind="noTracking"]`),
  ).toHaveCount(1);
});

test('a review card has a head with its estimate chip, the Review tag and Start in the panel', async ({
  relaunch,
}) => {
  const { window: page } = await openPlan(relaunch);
  await page.locator(t('ade-load-all')).click();
  await page.locator(card('R_sara')).scrollIntoViewIfNeeded();
  await expect(page.locator(head('R_sara'))).toBeVisible();
  await expect(
    page.locator(`${card('R_sara')} ${t('ade-tag')}[data-kind="review"]`).first(),
  ).toHaveAttribute('aria-label', 'Review');
  await expect(page.locator(`${card('R_sara')} ${t('ade-card-est')}`)).toHaveCount(1);
  await page.locator(head('R_sara')).click();
  await expect(page.locator(`${t('ade-panel')} ${t('ade-orchestrator-start')}`)).toHaveCount(1);
});

test('a review task can be shelved from the menu', async ({ relaunch }) => {
  const { window: page, control } = await openPlan(relaunch);
  await page.locator(t('ade-load-all')).click();
  await page.locator(card('R_sara')).scrollIntoViewIfNeeded();
  await page.locator(head('R_sara')).click({ button: 'right' });
  await page.locator(item('ade-task-backlog')).click();
  await expect.poll(() => calls(control, IPC.adeTaskShelveTask)).toHaveLength(1);
  expect(calls(control, IPC.adeTaskShelveTask)[0]?.args).toMatchObject({
    taskId: 'R_sara',
    shelf: 'backlog',
  });
});

test('Task on a review task is Make task', async ({ relaunch }) => {
  const { window: page, control } = await openPlan(relaunch);
  await page.locator(t('ade-load-all')).click();
  await page.locator(card('R_sara')).scrollIntoViewIfNeeded();
  await page.locator(head('R_sara')).click({ button: 'right' });
  await page.locator(item('ade-task-kind')).click();
  await page.locator(item('ade-task-kind-task')).click();
  await expect.poll(() => calls(control, IPC.adeTaskUpdateTask)).toHaveLength(1);
  expect(calls(control, IPC.adeTaskUpdateTask)[0]?.args).toMatchObject({
    taskId: 'R_sara',
    patch: { kind: 'task' },
  });
});
