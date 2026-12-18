import type { Page } from '@playwright/test';
import { expect, test } from './fixtures';
import { adeBoard, openPlan, openTask } from './support/adeV2';
import { contract } from './support/contract';
import { calls } from './support/ipcCalls';
import { IPC } from './support/ipcChannels';

// Free-text task status and waiting line, edited by hand. Backend half: adeflow TestTaskStatusText.

const t = (id: string) => `[data-testid="${id}"]`;
const card = (id: string) => `[data-testid="ade-card"][data-task-id="${id}"]`;

interface Patch {
  status: string;
  waitingOn: string;
}

test('contract: the status editor sends the backend patch', async ({ relaunch }) => {
  const args = contract<{ taskId: string; patch: Patch }>(
    'ade-task-status',
    'args:AdeTaskService.UpdateTask',
  );
  const { window: page, control } = await openPlan(relaunch);
  await page.locator(`${card('T_alerts')} ${t('ade-row-status')}`).click();
  await page.locator(t('ade-status-input')).fill(args.patch.status);
  await page.locator(t('ade-waiting-on-input')).fill(args.patch.waitingOn);
  await page.locator(t('ade-status-save')).click();
  await expect.poll(() => calls(control, IPC.adeTaskUpdateTask)).toHaveLength(1);
  const sent = calls(control, IPC.adeTaskUpdateTask)[0]?.args as { taskId: string; patch: Patch };
  expect(sent.taskId).toBe('T_alerts');
  expect(sent.patch).toEqual(args.patch);
});

type StatusFx = { status: string; waitingOn: string };

const statusFx = (): StatusFx =>
  contract<StatusFx>('ade-task-status', 'AdeTaskService.Board#orchestrator');

const statusBoard = (
  task: StatusFx,
  edit: (b: ReturnType<typeof adeBoard>) => void = () => {},
) => ({
  channel: IPC.adeTaskBoard,
  response: adeBoard((b) => {
    for (const x of b.tasks) {
      x.status = task.status;
      x.waitingOn = task.waitingOn;
    }
    edit(b);
  }),
});

test('contract: the panel shows the status text and what it waits on', async ({ relaunch }) => {
  const task = statusFx();
  const { window: page } = await openPlan(relaunch, [statusBoard(task)]);
  await openTask(page, 'T_alerts');
  await expect(page.locator(`${t('ade-main-tab')} ${t('ade-row-status')}`)).toContainText(
    task.status,
  );
  await expect(page.locator(`${t('ade-main-tab')} ${t('ade-task-waiting-on')}`)).toContainText(
    task.waitingOn,
  );
});

test('contract: a wait replaces the status text on the card chip, the tooltip keeps both', async ({
  relaunch,
}) => {
  const task = statusFx();
  const { window: page } = await openPlan(relaunch, [
    statusBoard(task, (b) => {
      Object.assign(b.tasks.find((x) => x.id === 'T_alerts') ?? {}, { needsYou: true });
    }),
  ]);
  const trigger = page.locator(`${card('T_alerts')} ${t('ade-row-status')}`);
  await expect(trigger.locator(t('ade-task-status'))).toHaveText('Review requested');
  await expect(trigger).toHaveAccessibleName('Status: Review requested');
  await trigger.locator(t('ade-task-status')).hover();
  const tip = page.locator(t('tooltip-details'));
  await expect(tip).toContainText(task.status);
  await expect(tip).toContainText(task.waitingOn);
  await expect(tip).toContainText('The orchestrator asked for your review');
  await trigger.click();
  await expect(page.locator(t('ade-status-input'))).toHaveValue(task.status);
  await page.keyboard.press('Escape');
  await openTask(page, 'T_alerts');
  await expect(page.locator(`${t('ade-main-tab')} ${t('ade-row-status')}`)).toContainText(
    task.status,
  );
});

test('contract: the status tooltip names who set it', async ({ relaunch }) => {
  const task = contract<StatusFx & { statusBy: { role: string } }>(
    'ade-task-status',
    'AdeTaskService.Board#byOrchestrator',
  );
  const { window: page } = await openPlan(relaunch, [
    statusBoard(task, (b) => {
      for (const x of b.tasks) Object.assign(x, { statusBy: task.statusBy });
    }),
  ]);
  await page.locator(`${card('T_alerts')} ${t('ade-task-status')}`).hover();
  const tip = page.locator(t('tooltip-details'));
  await expect(tip).toContainText('Set by');
  await expect(tip).toContainText('Orchestrator');
});

test('a task without status events shows new', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch);
  await page.locator(t('ade-load-all')).click();
  await page.locator(card('T_csv')).scrollIntoViewIfNeeded();
  await openTask(page, 'T_csv');
  await expect(page.locator(`${t('ade-main-tab')} ${t('ade-row-status')}`)).toContainText('new');
});

test('an empty status cannot be saved', async ({ relaunch }) => {
  const { window: page, control } = await openPlan(relaunch);
  await openTask(page, 'T_alerts');
  await page.locator(`${t('ade-main-tab')} ${t('ade-row-status')}`).click();
  await page.locator(t('ade-status-input')).fill('');
  await expect(page.locator(t('ade-status-save'))).toBeDisabled();
  expect(calls(control, IPC.adeTaskUpdateTask)).toHaveLength(0);
});

const item = (id: string) => t(`menu-item-${id}`);
const menuOf = async (page: Page, id: string) =>
  page.locator(card(id)).click({ button: 'right', position: { x: 60, y: 30 } });

test('contract: Mark done sends the backend patch', async ({ relaunch }) => {
  const args = contract<{ patch: { done: boolean } }>(
    'ade-task-status',
    'args:AdeTaskService.UpdateTask#done=true',
  );
  const { window: page, control } = await openPlan(relaunch);
  await menuOf(page, 'T_alerts');
  await expect(page.locator(item('ade-task-done'))).toHaveText('Mark done');
  await page.locator(item('ade-task-done')).click();
  await expect.poll(() => calls(control, IPC.adeTaskUpdateTask)).toHaveLength(1);
  expect(calls(control, IPC.adeTaskUpdateTask)[0]?.args).toMatchObject({
    taskId: 'T_alerts',
    patch: { done: args.patch.done },
  });
});

test('contract: Reopen sends the backend patch on a done task', async ({ relaunch }) => {
  const args = contract<{ patch: { done: boolean } }>(
    'ade-task-status',
    'args:AdeTaskService.UpdateTask#done=false',
  );
  const { window: page, control } = await openPlan(relaunch, [
    {
      channel: IPC.adeTaskBoard,
      response: adeBoard((b) => {
        for (const x of b.tasks) x.done = true;
      }),
    },
  ]);
  await menuOf(page, 'T_alerts');
  await expect(page.locator(item('ade-task-done'))).toHaveText('Reopen');
  await page.locator(item('ade-task-done')).click();
  await expect.poll(() => calls(control, IPC.adeTaskUpdateTask)).toHaveLength(1);
  expect(calls(control, IPC.adeTaskUpdateTask)[0]?.args).toMatchObject({
    taskId: 'T_alerts',
    patch: { done: args.patch.done },
  });
});
