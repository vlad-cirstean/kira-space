import { expect, test } from './fixtures';
import { adeBoard, openActivity, openPlan, openTask, showDetailsTimeline } from './support/adeV2';
import { contract } from './support/contract';
import { expectCutAt20ch } from './support/drawn';
import { calls } from './support/ipcCalls';
import { IPC } from './support/ipcChannels';

// The status cell shows the step the agent is on and the task's status in plain words; the owner
// edits only the status. Backend half: adeflow TestTaskStepCell. Contract ade-task-step.

const SCENARIO = 'ade-task-step';
const TASK = 'T_alerts';
const t = (id: string) => `[data-testid="${id}"]`;
const card = (id: string) => `[data-testid="ade-card"][data-task-id="${id}"]`;
const cell = (id: string) => `${card(id)} ${t('ade-status-cell')}`;

interface TaskFx {
  step: string;
  status: string;
}

const board = (line: TaskFx, edit: (task: Record<string, unknown>) => void = () => {}) => ({
  channel: IPC.adeTaskBoard,
  response: adeBoard((b) => {
    for (const x of b.tasks) Object.assign(x, { step: line.step, status: line.status });
    edit(b.tasks.find((x) => x.id === TASK) ?? {});
  }),
});

const plan = () => contract<TaskFx>(SCENARIO, 'AdeTaskService.Board#plan');
const set = () => contract<TaskFx>(SCENARIO, 'AdeTaskService.Board#status');
const statusText = (id: string) => `${cell(id)} ${t('ade-task-status-text')}`;
const LONG_STEP = 'Reconcile the ledger exports with the bank statements';

test('contract: the cell reads the step then the status, and the tooltip holds both', async ({
  relaunch,
}) => {
  const line = set();
  const { window: page } = await openPlan(relaunch, [board(line)]);
  await expect(page.locator(cell(TASK))).toHaveText(`${line.step}·${line.status}`);
  await expect(page.locator(`${cell(TASK)} ${t('ade-task-status-text')}`)).toHaveText(line.status);
  await expect(page.locator(t('ade-task-waiting-on'))).toHaveCount(0);
  await page.locator(`${cell(TASK)} ${t('ade-task-step')}`).hover();
  const tip = page.locator(t('tooltip-details'));
  await expect(tip).toContainText(line.step);
  await expect(tip.locator(t('tooltip-details-row'))).toHaveText(`Status${line.status}`);
  await expect(page.getByText('Waiting on')).toHaveCount(0);
});

test('a status with no step stands alone, its tooltip the row alone', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, [board({ step: '', status: 'question' })]);
  await expect(page.locator(cell(TASK))).toHaveText('question');
  await page.locator(statusText(TASK)).hover();
  const tip = page.locator(t('tooltip-details'));
  await expect(tip.locator(t('tooltip-details-row'))).toHaveText('Statusquestion');
  await expect(tip.locator(t('tooltip-details-title'))).toHaveCount(0);
});

test('twenty characters of status stay whole while a long step is cut', async ({ relaunch }) => {
  const status = 'ready to merge, yes!';
  const { window: page } = await openPlan(relaunch, [board({ step: LONG_STEP, status })]);
  const shown = page.locator(statusText(TASK));
  await shown.hover();
  await expect(shown).toHaveText(status);
  await expect(shown).toHaveCSS('text-overflow', 'clip');
  await expect(page.locator(`${cell(TASK)} ${t('ade-task-step')}`)).toHaveCSS(
    'text-overflow',
    'ellipsis',
  );
  const [text, box] = [await shown.boundingBox(), await page.locator(cell(TASK)).boundingBox()];
  expect((text?.x ?? 0) + (text?.width ?? 0)).toBeLessThanOrEqual(
    (box?.x ?? 0) + (box?.width ?? 0),
  );
});

test('a stored status over the limit is cut and its tooltip holds it whole', async ({
  relaunch,
}) => {
  const status = 'the payments team to confirm the rounding rules';
  const { window: page } = await openPlan(relaunch, [board({ step: '', status })]);
  const shown = page.locator(statusText(TASK));
  await shown.hover();
  await expect(shown).toHaveCSS('text-overflow', 'ellipsis');
  await expect(page.locator(t('tooltip-details'))).toContainText(status);
});

test('clicking the cell opens no editor', async ({ relaunch }) => {
  const { window: page, control } = await openPlan(relaunch, [board(plan())]);
  await page.locator(cell(TASK)).click();
  await expect(page.locator(cell(TASK)).getByRole('textbox')).toHaveCount(0);
  expect(calls(control, IPC.adeTaskUpdateTask)).toHaveLength(0);
});

test('a long step is cut to 20 characters and its tooltip holds the full name', async ({
  relaunch,
}) => {
  const name = LONG_STEP;
  const digits = '0000000000';
  const { window: page } = await openPlan(relaunch, [
    board({ step: digits, status: '' }, (task) => {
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

test('contract: the status field sends the backend patch on Enter, Escape cancels', async ({
  relaunch,
}) => {
  const args = contract<{ taskId: string; patch: { status: string } }>(
    SCENARIO,
    'args:AdeTaskService.UpdateTask',
  );
  const { window: page, control } = await openPlan(relaunch, [board(plan())]);
  await openTask(page, TASK);
  const input = page.locator(t('ade-status-input'));
  await input.fill('something else');
  await page.keyboard.press('Escape');
  expect(calls(control, IPC.adeTaskUpdateTask)).toHaveLength(0);
  await input.fill(args.patch.status);
  await page.keyboard.press('Enter');
  await expect.poll(() => calls(control, IPC.adeTaskUpdateTask)).toHaveLength(1);
  const sent = calls(control, IPC.adeTaskUpdateTask)[0]?.args as {
    taskId: string;
    patch: { status: string };
  };
  expect(sent.taskId).toBe(TASK);
  expect(sent.patch.status).toBe(args.patch.status);
});

test('contract: a refused status keeps the text and shows the refusal', async ({ relaunch }) => {
  const message = contract<string>(SCENARIO, 'State#tooLong');
  const { window: page } = await openPlan(relaunch, [
    board(plan()),
    { channel: IPC.adeTaskUpdateTask, error: { code: 'E_BAD_REQUEST', message } },
  ]);
  await openTask(page, TASK);
  const input = page.locator(t('ade-status-input'));
  await input.fill('twenty one characters');
  await page.keyboard.press('Enter');
  await expect(page.locator(t('ade-main-tab'))).toContainText(message);
  await expect(input).toHaveValue('twenty one characters');
});

test('contract: the timeline says what the status was set to and cleared', async ({ relaunch }) => {
  const tl = structuredClone(
    contract<{ events: Record<string, unknown>[] }>('ade-timeline', 'TaskTimeline'),
  );
  tl.events = tl.events.map((e, i) => ({ ...e, id: `e_${i}`, taskId: TASK }));
  const last = tl.events.filter((e) => e.kind === 'status.set').at(-1) ?? {};
  tl.events.push({ ...last, id: 'e_cleared', text: '' });
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskTimeline, response: tl },
  ]);
  await openActivity(page, TASK);
  await showDetailsTimeline(page);
  const entries = page.locator(`${t('ade-details-timeline-entry')}[data-event="status.set"]`);
  await expect(entries.filter({ hasText: `Status set to ${last.text}` })).toHaveCount(1);
  await expect(entries.filter({ hasText: 'Status cleared' })).toHaveCount(1);
});
