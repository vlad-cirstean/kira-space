import { expect, test } from './fixtures';
import { adeBoard, openActivity, openPlan, openTask, showDetailsTimeline } from './support/adeV2';
import { contract } from './support/contract';
import { calls } from './support/ipcCalls';
import { IPC } from './support/ipcChannels';
import { expectCutAt20ch } from './support/twoDrivers';

// The status cell shows the step the agent is on, then the wait chips; the owner edits only what
// the task waits on. Backend half: adeflow TestTaskStepCell. Contract ade-task-step.

const SCENARIO = 'ade-task-step';
const TASK = 'T_alerts';
const t = (id: string) => `[data-testid="${id}"]`;
const card = (id: string) => `[data-testid="ade-card"][data-task-id="${id}"]`;
const cell = (id: string) => `${card(id)} ${t('ade-status-cell')}`;

interface TaskFx {
  step: string;
  waitingOn: string;
}

const board = (line: TaskFx, edit: (task: Record<string, unknown>) => void = () => {}) => ({
  channel: IPC.adeTaskBoard,
  response: adeBoard((b) => {
    for (const x of b.tasks) Object.assign(x, { step: line.step, waitingOn: line.waitingOn });
    edit(b.tasks.find((x) => x.id === TASK) ?? {});
  }),
});

const plan = () => contract<TaskFx>(SCENARIO, 'AdeTaskService.Board#plan');
const waiting = () => contract<TaskFx>(SCENARIO, 'AdeTaskService.UpdateTask#waiting');

test('contract: the step leads the cell, the wait chip follows and the tooltip lists the wait', async ({
  relaunch,
}) => {
  const line = waiting();
  const { window: page } = await openPlan(relaunch, [
    board(line, (x) => Object.assign(x, { needsYou: true })),
  ]);
  const step = page.locator(`${cell(TASK)} ${t('ade-task-step')}`);
  await expect(step).toHaveText(line.step);
  await expect(page.locator(`${cell(TASK)} ${t('ade-task-status')}`)).toHaveText(
    'Review requested',
  );
  const ids = await Promise.all(
    (await page.locator(cell(TASK)).locator('[data-testid]').all()).map((e) =>
      e.getAttribute('data-testid'),
    ),
  );
  const order = { step: ids.indexOf('ade-task-step'), chip: ids.indexOf('ade-task-status') };
  expect(order.step).toBeGreaterThanOrEqual(0);
  expect(order.step).toBeLessThan(order.chip);
  await expect(page.locator(`${cell(TASK)} ${t('ade-task-waiting-on')}`)).toHaveCount(1);
  await step.hover();
  const tip = page.locator(t('tooltip-details'));
  await expect(tip).toContainText(line.step);
  await expect(tip).toContainText(`Waiting on ${line.waitingOn}`);
  await expect(tip).toContainText('The orchestrator asked for your review');
});

test('clicking the cell opens no editor', async ({ relaunch }) => {
  const { window: page, control } = await openPlan(relaunch, [board(plan())]);
  await page.locator(cell(TASK)).click();
  await expect(page.locator(t('ade-status-input'))).toHaveCount(0);
  expect(calls(control, IPC.adeTaskUpdateTask)).toHaveLength(0);
});

test('a long step is cut to 20 characters and its tooltip holds the full name', async ({
  relaunch,
}) => {
  const name = 'Reconcile the ledger exports with the bank statements';
  const digits = '0000000000';
  const { window: page } = await openPlan(relaunch, [
    board({ step: digits, waitingOn: '' }, (task) => {
      task.step = name;
    }),
  ]);
  const step = page.locator(`${cell(TASK)} ${t('ade-task-step')}`);
  // The hover scrolls the card into view; off screen it is clipped, neither visible nor hidden.
  await step.hover();
  await expect(step).toBeVisible();
  await expectCutAt20ch(step, page.locator(t('ade-task-step')).filter({ hasText: digits }).first());
  await expect(page.locator(t('tooltip-details'))).toContainText(name);
});

test('contract: a task without steps shows no step and no new', async ({ relaunch }) => {
  const none = contract<TaskFx>(SCENARIO, 'AdeTaskService.Board#noSteps');
  const { window: page } = await openPlan(relaunch, [board(none)]);
  await expect(page.locator(t('ade-task-step'))).toHaveCount(0);
  await expect(page.locator(cell(TASK))).not.toContainText('new');
});

test('contract: the Main tab shows the step and the card header and Later shelf share the cell', async ({
  relaunch,
}) => {
  const line = plan();
  const { window: page } = await openPlan(relaunch, [board(line)]);
  await openTask(page, TASK);
  await expect(page.locator(`${t('ade-main-tab')} ${t('ade-main-step')}`)).toContainText(line.step);
  await expect(page.locator(`${t('ade-panel')} ${t('ade-task-step')}`).first()).toHaveText(
    line.step,
  );
  await page.locator(t('ade-tab-later')).click();
  await page.locator(t('ade-later')).waitFor();
  await expect(page.locator(`${t('ade-shelf-row')} ${t('ade-status-cell')}`).first()).toHaveCount(
    1,
  );
});

test('contract: the waiting field sends the backend patch on Enter, Escape cancels', async ({
  relaunch,
}) => {
  const args = contract<{ taskId: string; patch: { waitingOn: string } }>(
    SCENARIO,
    'args:AdeTaskService.UpdateTask',
  );
  const { window: page, control } = await openPlan(relaunch, [board(plan())]);
  await openTask(page, TASK);
  const input = page.locator(t('ade-waiting-on-input'));
  await input.fill('something else');
  await page.keyboard.press('Escape');
  expect(calls(control, IPC.adeTaskUpdateTask)).toHaveLength(0);
  await input.fill(args.patch.waitingOn);
  await page.keyboard.press('Enter');
  await expect.poll(() => calls(control, IPC.adeTaskUpdateTask)).toHaveLength(1);
  const sent = calls(control, IPC.adeTaskUpdateTask)[0]?.args as {
    taskId: string;
    patch: { waitingOn: string };
  };
  expect(sent.taskId).toBe(TASK);
  expect(sent.patch.waitingOn).toBe(args.patch.waitingOn);
});

test('contract: the timeline shows the waiting line', async ({ relaunch }) => {
  const tl = structuredClone(
    contract<{ events: Record<string, unknown>[] }>(SCENARIO, 'Timeline#legacy'),
  );
  tl.events = tl.events.map((e, i) => ({ ...e, id: `e_${i}`, taskId: TASK }));
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskTimeline, response: tl },
  ]);
  await openActivity(page, TASK);
  await showDetailsTimeline(page);
  await expect(
    page
      .locator(`${t('ade-details-timeline-entry')}[data-event="waiting.set"]`)
      .filter({ hasText: 'Waiting on legal sign-off' }),
  ).toHaveCount(1);
});
