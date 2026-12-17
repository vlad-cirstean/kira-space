import { expect, test } from './fixtures';
import { adeBoard, adeFixture, openPlan, selectTask } from './support/adeV2';
import { contract } from './support/contract';
import { calls } from './support/ipcCalls';
import { IPC } from './support/ipcChannels';

// Start on the task detail's action bar (beside Archive), never the card: the orchestrator
// starts with no branch or worktree. Contract ade-start-task. Backend half: adeflow
// TestStartTaskNoBranch, TestStartTaskRepoless, TestStartTaskWorktree, TestStartTaskTakeOver,
// TestHostStartTaskNoBranch.

const t = (id: string) => `[data-testid="${id}"]`;
const card = (id: string) => `[data-testid="ade-card"][data-task-id="${id}"]`;
const start = t('ade-orchestrator-start');

const launch = {
  ...contract<Record<string, unknown>>('ade-start-task', 'AdeTaskService.StartTask'),
  ...adeFixture<Record<string, unknown>>('launch'),
};

/** The fixture board plus the flow test's fresh task: one unnamed row, orchestrator off. */
function freshBoard(state = 'off') {
  const fresh = contract<{
    task: Record<string, unknown>;
    branches: { setup: null }[];
  }>('ade-start-task', 'Board#fresh');
  return adeBoard((b) => {
    const task = {
      ...fresh.task,
      id: 'T_fresh',
      branchIds: ['b_fresh'],
      createdAt: 1_789_808_400_000,
      orchestrator: { state, waiting: 0 },
    };
    const row = {
      ...fresh.branches[0],
      id: 'b_fresh',
      taskId: 'T_fresh',
      codeRepoId: 'repo-api',
      addedAt: 1_789_808_400_000,
    };
    b.tasks.push(task as (typeof b.tasks)[number]);
    b.branches.push(row);
    const plan = b.plan as { day: Record<string, string>; order: string[] };
    plan.day.T_fresh = '2026-09-22';
    plan.order.unshift('T_fresh');
  });
}

/** A fresh task whose StartTask launches a task-level session (no branch). */
function startedMocks() {
  const fx = adeFixture<{ sessions: { id: string }[] }>('sessions');
  const base = fx.sessions.find((x) => x.id === launch.sessionId);
  return [
    { channel: IPC.adeTaskBoard, response: freshBoard() },
    { channel: IPC.adeTaskStartTask, response: launch },
    {
      channel: IPC.adeTaskSessions,
      response: { sessions: [{ ...base, taskId: 'T_fresh', branchId: '' }] },
    },
  ];
}

test('a fresh task shows Start in the panel action bar, not the card; the Sessions plus offers an agent on the new branch', async ({
  relaunch,
}) => {
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskBoard, response: freshBoard() },
  ]);
  await expect(page.locator(card('T_fresh'))).toBeVisible();
  await expect(page.locator(`${card('T_fresh')} ${start}`)).toHaveCount(0);
  await selectTask(page, 'T_fresh');
  await expect(page.locator(`${t('ade-panel')} ${start}`)).toBeEnabled();
  await page.locator(t('ade-panel-tab-sessions')).click();
  const plus = page.locator(`${t('ade-session-bar-row')} ${t('ade-task-launch')}`);
  await expect(plus).toBeEnabled();
  await plus.click();
  await expect(
    page.locator('[data-testid^="menu-item-ade-task-launch-agent-"]').first(),
  ).not.toHaveAttribute('data-disabled', '');
  await expect(
    page.locator('[data-testid^="menu-item-ade-task-launch-terminal-"]').first(),
  ).toHaveAttribute('data-disabled', '');
});

test('Start sits before Archive, Files and the more menu in the action bar', async ({
  relaunch,
}) => {
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskBoard, response: freshBoard() },
  ]);
  await selectTask(page, 'T_fresh');
  const xs: number[] = [];
  for (const sel of [start, t('ade-panel-archive'), t('ade-panel-files'), t('ade-panel-more')]) {
    const box = await page.locator(`${t('ade-panel')} ${sel}`).boundingBox();
    expect(box).not.toBeNull();
    xs.push(box?.x ?? 0);
  }
  expect(xs).toEqual([...xs].sort((x, y) => x - y));
});

test('the header Start calls StartTask once and opens the agent in the Sessions tab', async ({
  relaunch,
}) => {
  const { window: page, control } = await openPlan(relaunch, startedMocks());
  await selectTask(page, 'T_fresh');
  await page.locator(`${t('ade-panel')} ${start}`).click();
  await expect.poll(() => calls(control, IPC.adeTaskStartTask)).toHaveLength(1);
  const sent = calls(control, IPC.adeTaskStartTask)[0]?.args as Record<string, unknown>;
  expect(sent).toEqual({ taskId: 'T_fresh', provider: '' });
  expect(Object.keys(sent).sort()).toEqual(
    Object.keys(
      contract<Record<string, unknown>>('ade-start-task', 'args:AdeTaskService.StartTask'),
    ).sort(),
  );
  await expect.poll(() => calls(control, IPC.terminalOpen)).toHaveLength(1);
  expect(calls(control, IPC.terminalOpen)[0]?.args).toMatchObject({
    launchKind: 'agent',
    command: launch.command,
  });
  await expect(page.locator(t('ade-sessions-tab'))).toBeVisible();
  await expect(page.locator(`${t('repo-terminal-host')} textarea`)).toBeFocused();
  expect(calls(control, IPC.adeTaskStartAdHoc)).toHaveLength(0);
});

test('Start shows in the panel while the orchestrator is off, never for a running orchestrator or a review task', async ({
  relaunch,
}) => {
  for (const [state, shown] of [
    ['off', 1],
    ['live', 0],
    ['busy', 0],
  ] as const) {
    const { window: page } = await openPlan(relaunch, [
      { channel: IPC.adeTaskBoard, response: freshBoard(state) },
    ]);
    await selectTask(page, 'T_fresh');
    await expect(page.locator(t('ade-panel'))).toBeVisible();
    await expect(page.locator(`${t('ade-panel')} ${start}`)).toHaveCount(shown);
    await expect(page.locator(`${card('T_fresh')} ${start}`)).toHaveCount(0);
  }
  const withReview = adeBoard((b) => {
    (b.plan as { day: Record<string, string> }).day.R_sara = '2026-09-24';
  });
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskBoard, response: withReview },
  ]);
  await expect(page.locator(card('R_sara'))).toBeVisible();
  await expect(page.locator(`${card('R_sara')} ${start}`)).toHaveCount(0);
});

test('a refusal lands in the panel action error and a toast; no terminal opens', async ({
  relaunch,
}) => {
  const refusal = JSON.parse(
    contract<string>('ade-start-task', 'error:AdeTaskService.StartTask#running'),
  ) as { code: string; message: string };
  const { window: page, control } = await openPlan(relaunch, [
    { channel: IPC.adeTaskBoard, response: freshBoard() },
    { channel: IPC.adeTaskStartTask, error: refusal },
  ]);
  await selectTask(page, 'T_fresh');
  await page.locator(`${t('ade-panel')} ${start}`).click();
  await expect.poll(() => calls(control, IPC.adeTaskStartTask)).toHaveLength(1);
  const text = 'the orchestrator is already running; open it';
  await expect(page.getByTestId('ade-panel-action-error')).toContainText(text);
  await expect(page.locator('[data-sonner-toast]')).toContainText(text);
  expect(calls(control, IPC.terminalOpen)).toHaveLength(0);
});
